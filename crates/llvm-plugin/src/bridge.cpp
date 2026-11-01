// LLVM's New Pass Manager has a C++ registration API. All transformation
// logic resides in Rust; this adapter only forwards the borrowed module.
#include "llvm/IR/LLVMContext.h"
#include "llvm/IR/Module.h"
#include "llvm/IR/PassManager.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Plugins/PassPlugin.h"

extern "C" int mislead_rust_run(LLVMModuleRef);
namespace {
struct MisleadPass : llvm::PassInfoMixin<MisleadPass> {
  llvm::PreservedAnalyses run(llvm::Module &module, llvm::ModuleAnalysisManager &) {
    const int result = mislead_rust_run(llvm::wrap(&module));
    if (result < 0) {
      module.getContext().emitError("MISLEAD Rust pass failed");
      return llvm::PreservedAnalyses::none();
    }
    return result ? llvm::PreservedAnalyses::none() : llvm::PreservedAnalyses::all();
  }
};
} // namespace
extern "C" llvm::PassPluginLibraryInfo mislead_plugin_info() {
  return {LLVM_PLUGIN_API_VERSION, "MISLEAD", "0.1.0", [](llvm::PassBuilder &builder) {
            builder.registerPipelineParsingCallback(
                [](llvm::StringRef name, llvm::ModulePassManager &passes,
                   llvm::ArrayRef<llvm::PassBuilder::PipelineElement>) {
                  if (name != "mislead")
                    return false;
                  passes.addPass(MisleadPass());
                  return true;
                });
          }};
}
