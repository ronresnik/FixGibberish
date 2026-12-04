#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Convert Clipboard Layout
# @raycast.mode silent
# @raycast.packageName FixGibberish

# Optional parameters:
# @raycast.icon 📋
# @raycast.description Convert the clipboard text between keyboard layouts (Hebrew, English, Russian)

open -g "fixgibberish://convert-clipboard"
