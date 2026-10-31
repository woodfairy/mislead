#pragma once
#include "llvm/IR/PassManager.h"
#include "llvm/Support/Error.h"
#include <cstdint>
#include <string>
#include <vector>

namespace llvm {
class Module;
class GlobalValue;
} // namespace llvm
namespace mislead {
struct Config {
  bool enabled = true, functions = true, globals = true, aliases = false;
  bool contradictory = false;
  uint64_t seed = 1337;
  unsigned minTokens = 2, maxTokens = 5;
  std::string strategy = "semantic", category = "mixed", prefix, suffix, mode = "safe";
};
struct Entry {
  std::string original, renamed, kind, reason;
  bool eligible = false;
};
struct Result {
  std::vector<Entry> entries;
  bool changed = false;
};
std::vector<std::string> categories();
llvm::Error validate(const Config &config);
llvm::Expected<Config> readConfig(llvm::StringRef path);
Result transform(llvm::Module &module, const Config &config, bool dryRun);
llvm::Error writeMapping(llvm::StringRef path, const Config &config, const Result &result);
struct SemanticRenamePass : llvm::PassInfoMixin<SemanticRenamePass> {
  llvm::PreservedAnalyses run(llvm::Module &module, llvm::ModuleAnalysisManager &);
};
} // namespace mislead
