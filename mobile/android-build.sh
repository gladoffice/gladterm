#!/usr/bin/env bash
# Build the FFI interface on the host. Android only links the runtime.
set -euo pipefail
cd "$(dirname "$0")"
python3 ../scripts/localize.py --platform android --changed
sdk=${ANDROID_HOME:-"$HOME/Android/Sdk"}
export ANDROID_HOME="$sdk"
ndk=${ANDROID_NDK_HOME:-"$sdk/ndk/27.0.12077973"}
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
out="$PWD/android/app/build/rust"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-3}
cd core
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --features bindings
target/debug/bindgen generate --library target/debug/libgladterm_mobile.so --language kotlin --no-format --out-dir "$out/kotlin"
export CARGO_TARGET_DIR="$PWD/target/android"
for abi in x86_64 arm64-v8a; do
    case "$abi" in
        x86_64) arch=x86_64 ;;
        arm64-v8a) arch=aarch64 ;;
    esac
    triple=$arch-linux-android
    key=${arch}_linux_android
    export "CC_$key=$bin/${triple}26-clang" "AR_$key=$bin/llvm-ar"
    export "CARGO_TARGET_${key^^}_LINKER=$bin/${triple}26-clang"
    cargo build --locked --release --lib --target "$triple"
    install -Dm755 "$CARGO_TARGET_DIR/$triple/release/libgladterm_mobile.so" "$out/jniLibs/$abi/libgladterm_mobile.so"
done
cd ../android
./gradlew --no-daemon :app:assembleDebug
