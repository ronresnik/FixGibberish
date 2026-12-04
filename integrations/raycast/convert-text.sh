#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Convert Text Layout
# @raycast.mode compact
# @raycast.packageName GibberishFix
# @raycast.argument1 { "type": "text", "placeholder": "text typed in the wrong layout" }

# Optional parameters:
# @raycast.icon 🔤
# @raycast.description Convert text between keyboard layouts (Hebrew, English, Russian) and copy the result

BIN="/Applications/GibberishFix.app/Contents/MacOS/gibberishfix"
[ -x "$BIN" ] || BIN="$HOME/Applications/GibberishFix.app/Contents/MacOS/gibberishfix"
if [ ! -x "$BIN" ]; then
  echo "GibberishFix.app not found in /Applications"
  exit 1
fi
out="$("$BIN" convert -- "$1")"
printf '%s' "$out" | pbcopy
echo "Copied: $out"
