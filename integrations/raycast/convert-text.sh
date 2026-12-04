#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Convert Text Layout
# @raycast.mode compact
# @raycast.packageName FixGibberish
# @raycast.argument1 { "type": "text", "placeholder": "text typed in the wrong layout" }

# Optional parameters:
# @raycast.icon 🔤
# @raycast.description Convert text between keyboard layouts (Hebrew, English, Russian) and copy the result

BIN="/Applications/FixGibberish.app/Contents/MacOS/fixgibberish"
[ -x "$BIN" ] || BIN="$HOME/Applications/FixGibberish.app/Contents/MacOS/fixgibberish"
if [ ! -x "$BIN" ]; then
  echo "FixGibberish.app not found in /Applications"
  exit 1
fi
out="$("$BIN" convert -- "$1")"
printf '%s' "$out" | pbcopy
echo "Copied: $out"
