#!/usr/bin/env bash
# Copies Dexide from this folder into your own Applications and plugin folders.
set -euo pipefail
cd "$(dirname "$0")"

plugins="$HOME/Library/Audio/Plug-Ins"
put() {
    mkdir -p "$2"
    rm -rf "${2:?}/$1"
    cp -R "$1" "$2/"
    # macOS blocks downloaded programs that Apple has not been paid to check. This lifts it for Dexide only.
    xattr -dr com.apple.quarantine "$2/$1" 2>/dev/null || true
}
put Dexide.app "$HOME/Applications"
put Dexide.component "$plugins/Components"
put Dexide.vst3 "$plugins/VST3"
put Dexide.clap "$plugins/CLAP"
killall -9 AudioComponentRegistrar 2>/dev/null || true

echo "Dexide is installed. The app is in the Applications folder of your home folder."
echo "In Logic, look under AU Instruments, Dexide. If Logic was open, close it and start it again."
