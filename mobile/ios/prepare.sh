#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
python3 ../../scripts/localize.py --platform ios --changed
out="$PWD/Build"
mkdir -p "$out"/{Bindings,iphoneos,iphonesimulator}
cd ../core
export CARGO_TARGET_DIR="$PWD/target" IPHONEOS_DEPLOYMENT_TARGET=15.0
rustup toolchain install
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo build --locked --features bindings --lib --bin bindgen
target/debug/bindgen generate \
  --library target/debug/libgladterm_mobile.dylib --language swift --no-format --out-dir "$out/Bindings"
mv "$out/Bindings/gladterm_mobileFFI.modulemap" "$out/Bindings/module.modulemap"

for platform in iphoneos iphonesimulator; do
  target=aarch64-apple-ios
  if [[ "$platform" == iphonesimulator ]]; then target+=-sim; fi
  cargo build --locked --lib --release --target "$target"
  cp "target/$target/release/libgladterm_mobile.a" "$out/$platform/"
done

cd ../ios
icons="$out/Assets.xcassets/AppIcon.appiconset"
mkdir -p "$icons"
echo '{"info":{"author":"xcode","version":1}}' > "$out/Assets.xcassets/Contents.json"
cat > "$icons/Contents.json" <<'EOF'
{
  "images": [
    {"filename":"GladTerm.png","idiom":"universal","platform":"ios","size":"1024x1024"}
  ],
  "info":{"author":"xcode","version":1}
}
EOF
# iOS cuts the corners of the icon. Leave a margin for that.
sed 's/viewBox="0 0 16 16"/viewBox="-4.5 -4.5 25 25"/' ../../assets/gladterm.svg |
    rsvg-convert -b '#0C1320' -w 1024 -h 1024 -o "$icons/GladTerm.png"
mark="$out/Assets.xcassets/GladTermMark.imageset"
mkdir -p "$mark"
cp ../../assets/gladterm.svg "$mark/GladTerm.svg"
cat > "$mark/Contents.json" <<'EOF'
{
  "images":[{"filename":"GladTerm.svg","idiom":"universal"}],
  "info":{"author":"xcode","version":1},
  "properties":{"preserves-vector-representation":true}
}
EOF
for name in arrow-{left,right,up,down} chevron-{left,right} corner-down-left eye key keyboard \
            monitor plus rotate-cw scan-qr-code terminal trash; do
  set_dir="$out/Assets.xcassets/$name.imageset"
  mkdir -p "$set_dir"
  sed 's/currentColor/#000000/g' "../../assets/lucide/$name.svg" > "$set_dir/$name.svg"
  cat > "$set_dir/Contents.json" <<EOF
{
  "images":[{"filename":"$name.svg","idiom":"universal"}],
  "info":{"author":"xcode","version":1},
  "properties":{"preserves-vector-representation":true,"template-rendering-intent":"template"}
}
EOF
done
xcodegen generate
