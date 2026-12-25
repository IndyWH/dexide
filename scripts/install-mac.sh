#!/usr/bin/env bash
# Builds Dexide on a Mac and installs it for this user: the app, and the plugin as Audio Unit
# (for Logic), VST3 and CLAP.
# With --package it installs nothing and makes dexide-mac.zip instead, for Apple and Intel Macs.
set -euo pipefail
cd "$(dirname "$0")/.."

xcode-select -p >/dev/null 2>&1 || { echo "First run: xcode-select --install"; exit 1; }
command -v cargo >/dev/null || { echo "Rust is missing. Get it from https://rustup.rs and run this again."; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=11.0
out=target/mac
rm -rf "$out"
mkdir -p "$out/bin"
if [[ "${1:-}" == "--package" ]]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
        rustup target add $t
        cargo build --release --locked --target $t -p dexide-app -p dexide-plugin
    done
    for f in dexide libdexide.dylib; do
        lipo -create target/{aarch64,x86_64}-apple-darwin/release/$f -output "$out/bin/$f"
    done
else
    cargo build --release --locked -p dexide-app -p dexide-plugin
    cp target/release/dexide target/release/libdexide.dylib "$out/bin/"
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
IFS=. read -r major minor patch <<<"$version"
mkdir -p "$out/icon.iconset"
for s in 16 32 128 256 512; do
    sips -z $s $s assets/icon/dexide.png --out "$out/icon.iconset/icon_${s}x${s}.png" >/dev/null
done
iconutil -c icns "$out/icon.iconset" -o "$out/dexide.icns"

# bundle FOLDER BINARY PACKAGE_TYPE IDENTIFIER [EXTRA_PLIST]
bundle() {
    mkdir -p "$1/Contents/MacOS" "$1/Contents/Resources"
    cp "$2" "$1/Contents/MacOS/Dexide"
    cp "$out/dexide.icns" "$1/Contents/Resources/"
    printf '%s????' "$3" > "$1/Contents/PkgInfo"
    cat > "$1/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>Dexide</string>
    <key>CFBundleIconFile</key><string>dexide</string>
    <key>CFBundleIdentifier</key><string>$4</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>Dexide</string>
    <key>CFBundlePackageType</key><string>$3</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    ${5:-}
</dict></plist>
P
    plutil -lint -s "$1/Contents/Info.plist"
    codesign --force --deep --sign - "$1"
}

audio_unit="<key>AudioComponents</key><array><dict>
        <key>name</key><string>Dexide: Dexide</string>
        <key>description</key><string>Six-operator FM synthesizer</string>
        <key>factoryFunction</key><string>GetPluginFactoryAUV2</string>
        <key>manufacturer</key><string>Indy</string>
        <key>type</key><string>aumu</string>
        <key>subtype</key><string>Dxid</string>
        <key>version</key><integer>$((major * 65536 + minor * 256 + patch))</integer>
        <key>sandboxSafe</key><true/>
        <key>resourceUsage</key><dict>
            <key>temporary-exception.files.all.read-write</key><true/>
        </dict>
        <key>tags</key><array><string>Synthesizer</string></array>
    </dict></array>"

id=io.github.indywh.dexide
plugin=$out/bin/libdexide.dylib
pack=$out/Dexide
bundle "$pack/Dexide.app" "$out/bin/dexide" APPL $id
bundle "$pack/Dexide.component" "$plugin" BNDL $id.component "$audio_unit"
bundle "$pack/Dexide.vst3" "$plugin" BNDL $id.vst3
bundle "$pack/Dexide.clap" "$plugin" BNDL $id.clap

cp scripts/mac-install.sh "$pack/install.sh"
if [[ "${1:-}" == "--package" ]]; then
    cp docs/mac.txt "$pack/How to install.txt"
    cp -R LICENSE LICENSES README.md "$pack/"
    rm -f dexide-mac.zip
    ditto -c -k --keepParent "$pack" dexide-mac.zip
    echo "Made dexide-mac.zip"
else
    bash "$pack/install.sh"
fi
