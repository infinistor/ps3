#!/bin/sh
# build-linux.ps1이 rust:alpine 컨테이너 안(/src)에서 실행한다.
#   1. x86_64-unknown-linux-musl 정적 바이너리 빌드 (target/linux/release/ps3)
#   2. 셸 자동완성 스크립트 생성 (target/linux/release/completions/)
#   3. RPM 생성 (target/linux/rpm/, cargo-generate-rpm. 설정은 crates/cli/Cargo.toml의 [package.metadata.generate-rpm])
#
# 사용법: sh packaging/linux-build.sh <RPM 버전> <RPM 릴리스>
set -eu

RPM_VERSION="$1"
RPM_RELEASE="$2"
TARGET_DIR=/src/target/linux
TOOLS_DIR="$TARGET_DIR/tools"

apk add --no-cache musl-dev gcc git >/dev/null
git config --global --add safe.directory /src

cargo build --release -p ps3-cli --target-dir "$TARGET_DIR"

COMPLETIONS="$TARGET_DIR/release/completions"
mkdir -p "$COMPLETIONS"
"$TARGET_DIR/release/ps3" completion bash > "$COMPLETIONS/ps3.bash"
"$TARGET_DIR/release/ps3" completion zsh > "$COMPLETIONS/_ps3"
"$TARGET_DIR/release/ps3" completion fish > "$COMPLETIONS/ps3.fish"

# cargo-generate-rpm은 빌드 캐시 아래에 한 번만 설치한다.
if [ ! -x "$TOOLS_DIR/bin/cargo-generate-rpm" ]; then
    cargo install --locked --root "$TOOLS_DIR" cargo-generate-rpm
fi
# CentOS 7(rpm 4.11)은 zstd 압축을 읽지 못하므로 gzip으로 묶는다. 메타데이터의 payload_compress는
# 명령행 기본값(zstd)에 밀려 적용되지 않으므로 명령행으로 준다.
rm -rf "$TARGET_DIR/rpm"
mkdir -p "$TARGET_DIR/rpm"
PATH="$PATH:$TOOLS_DIR/bin" cargo generate-rpm \
    -p crates/cli \
    --target-dir "$TARGET_DIR" \
    --payload-compress gzip \
    --set-metadata "version = \"$RPM_VERSION\"" \
    --set-metadata "release = \"$RPM_RELEASE\"" \
    -o "$TARGET_DIR/rpm/"
