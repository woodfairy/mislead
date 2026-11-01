# Pin the Rust toolchain image. LLVM packages come from the signed LLVM 23 branch.
FROM rust:1.99.1-slim-bookworm@sha256:24707e70a4f1e23d9a7b25202ec43126d28a52294b96aad5c670df1fd1f1d400

ENV DEBIAN_FRONTEND=noninteractive
ARG LLVM_DEB_VERSION=1:23.1.5~++20261028083858+a738f2737189-1~exp1~20261028203909.94
RUN sed -i \
      -e 's|http://deb.debian.org/debian-security|https://snapshot.debian.org/archive/debian-security/20261027T000000Z|g' \
      -e 's|http://deb.debian.org/debian|https://snapshot.debian.org/archive/debian/20261027T000000Z|g' \
      -e '/^URIs:/a Check-Valid-Until: no' /etc/apt/sources.list.d/debian.sources \
    && apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gnupg build-essential cmake \
    && curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key -o /tmp/llvm-key.asc \
    && test "$(gpg --show-keys --with-colons /tmp/llvm-key.asc | awk -F: '$1 == "fpr" {print $10; exit}')" = 6084F3CF814B57C1CF12EFD515CF4D18AF4F7421 \
    && gpg --dearmor -o /usr/share/keyrings/llvm-archive-keyring.gpg /tmp/llvm-key.asc \
    && echo 'deb [signed-by=/usr/share/keyrings/llvm-archive-keyring.gpg] https://apt.llvm.org/bookworm/ llvm-toolchain-bookworm-23 main' > /etc/apt/sources.list.d/llvm.list \
    && apt-get update && apt-get install -y --no-install-recommends \
      "clang-23=$LLVM_DEB_VERSION" "llvm-23=$LLVM_DEB_VERSION" "llvm-23-dev=$LLVM_DEB_VERSION" \
      "llvm-23-tools=$LLVM_DEB_VERSION" "llvm-23-runtime=$LLVM_DEB_VERSION" \
      "llvm-23-linker-tools=$LLVM_DEB_VERSION" "libllvm23=$LLVM_DEB_VERSION" \
      "libclang-cpp23=$LLVM_DEB_VERSION" "libclang1-23=$LLVM_DEB_VERSION" \
      "libclang-common-23-dev=$LLVM_DEB_VERSION" "libclang-rt-23-dev=$LLVM_DEB_VERSION" \
      "lld-23=$LLVM_DEB_VERSION" \
    && ln -s llvm-config /usr/lib/llvm-23/bin/llvm-config-23 \
    && rm -rf /var/lib/apt/lists/* /tmp/llvm-key.asc

RUN rustup component add rustfmt clippy

ENV LLVM_SYS_231_PREFIX=/usr/lib/llvm-23
ENV LLVM_CONFIG=/usr/lib/llvm-23/bin/llvm-config
WORKDIR /src
COPY Cargo.toml Cargo.lock CMakeLists.txt ./
COPY crates ./crates
COPY examples/demo.c examples/mislead.yaml ./examples/
COPY scripts/test-rust.sh ./scripts/
RUN cargo fetch --locked \
    && cargo build --locked --workspace --bins \
    && cargo build --locked -p mislead-llvm-plugin
ENTRYPOINT ["/src/target/debug/mislead"]
