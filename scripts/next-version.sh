#!/bin/zsh
# Read an XML Info.plist on stdin and print it with the next version on stdout.
# The input file is never modified. Used by `./build.sh <app> --bump`.
#
#   CFBundleShortVersionString  X.Y.Z, where Y and Z are single digits that carry
#                               over in base 10: 1.2.9 -> 1.3.0, 1.9.9 -> 2.0.0
#   CFBundleVersion             integer build number, incremented by one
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
