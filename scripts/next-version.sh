#!/bin/zsh
# Read the last release's XML plist and emit the next one without modifying it.
set -euo pipefail
plist=$(cat)
version=$(plutil -extract CFBundleShortVersionString raw - <<< "$plist")
build=$(plutil -extract CFBundleVersion raw - <<< "$plist")
if [[ $version != <->.[0-9].[0-9] || $build != <-> ]]; then
    print -u2 "版本号应为 X.Y.Z（后两段为 0-9），构建号应为整数。当前值为 $version ($build)"
    exit 1
fi
IFS=. read -r major minor patch <<< "$version"
next_num=$(( 10#$major * 100 + 10#$minor * 10 + 10#$patch + 1 ))
next="$(( next_num / 100 )).$(( (next_num / 10) % 10 )).$(( next_num % 10 ))"
plutil -replace CFBundleShortVersionString -string "$next" -o - - <<< "$plist" |
    plutil -replace CFBundleVersion -string "$(( 10#$build + 1 ))" -o - -
