#include "mislead/Mislead.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Plugins/PassPlugin.h"
extern "C" LLVM_ATTRIBUTE_WEAK llvm::PassPluginLibraryInfo llvmGetPassPluginInfo() {
  return {LLVM_PLUGIN_API_VERSION, "MISLEAD", "0.1.0", [](llvm::PassBuilder &pb) {
            pb.registerPipelineParsingCallback(
                [](llvm::StringRef name, llvm::ModulePassManager &pm,
                   llvm::ArrayRef<llvm::PassBuilder::PipelineElement>) {
                  if (name != "mislead")
                    return false;
                  pm.addPass(mislead::SemanticRenamePass());
                  return true;
                });
          }};
}
