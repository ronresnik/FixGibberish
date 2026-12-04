#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Convert Clipboard Layout
# @raycast.mode silent
# @raycast.packageName GibberishFix

# Optional parameters:
# @raycast.icon 📋
# @raycast.description Convert the clipboard text between keyboard layouts (Hebrew, English, Russian)

open -g "gibberishfix://convert-clipboard"
