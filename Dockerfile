FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates curl gnupg cmake ninja-build python3 build-essential \
    && curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key | gpg --dearmor -o /usr/share/keyrings/llvm-archive-keyring.gpg \
    && echo 'deb [signed-by=/usr/share/keyrings/llvm-archive-keyring.gpg] https://apt.llvm.org/noble/ llvm-toolchain-noble-23 main' > /etc/apt/sources.list.d/llvm.list \
    && apt-get update && apt-get install -y --no-install-recommends clang-23 llvm-23-dev llvm-23-tools \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY CMakeLists.txt ./
COPY include/mislead/Mislead.h ./include/mislead/
COPY src/Config.cpp src/Plugin.cpp src/SemanticRenamePass.cpp ./src/
COPY cli/main.cpp ./cli/
COPY tests/integration.py ./tests/
COPY examples/demo.c examples/mislead.yaml ./examples/
COPY benchmarks/evaluation.py benchmarks/run.py benchmarks/visibility.py ./benchmarks/
COPY scripts/build-direct.sh scripts/test.sh ./scripts/
RUN cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
      -DLLVM_DIR=/usr/lib/llvm-23/lib/cmake/llvm \
      -DCMAKE_C_COMPILER=/usr/lib/llvm-23/bin/clang \
      -DCMAKE_CXX_COMPILER=/usr/lib/llvm-23/bin/clang++ \
    && cmake --build build
ENTRYPOINT ["/src/build/mislead"]
