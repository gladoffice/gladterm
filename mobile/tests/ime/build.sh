#!/usr/bin/env bash
# Build the keyboard of the Android test without Gradle. It is no part of the app.
set -euo pipefail
cd "$(dirname "$0")"
sdk=${ANDROID_HOME:-"$HOME/Android/Sdk"}
tools=$sdk/build-tools/36.0.0
android=$sdk/platforms/android-36/android.jar
out=$(realpath -m ../../../target/test-keyboard)
mkdir -p "$out/classes"
javac --release 17 -cp "$android" -d "$out/classes" Keyboard.java
"$tools/d8" --min-api 28 --lib "$android" --output "$out" "$out"/classes/dev/gladterm/ime/*.class
"$tools/aapt2" compile --dir res -o "$out/res.zip"
"$tools/aapt2" link -I "$android" --manifest AndroidManifest.xml -o "$out/base.apk" "$out/res.zip"
(cd "$out" && zip -qj base.apk classes.dex)
"$tools/zipalign" -f 4 "$out/base.apk" "$out/keyboard.apk"
if [ ! -f "$out/key" ]; then
    keytool -genkeypair -keystore "$out/key" -storepass android -alias test \
        -dname CN=GladTerm -keyalg RSA -validity 10000
fi
"$tools/apksigner" sign --ks "$out/key" --ks-pass pass:android "$out/keyboard.apk"
