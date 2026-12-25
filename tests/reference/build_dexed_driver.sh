#!/usr/bin/env bash
# Builds dexed_driver from a CMake + Ninja build of the original Dexed.
# usage: build_dexed_driver.sh DEXED_BUILD_FOLDER OUTPUT_FILE
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
build=$(cd "$1" && pwd)
flags=$(python3 - "$build/compile_commands.json" <<'P'
import json, shlex, sys
c = next(c for c in json.load(open(sys.argv[1])) if c["file"].endswith("/PluginProcessor.cpp"))
w = shlex.split(c["command"])
print(" ".join(shlex.quote(a) for i, a in enumerate(w[1:], 1)
      if a.startswith(("-D", "-I", "-std")) or a == "-isystem" or w[i - 1] == "-isystem"))
P
)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo '#include "clap-juce-extensions/clap-juce-extensions.h"' > "$tmp/ext.cpp"
eval "g++ -O2 $flags -c '$here/dexed_driver.cpp' -o '$tmp/main.o'"
eval "g++ -O2 $flags -c '$tmp/ext.cpp' -o '$tmp/ext.o'" || true
mapfile -t libs < <(find "$build" -name '*.a')
g++ -o "$2" "$tmp"/*.o -Wl,--start-group "${libs[@]}" -Wl,--end-group \
    $(pkg-config --libs freetype2 fontconfig alsa) -lpthread -ldl -lrt
