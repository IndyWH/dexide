#!/usr/bin/env bash
# Installs Dexide for this user: the desktop app, the CLAP plugin and the VST3 plugin.
# It uses the ready-made programs in prebuilt/ if they are there. With --build it compiles them.
set -euo pipefail
cd "$(dirname "$0")/.."

pre=prebuilt/linux-x86_64
if [[ "${1:-}" == "--build" || ! -f $pre/dexide || "$(uname -m)" != "x86_64" ]]; then
    command -v cargo >/dev/null || { echo "Rust is missing. Get it from https://rustup.rs and run this again."; exit 1; }
    pkg-config --exists alsa || { echo "First run: sudo apt install build-essential pkg-config libasound2-dev"; exit 1; }
    cargo build --release -p dexide-app -p dexide-plugin
    app=target/release/dexide plugin=target/release/libdexide.so
else
    app=$pre/dexide plugin=$pre/libdexide.so
fi

data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$app" "$HOME/.local/bin/dexide"
install -Dm755 "$plugin" "$HOME/.clap/Dexide.clap"
install -Dm755 "$plugin" "$HOME/.vst3/Dexide.vst3/Contents/x86_64-linux/Dexide.so"
install -Dm644 assets/icon/dexide.png "$data/icons/hicolor/512x512/apps/dexide.png"
mkdir -p "$data/applications"
cat > "$data/applications/dexide.desktop" <<D
[Desktop Entry]
Type=Application
Name=Dexide
Comment=Six-operator FM synthesizer
Exec=$HOME/.local/bin/dexide
Icon=dexide
Categories=AudioVideo;Audio;Music;Midi;
StartupWMClass=dexide
D
echo "Dexide is installed."
echo "Start it from your applications, or run: ~/.local/bin/dexide"
echo "Music programs find the plugin in ~/.clap and ~/.vst3 at their next scan."
