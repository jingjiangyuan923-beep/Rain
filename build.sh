#!/bin/zsh
set -eu
cd "${0:A:h}"
swift build -c release --arch arm64
app="$PWD/dist/Release/Rain.app"
rm -rf "$app"
mkdir -p "$app/Contents/"{MacOS,Resources}
# Strip only the packaged copy, before signing. Keep the build and dSYM for debugging.
strip -o "$app/Contents/MacOS/Rain" .build/release/Rain
cp Resources/Info.plist "$app/Contents/"
cp Resources/Rain.icns "$app/Contents/Resources/"
cp -f .build/checkouts/SwiftTerm/LICENSE* "$app/Contents/Resources/"
ditto Resources/Markdown "$app/Contents/Resources/Markdown"
ditto Resources/Office "$app/Contents/Resources/Office"
ditto Resources/Syntax "$app/Contents/Resources/Syntax"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
