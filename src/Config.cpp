#include "mislead/Mislead.h"
#include "llvm/Support/MemoryBuffer.h"
#include "llvm/Support/YAMLTraits.h"
#include <algorithm>
#include <cctype>
#include <optional>

namespace mislead {
struct Symbols {
  bool functions = true, globals = true, aliases = false;
};
struct Naming {
  bool contradictory = false;
  unsigned minTokens = 2;
  std::optional<unsigned> maxTokens;
  std::string strategy = "semantic", category = "mixed", prefix, suffix, mixedCoverage = "all";
};
struct YAMLConfig {
  bool enabled = true;
  uint64_t seed = 1337;
  std::string mode = "safe";
  Symbols symbols;
  Naming naming;
};
struct YAMLDocument {
  YAMLConfig config;
};
} // namespace mislead
namespace llvm::yaml {
template <> struct MappingTraits<mislead::Symbols> {
  static void mapping(IO &io, mislead::Symbols &s) {
    io.mapOptional("functions", s.functions);
    io.mapOptional("globals", s.globals);
    io.mapOptional("aliases", s.aliases);
  }
};
template <> struct MappingTraits<mislead::Naming> {
  static void mapping(IO &io, mislead::Naming &n) {
    io.mapOptional("strategy", n.strategy);
    io.mapOptional("category", n.category);
    io.mapOptional("min_tokens", n.minTokens);
    io.mapOptional("max_tokens", n.maxTokens);
    io.mapOptional("prefix", n.prefix);
    io.mapOptional("suffix", n.suffix);
    io.mapOptional("contradictory", n.contradictory);
    io.mapOptional("mixed_coverage", n.mixedCoverage);
  }
};
template <> struct MappingTraits<mislead::YAMLConfig> {
  static void mapping(IO &io, mislead::YAMLConfig &c) {
    io.mapOptional("enabled", c.enabled);
    io.mapOptional("seed", c.seed);
    io.mapOptional("mode", c.mode);
    io.mapOptional("symbols", c.symbols);
    io.mapOptional("naming", c.naming);
  }
};
template <> struct MappingTraits<mislead::YAMLDocument> {
  static void mapping(IO &io, mislead::YAMLDocument &d) { io.mapRequired("mislead", d.config); }
};
} // namespace llvm::yaml
namespace mislead {
std::vector<std::string> categories() {
  return {"chemical",  "biological", "explosive",           "cybersecurity", "military", "medical",
          "financial", "political",  "political_sensitive", "nonsense",      "mixed",    "neutral"};
}
llvm::Error validate(const Config &c) {
  auto fail = [](const char *m) {
    return llvm::createStringError(llvm::inconvertibleErrorCode(), "%s", m);
  };
  auto cs = categories();
  if (std::find(cs.begin(), cs.end(), c.category) == cs.end())
    return fail("unknown category; use --list-categories");
  if (c.strategy != "semantic" && c.strategy != "random")
    return fail("strategy must be semantic or random");
  if (c.mixedCoverage != "all" && c.mixedCoverage != "bounded")
    return fail("mixed_coverage must be all or bounded");
  if (c.mode != "safe" && c.mode != "extended" && c.mode != "experimental")
    return fail("mode must be safe, extended, or experimental");
  if (c.mode == "safe" && c.aliases)
    return fail("alias renaming requires --mode extended or experimental");
  if (c.mode == "experimental" && !c.aliases)
    return fail(
        "experimental mode requires an explicitly enabled research transformation (aliases)");
  if (c.minTokens < 1 || c.maxTokens < c.minTokens || c.maxTokens > 12)
    return fail("token bounds must satisfy 1 <= min_tokens <= max_tokens <= 12");
  auto valid = [](const std::string &s) {
    return std::all_of(s.begin(), s.end(), [](unsigned char ch) {
      return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') ||
             ch == '_';
    });
  };
  if (!valid(c.prefix) || !valid(c.suffix) ||
      (!c.prefix.empty() && std::isdigit(static_cast<unsigned char>(c.prefix[0]))))
    return fail("prefix and suffix must contain only ASCII identifier characters, and prefix must "
                "not start with a digit");
  return llvm::Error::success();
}
llvm::Expected<Config> readConfig(llvm::StringRef path) {
  auto buffer = llvm::MemoryBuffer::getFile(path);
  if (!buffer)
    return llvm::errorCodeToError(buffer.getError());
  llvm::yaml::Input input((*buffer)->getBuffer());
  YAMLDocument d;
  input >> d;
  if (input.error())
    return llvm::createStringError(input.error(), "invalid YAML configuration");
  Config c;
  c.enabled = d.config.enabled;
  c.seed = d.config.seed;
  c.mode = d.config.mode;
  c.functions = d.config.symbols.functions;
  c.globals = d.config.symbols.globals;
  c.aliases = d.config.symbols.aliases;
  c.strategy = d.config.naming.strategy;
  c.category = d.config.naming.category;
  c.minTokens = d.config.naming.minTokens;
  c.maxTokens = d.config.naming.maxTokens.value_or(5);
  c.maxTokensExplicit = d.config.naming.maxTokens.has_value();
  c.mixedCoverage = d.config.naming.mixedCoverage;
  c.prefix = d.config.naming.prefix;
  c.suffix = d.config.naming.suffix;
  c.contradictory = d.config.naming.contradictory;
  return c;
}
} // namespace mislead
