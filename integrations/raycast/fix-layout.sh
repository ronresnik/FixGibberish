#!/bin/bash

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Fix Keyboard Layout
# @raycast.mode silent
# @raycast.packageName GibberishFix

# Optional parameters:
# @raycast.icon ⌨️
# @raycast.description Fix the last text typed in the wrong layout (or the selected text)

open -g "gibberishfix://fix"
