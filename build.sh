#!/bin/zsh
set -eu
cd "${0:A:h}"
source scripts/products.sh
select_products "$@"

# Serialize releases so two overlapping builds cannot publish the same version.
out="$PWD/dist/Release"
mkdir -p "$out"
zmodload zsh/system
: >> "$PWD/dist/.pack.lock"
zsystem flock -f pack_lock "$PWD/dist/.pack.lock"

flags=(-c release --arch arm64)
if (( ${#products} == 1 )); then flags+=(--product "$products[1]"); fi
swift build "${flags[@]}"
bin=$(swift build -c release --arch arm64 --show-bin-path)
stage=$(mktemp -d "$out/.pack.XXXXXXXX")
trap 'rm -r "$stage" </dev/null' EXIT

make_icon() {
    local name=$1 target=$2
    if [[ -f "Resources/$name/$name.icns" ]]; then
        cp "Resources/$name/$name.icns" "$target"
    else
        swift scripts/Icon.swift "$name" "$stage/$name.iconset"
        iconutil -c icns "$stage/$name.iconset" -o "$target"
        if command -v pngquant >/dev/null 2>&1; then
            swift scripts/CompactIcon.swift "$target"
        fi
    fi
}

package_app() {
    local name=$1
    local app="$stage/$name.app" bundle="RainIDE_$name.bundle"
    local resources="$app/Contents/Resources"
    mkdir -p "$app/Contents/MacOS" "$resources"
    strip -o "$app/Contents/MacOS/$name" "$bin/$name"
    local plist="$app/Contents/Info.plist"
    install -m 644 "Resources/$name/Info.plist" "$stage/$name.original.plist"
    /bin/zsh scripts/next-version.sh < "$stage/$name.original.plist" > "$plist"
    printf '%s %s (build %s)\n' "$name" "$(plutil -extract CFBundleShortVersionString raw "$plist")" "$(plutil -extract CFBundleVersion raw "$plist")"
    install -m 644 .build/checkouts/SwiftTerm/LICENSE "$resources/SwiftTerm-LICENSE.txt"
    make_icon "$name" "$resources/$name.icns"
    ditto "$bin/$bundle" "$resources/$bundle"
    if [[ "$name" == Rain ]]; then
        ./scripts/syntax-resources.sh "$resources/NativeSyntax"
    fi
    plutil -lint "$app/Contents/Info.plist"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --norsrc --keepParent "$app" "$stage/$name.zip"
}

artifacts=()
for name in "${products[@]}"; do
    package_app "$name"
    artifacts+=("$name.app" "$name.zip")
done
if (( ${#products} == 2 )); then
    mkdir "$stage/Rain-Line"
    for name in "${products[@]}"; do
        ditto "$stage/$name.app" "$stage/Rain-Line/$name.app"
    done
    ditto -c -k --norsrc --keepParent "$stage/Rain-Line" "$stage/Rain-Line.zip"
    artifacts+=(Rain-Line.zip)
fi

# Hand cleanup to the publisher before it moves any existing releases.
trap - EXIT
./scripts/publish.sh "$stage" "${artifacts[@]}"
