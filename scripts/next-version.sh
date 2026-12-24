#!/bin/zsh
# Read the last release's XML plist and emit the next one without modifying it.
set -euo pipefail
plist=$(cat)
version=$(plutil -extract CFBundleShortVersionString raw - <<< "$plist")
build=$(plutil -extract CFBundleVersion raw - <<< "$plist")
if [[ $version != <->.<->.<-> || $build != <-> ]]; then
    print -u2 "版本号应为三段数字，构建号应为整数。当前值为 $version ($build)"
    exit 1
fi
next="${version%.*}.$(( ${version##*.} + 1 ))"
plutil -replace CFBundleShortVersionString -string "$next" -o - - <<< "$plist" |
    plutil -replace CFBundleVersion -string "$(( build + 1 ))" -o - -
