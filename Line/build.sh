#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
swift build -c release --product Line
bin="$(swift build -c release --show-bin-path)"
app="${LINE_APP_PATH:-dist/Line.app}"
icons=".build/Line.iconset"
rm -rf "$app" "$icons"
mkdir -p "$icons" "$app/Contents/MacOS" "$app/Contents/Resources"
ditto "$bin/Line_Line.bundle" "$app/Contents/Resources/Line_Line.bundle"
swift scripts/Icon.swift "$icons"
iconutil -c icns "$icons" -o "$app/Contents/Resources/Line.icns"
if command -v pngquant >/dev/null 2>&1; then
    swift scripts/CompactIcon.swift "$app/Contents/Resources/Line.icns"
fi
# Keep the SwiftPM executable and dSYM intact for debugging.
strip -o "$app/Contents/MacOS/Line" "$bin/Line"
install -m 644 Resources/Info.plist "$app/Contents/Info.plist"
install -m 644 .build/checkouts/SwiftTerm/LICENSE "$app/Contents/Resources/SwiftTerm-LICENSE.txt"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - --identifier local.fan.line "$app"
codesign --verify --strict "$app"
if [[ "$app" == /* ]]; then
    printf '已构建 %s\n' "$app"
else
    printf '已构建 %s/%s\n' "$PWD" "$app"
fi
