#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT="$(cd "$ROOT/.." && pwd)"
LOCAL_PROPERTIES="$PROJECT/local.properties"
SDK_DIR="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
if [[ -z "$SDK_DIR" && -f "$LOCAL_PROPERTIES" ]]; then
  SDK_DIR="$(sed -n 's/^sdk.dir=//p' "$LOCAL_PROPERTIES" | tail -n 1)"
fi
if [[ -z "$SDK_DIR" ]]; then
  SDK_DIR="$HOME/Android/Sdk"
fi
NDK="${ANDROID_NDK_HOME:-}"
if [[ -z "$NDK" && -f "$LOCAL_PROPERTIES" ]]; then
  NDK="$(sed -n 's/^ndk.dir=//p' "$LOCAL_PROPERTIES" | tail -n 1)"
fi
if [[ -z "$NDK" ]]; then
  if find "$SDK_DIR/ndk" -maxdepth 1 -mindepth 1 -type d >/dev/null 2>&1; then
    if sort -V </dev/null >/dev/null 2>&1; then
      NDK="$(find "$SDK_DIR/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -n 1 || true)"
    else
      NDK="$(find "$SDK_DIR/ndk" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort | tail -n 1 || true)"
    fi
  fi
fi
if [[ -z "$NDK" || ! -d "$NDK" ]]; then
  echo "Android NDK not found. Install it with Android Studio or set ANDROID_NDK_HOME." >&2
  exit 1
fi
HOST_TAG="linux-x86_64"
case "$(uname -s)-$(uname -m)" in
  Darwin-*) HOST_TAG="darwin-x86_64" ;;
esac
if [[ "$(uname -s)" == "Darwin" && ! -d "$NDK/toolchains/llvm/prebuilt/$HOST_TAG" ]]; then
  HOST_TAG="darwin-arm64"
fi
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/$HOST_TAG"
MIN_API=23

build_target() {
  local abi="$1"
  local target="$2"
  local target_dir="$3"
  local clang="$4"
  local target_upper
  target_upper="$(printf '%s' "$target" | tr '[:lower:]-' '[:upper:]_')"
  local cc_env="CC_${target//-/_}"
  local ar_env="AR_${target//-/_}"
  local linker_env="CARGO_TARGET_${target_upper}_LINKER"
  local rustflags_env="CARGO_TARGET_${target_upper}_RUSTFLAGS"

  echo "Building Rust for $target ($abi)"
  env \
    "$cc_env=$TOOLCHAIN/bin/${clang}${MIN_API}-clang" \
    "$ar_env=$TOOLCHAIN/bin/llvm-ar" \
    "$linker_env=$TOOLCHAIN/bin/${clang}${MIN_API}-clang" \
    "$rustflags_env=-C link-arg=-Wl,-z,max-page-size=16384" \
    cargo build --manifest-path "$ROOT/Cargo.toml" --release --target "$target"
  mkdir -p "$PROJECT/app/src/main/jniLibs/$target_dir"
  cp "$ROOT/target/$target/release/libcinebridge_rust.so" \
    "$PROJECT/app/src/main/jniLibs/$target_dir/libcinebridge_rust.so"
}

ABIS="${RUST_ABIS:-arm64-v8a armeabi-v7a x86_64}"
for abi in $ABIS; do
  case "$abi" in
    arm64-v8a)
      build_target "arm64-v8a" "aarch64-linux-android" "arm64-v8a" "aarch64-linux-android"
      ;;
    armeabi-v7a)
      build_target "armeabi-v7a" "armv7-linux-androideabi" "armeabi-v7a" "armv7a-linux-androideabi"
      ;;
    x86_64)
      build_target "x86_64" "x86_64-linux-android" "x86_64" "x86_64-linux-android"
      ;;
    *)
      echo "Unknown ABI: $abi" >&2
      exit 1
      ;;
  esac
done

echo "Rust libraries copied to app/src/main/jniLibs."
