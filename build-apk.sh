#!/usr/bin/env bash
# Build BinModem as an Android APK (arm64-v8a).
#
# Needs: Rust with the aarch64-linux-android target, an Android SDK with
# build-tools and a platform, and the NDK. Paths come from the environment:
#   ANDROID_HOME   (or ANDROID_SDK_ROOT)  the SDK
#   ANDROID_NDK_ROOT (or ANDROID_NDK_HOME) the NDK; defaults to the newest in $ANDROID_HOME/ndk
#   KEYSTORE, KEYSTORE_PASS, KEY_ALIAS   optional release key; a debug key is made otherwise
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:?set ANDROID_HOME}}"
ndk="${ANDROID_NDK_ROOT:-${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* | sort -V | tail -1)}}"
bt="$(ls -d "$sdk"/build-tools/* | sort -V | tail -1)"
platform="$(ls -d "$sdk"/platforms/android-* | sort -V | tail -1)"
api=26
tc="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"

[ -f "$here/BinModem/Cargo.toml" ] || git -C "$here" submodule update --init --recursive

# The modem is BinModem's as checked out (the submodule, upstream's own
# code) with android/patches on top; the app's interface is android/src/ui,
# its own. sportster-dil.patch: the DIL asked for in V.90/V.92 phase 3 is a
# U.S. Robotics Sportster's (197 segments) instead of BinModem's own.
patches=("$here/android/patches/sportster-dil.patch")
for patch in "${patches[@]}"; do
    if git -C "$here/BinModem" apply --reverse --check "$patch" 2>/dev/null; then
        echo "$(basename "$patch") already applied"
    else
        git -C "$here/BinModem" apply "$patch" \
            || { echo "$(basename "$patch") does not apply to BinModem/: start from a clean submodule" >&2; exit 1; }
        echo "applied $(basename "$patch")"
    fi
done

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$tc/aarch64-linux-android$api-clang"
export CC_aarch64_linux_android="$tc/aarch64-linux-android$api-clang"
export AR_aarch64_linux_android="$tc/llvm-ar"
export ANDROID_NDK_ROOT="$ndk"

rustup target add aarch64-linux-android >/dev/null 2>&1 || true
cargo build --release --target aarch64-linux-android --manifest-path "$here/android/Cargo.toml"

out="$here/android/target/apk"
rm -rf "$out" && mkdir -p "$out/staging/lib/arm64-v8a"
cp "$here/android/target/aarch64-linux-android/release/libbinmodem.so" "$out/staging/lib/arm64-v8a/"

# The launcher icon (android/res): BinModem's window icon, the one its .exe
# carries, at each density, and as an adaptive icon.
"$bt/aapt2" compile --dir "$here/android/res" -o "$out/res.zip"
"$bt/aapt2" link -o "$out/unaligned.apk" -I "$platform/android.jar" \
    --manifest "$here/android/AndroidManifest.xml" "$out/res.zip"
# Native libraries are compressed to keep the download small; Android extracts
# them at install (extractNativeLibs="true" in the manifest).
(cd "$out/staging" && zip -q -9 -r "$out/unaligned.apk" lib)

# MainActivity.java: the NativeActivity plus Android's file picker, which
# native code cannot get an answer from on its own.
mkdir -p "$out/classes" "$out/dex"
javac -source 8 -target 8 -Xlint:-options -bootclasspath "$platform/android.jar" \
    -d "$out/classes" $(find "$here/android/java" -name '*.java')
"$bt/d8" --release --min-api "$api" --lib "$platform/android.jar" --output "$out/dex" \
    $(find "$out/classes" -name '*.class')
(cd "$out/dex" && zip -q -9 "$out/unaligned.apk" classes.dex)
"$bt/zipalign" -f -p 4 "$out/unaligned.apk" "$out/aligned.apk"

keystore="${KEYSTORE:-$here/android/debug.keystore}"
pass="${KEYSTORE_PASS:-android}"
alias="${KEY_ALIAS:-androiddebugkey}"
if [ ! -f "$keystore" ]; then
    keytool -genkeypair -keystore "$keystore" -storepass "$pass" -keypass "$pass" \
        -alias "$alias" -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=BinModem Debug" >/dev/null 2>&1
fi
"$bt/apksigner" sign --ks "$keystore" --ks-pass "pass:$pass" --ks-key-alias "$alias" \
    --out "$here/BinModem.apk" "$out/aligned.apk"
"$bt/apksigner" verify "$here/BinModem.apk"
echo "built $here/BinModem.apk"
