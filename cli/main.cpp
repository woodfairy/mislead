#include "mislead/Mislead.h"
#include "llvm/IR/LLVMContext.h"
#include "llvm/IR/Module.h"
#include "llvm/IR/Verifier.h"
#include "llvm/IRReader/IRReader.h"
#include "llvm/Support/CommandLine.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/SourceMgr.h"
#include "llvm/Support/raw_ostream.h"
#include <filesystem>
using namespace llvm;
namespace {
cl::opt<std::string> input("input", cl::desc("Input LLVM IR or bitcode"));
cl::opt<std::string> output("output", cl::desc("Output LLVM IR"));
cl::opt<std::string> config("config", cl::desc("YAML configuration"));
cl::opt<std::string> mode("mode", cl::desc("safe, extended, or experimental"));
cl::opt<std::string> category("category", cl::desc("Semantic category"));
cl::opt<std::string> mixedCoverage("mixed-coverage",
                                   cl::desc("all or bounded mixed-category coverage"));
cl::opt<std::string> strategy("strategy", cl::desc("semantic or random"));
cl::opt<std::string> prefix("prefix", cl::desc("Identifier prefix"));
cl::opt<std::string> suffix("suffix", cl::desc("Identifier suffix"));
cl::opt<uint64_t> seed("seed", cl::desc("Deterministic seed"));
cl::opt<unsigned> minTokens("min-tokens", cl::desc("Minimum token count"));
cl::opt<unsigned> maxTokens("max-tokens", cl::desc("Maximum token count"));
cl::opt<bool> aliases("aliases", cl::desc("Rename eligible aliases"));
cl::opt<bool> contradictory("contradictory", cl::desc("Use opposing semantic tokens"));
cl::opt<bool> dry("dry-run", cl::desc("Report planned renames without writing IR"));
cl::opt<bool> analyze("analyze", cl::desc("Report eligibility without writing IR"));
cl::opt<bool> list("list-categories", cl::desc("List naming categories"));
cl::opt<std::string> mapping("mapping", cl::desc("Write JSON symbol mapping"));
} // namespace
int main(int argc, char **argv) {
  cl::SetVersionPrinter(
      [](raw_ostream &o) { o << "MISLEAD 0.1.0 (LLVM " LLVM_VERSION_STRING ")\n"; });
  cl::ParseCommandLineOptions(argc, argv, "MISLEAD semantic symbol renaming\n");
  if (list) {
    for (auto &s : mislead::categories())
      outs() << s << '\n';
    return 0;
  }
  mislead::Config c;
  if (!config.empty()) {
    auto parsed = mislead::readConfig(config);
    if (!parsed) {
      logAllUnhandledErrors(parsed.takeError(), errs(), "configuration: ");
      return 1;
    }
    c = *parsed;
  }
  if (mode.getNumOccurrences())
    c.mode = mode;
  if (category.getNumOccurrences())
    c.category = category;
  if (mixedCoverage.getNumOccurrences())
    c.mixedCoverage = mixedCoverage;
  if (strategy.getNumOccurrences())
    c.strategy = strategy;
  if (prefix.getNumOccurrences())
    c.prefix = prefix;
  if (suffix.getNumOccurrences())
    c.suffix = suffix;
  if (seed.getNumOccurrences())
    c.seed = seed;
  if (minTokens.getNumOccurrences())
    c.minTokens = minTokens;
  if (maxTokens.getNumOccurrences()) {
    c.maxTokens = maxTokens;
    c.maxTokensExplicit = true;
  }
  if (aliases.getNumOccurrences())
    c.aliases = aliases;
  if (contradictory.getNumOccurrences())
    c.contradictory = contradictory;
  if (auto e = mislead::validate(c)) {
    logAllUnhandledErrors(std::move(e), errs(), "configuration: ");
    return 1;
  }
  if (input.empty() || (!(dry || analyze) && output.empty())) {
    errs() << "--input and, unless using --dry-run or --analyze, --output are required\n";
    return 1;
  }
  auto samePath = [](const std::string &a, const std::string &b) {
    if (a.empty() || b.empty())
      return false;
    std::error_code ec;
    if (std::filesystem::equivalent(a, b, ec) && !ec)
      return true;
    ec.clear();
    auto x = std::filesystem::weakly_canonical(a, ec);
    if (ec)
      return a == b;
    auto y = std::filesystem::weakly_canonical(b, ec);
    return !ec && x == y;
  };
  if (samePath(input, output) || samePath(input, mapping) || samePath(output, mapping)) {
    errs() << "input, output, and mapping must be distinct files\n";
    return 1;
  }
  LLVMContext context;
  SMDiagnostic diagnostic;
  auto module = parseIRFile(input, diagnostic, context);
  if (!module) {
    diagnostic.print(argv[0], errs());
    return 1;
  }
  const bool analysisOnly = analyze && !dry;
  auto result = mislead::transform(*module, c, dry || analyze, analysisOnly);
  if (!result.error.empty()) {
    errs() << "configuration: " << result.error << "\n";
    return 1;
  }
  if (dry || analyze)
    for (const auto &e : result.entries) {
      outs() << e.kind << ' ' << e.original << ": ";
      if (e.eligible) {
        outs() << "eligible";
        if (dry)
          outs() << " -> " << e.renamed;
      } else
        outs() << "skipped (" << e.reason << ')';
      outs() << '\n';
    }
  if (verifyModule(*module, &errs())) {
    errs() << "invalid output module\n";
    return 1;
  }
  if (!mapping.empty()) {
    auto plan = analysisOnly ? mislead::transform(*module, c, true) : result;
    if (!plan.error.empty()) {
      errs() << "configuration: " << plan.error << "\n";
      return 1;
    }
    if (auto e = mislead::writeMapping(mapping, c, plan)) {
      logAllUnhandledErrors(std::move(e), errs(), "mapping: ");
      return 1;
    }
  }
  if (!(dry || analyze)) {
    std::error_code ec;
    raw_fd_ostream out(output, ec, sys::fs::OF_Text);
    if (ec) {
      errs() << "output: " << ec.message() << '\n';
      return 1;
    }
    module->print(out, nullptr);
    out.flush();
    if (out.has_error()) {
      errs() << "failed to write output\n";
      return 1;
    }
  }
  return 0;
}
