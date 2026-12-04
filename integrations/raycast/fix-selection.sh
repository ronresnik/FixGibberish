#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Fix Selected Text Layout
# @raycast.mode silent
# @raycast.packageName FixGibberish

# Optional parameters:
# @raycast.icon ⌨️
# @raycast.description Convert the selected text between keyboard layouts (Hebrew, English, Russian)

open -g "fixgibberish://fix-selection"
