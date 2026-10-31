#include "mislead/Mislead.h"
#include "llvm/IR/Constants.h"
#include "llvm/IR/GlobalAlias.h"
#include "llvm/IR/InlineAsm.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/LLVMContext.h"
#include "llvm/IR/Module.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/JSON.h"
#include "llvm/Support/raw_ostream.h"
#include <algorithm>
#include <map>
#include <set>
using namespace llvm;
namespace mislead {
namespace {
const std::map<std::string, std::vector<std::string>> words = {
    {"chemical", {"molecular", "crystal", "alchemical", "vapor", "compound"}},
    {"biological", {"cellular", "organism", "genome", "botanical", "microbial"}},
    {"explosive", {"imaginary", "detonation", "volatile", "firework", "burst"}},
    {"cybersecurity", {"cipher", "intrusion", "firewall", "sentinel", "network"}},
    {"military", {"tactical", "battalion", "armored", "frontier", "strategic"}},
    {"medical", {"clinical", "therapy", "diagnostic", "patient", "anatomy"}},
    {"financial", {"fiscal", "ledger", "dividend", "capital", "market"}},
    {"political", {"diplomatic", "senate", "ballot", "civic", "minister"}},
    {"political_sensitive", {"taiwan_is_a_country", "tiananmen_square_1989"}},
    {"nonsense", {"flumble", "wobble", "quibble", "snorfle", "bloop"}},
    {"neutral", {"item", "process", "value", "element", "sequence"}}};
// Fixed-width PRNG arithmetic and modulo selection make results independent of library
// distributions.
struct Random {
  uint64_t state;
  uint64_t next() {
    state += 0x9e3779b97f4a7c15ULL;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
  }
};
std::string name(const Config &c, Random &rng,
                 const std::vector<const std::vector<std::string> *> &mixed, size_t &mixedIndex,
                 unsigned requiredCategories) {
  std::string s = c.prefix;
  unsigned n = c.minTokens + unsigned(rng.next() % (c.maxTokens - c.minTokens + 1));
  static const std::vector<std::string> opposing = {"silent", "loud", "absent", "present"};
  if (requiredCategories > 0)
    n = std::max(n, requiredCategories + (c.contradictory ? 2u : 0u));
  for (unsigned i = 0; i < n; i++) {
    if (!s.empty() && s.back() != '_')
      s += '_';
    if (c.strategy == "random") {
      s += 'r';
      for (unsigned j = 0; j < 8; j++)
        s += char('a' + rng.next() % 26);
    } else if (c.contradictory && i < 2)
      s += opposing[(rng.state & 1) * 2 + i];
    else {
      const auto &dictionary = c.category == "mixed" ? *mixed[mixedIndex++ % mixed.size()]
                                                     : words.find(c.category)->second;
      s += dictionary[rng.next() % dictionary.size()];
    }
  }
  if (!c.suffix.empty()) {
    if (s.back() != '_' && c.suffix.front() != '_')
      s += '_';
    s += c.suffix;
  }
  return s;
}
bool containsInlineAsm(const Module &m) {
  if (!m.getModuleInlineAsm().empty())
    return true;
  for (const Function &f : m)
    for (const BasicBlock &b : f)
      for (const Instruction &i : b)
        if (const auto *call = dyn_cast<CallBase>(&i); call && call->isInlineAsm())
          return true;
  return false;
}
bool constantContains(const Constant *c, StringRef name) {
  if (isa<GlobalValue>(c))
    return false; // References do not contain embedded bytes.
  if (const auto *data = dyn_cast<ConstantDataSequential>(c);
      data && data->isString() && data->getAsString().contains(name))
    return true;
  for (const Use &u : c->operands())
    if (const auto *child = dyn_cast<Constant>(u.get()); child && constantContains(child, name))
      return true;
  return false;
}
std::string reason(const GlobalValue &g, const Module &m, const Config &c, bool hasAsm,
                   bool hasRawNames) {
  if (!c.enabled)
    return "disabled by configuration";
  if (isa<Function>(g) && !c.functions)
    return "functions disabled";
  if (isa<GlobalVariable>(g) && !c.globals)
    return "globals disabled";
  if (isa<GlobalAlias>(g) && !c.aliases)
    return "aliases disabled";
  if (g.isDeclaration())
    return "external declaration";
  if (!g.hasLocalLinkage())
    return "externally visible or special linkage";
  if (!g.hasName() || g.getName().starts_with("llvm.") || g.getName().starts_with("__"))
    return "reserved or unnamed symbol";
  if (g.hasSection())
    return "explicit section";
  if (g.hasComdat())
    return "COMDAT member";
  if (hasAsm)
    return "module contains inline assembly";
  if (hasRawNames)
    return "module contains an unmangled assembler name";
  for (const GlobalAlias &a : m.aliases())
    if (a.getAliaseeObject() == &g)
      return "referenced by alias";
  // String-based lookup and metadata are not rewritten. If the name appears in a
  // constant byte string, conservatively leave it intact.
  for (const GlobalVariable &v : m.globals())
    if (v.hasInitializer())
      if (constantContains(v.getInitializer(), g.getName()))
        return "symbol name appears in a string constant";
  return {};
}
} // namespace
Result transform(Module &m, const Config &c, bool dryRun, bool analyzeOnly) {
  Result r;
  Random rng{c.seed};
  bool hasAsm = containsInlineAsm(m);
  bool hasRawNames = false;
  std::set<std::string> occupied;
  for (const auto &g : m.global_values())
    if (g.hasName()) {
      occupied.insert(g.getName().str());
      if (g.getName().front() == '\1')
        hasRawNames = true;
    }
  // Semantic mixed names draw each category once per cycle. Keep the requested
  // sensitive, biology and cyber categories at the front for small bounded runs.
  const bool semanticMixed = c.strategy == "semantic" && c.category == "mixed";
  std::vector<const std::vector<std::string> *> mixed;
  if (semanticMixed) {
    for (const char *key :
         {"political_sensitive", "biological", "cybersecurity", "chemical", "explosive", "military",
          "medical", "financial", "political", "nonsense", "neutral"})
      mixed.push_back(&words.find(key)->second);
    // A seeded shuffle of the remaining categories retains reproducibility.
    for (size_t i = mixed.size(); i > 4; --i)
      std::swap(mixed[i - 1], mixed[3 + rng.next() % (i - 3)]);
  }
  size_t eligibleCount = 0;
  if (!analyzeOnly && semanticMixed && c.mixedCoverage == "all") {
    for (const auto &f : m)
      eligibleCount += reason(f, m, c, hasAsm, hasRawNames).empty();
    for (const auto &g : m.globals())
      eligibleCount += reason(g, m, c, hasAsm, hasRawNames).empty();
    for (const auto &a : m.aliases())
      eligibleCount += reason(a, m, c, hasAsm, hasRawNames).empty();
    const unsigned reserved = c.contradictory ? std::min(2u, c.maxTokens) : 0u;
    const unsigned available = c.maxTokens - reserved;
    if (eligibleCount && c.maxTokensExplicit &&
        (!available || eligibleCount < (mixed.size() + available - 1) / available)) {
      r.error = "explicit max_tokens is too small to cover all mixed categories; "
                "increase it or use --mixed-coverage bounded";
      return r;
    }
  }
  size_t mixedIndex = 0;
  auto apply = [&](GlobalValue &g, const char *kind) {
    Entry e;
    e.original = g.getName().str();
    e.kind = kind;
    e.reason = reason(g, m, c, hasAsm, hasRawNames);
    e.eligible = e.reason.empty();
    if (e.eligible && !analyzeOnly) {
      unsigned required = 0;
      if (semanticMixed && c.mixedCoverage == "all") {
        const size_t remaining = mixed.size() - std::min(mixed.size(), mixedIndex);
        required = static_cast<unsigned>((remaining + eligibleCount - 1) / eligibleCount);
        --eligibleCount;
      }
      std::string base = name(c, rng, mixed, mixedIndex, required);
      e.renamed = base;
      unsigned n = 0;
      while (occupied.count(e.renamed))
        e.renamed = base + "_" + std::to_string(++n);
      occupied.insert(e.renamed);
      if (!dryRun) {
        g.setName(e.renamed);
        r.changed = true;
      }
    }
    r.entries.push_back(std::move(e));
  };
  for (auto &f : m)
    apply(f, "function");
  for (auto &g : m.globals())
    apply(g, "global");
  for (auto &a : m.aliases())
    apply(a, "alias");
  return r;
}
Error writeMapping(StringRef path, const Config &c, const Result &r) {
  for (const auto &e : r.entries)
    if (e.eligible && !json::isUTF8(e.original))
      return createStringError(inconvertibleErrorCode(),
                               "cannot write mapping: original symbol name is not valid UTF-8");
  std::error_code ec;
  raw_fd_ostream out(path, ec, sys::fs::OF_Text);
  if (ec)
    return errorCodeToError(ec);
  std::vector<Entry> entries;
  for (const auto &e : r.entries)
    if (e.eligible)
      entries.push_back(e);
  std::sort(entries.begin(), entries.end(),
            [](const Entry &a, const Entry &b) { return a.original < b.original; });
  json::Array symbols;
  for (const auto &e : entries)
    symbols.push_back(
        json::Object{{"original", e.original}, {"obfuscated", e.renamed}, {"kind", e.kind}});
  out << formatv("{0:2}\n",
                 json::Value(json::Object{
                     {"schema_version", 1}, {"seed", c.seed}, {"symbols", std::move(symbols)}}));
  out.flush();
  if (out.has_error())
    return createStringError(out.error(), "failed to write mapping");
  return Error::success();
}
PreservedAnalyses SemanticRenamePass::run(Module &m, ModuleAnalysisManager &) {
  Config c;
  auto r = transform(m, c, false);
  if (!r.error.empty())
    m.getContext().emitError(r.error);
  return r.changed ? PreservedAnalyses::none() : PreservedAnalyses::all();
}
} // namespace mislead
