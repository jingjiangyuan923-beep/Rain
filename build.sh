#!/bin/zsh
# Package Rain or Line as an ad-hoc-signed arm64 .app and .zip in dist/Release/.
#
#   ./build.sh <rain|line>          Package the version recorded in Resources/<App>/Info.plist.
#                                   No tracked file is modified.
#   ./build.sh <rain|line> --bump   Advance the version and build number, package them, and
#                                   write the new Info.plist back only after publishing succeeds.
#
# Everything is assembled in a private staging directory under dist/Release/.
# scripts/publish.sh then swaps the artifacts into place with same-volume renames and
# restores the previous artifacts (and Info.plist, with --bump) if any step fails.
# Packaging never runs tests; see test.sh.
set -eu
cd "${0:A:h}"

usage='用法  ./build.sh <rain|line> [--bump]

  rain | line   构建并打包所选应用，产物写入 dist/Release/
  --bump        推进版本号与构建号，打包成功后写回 Resources/<App>/Info.plist

不加 --bump 时按 Info.plist 中的当前版本打包，不修改仓库中的文件。'

bump=false
args=()
for arg in "$@"; do
    if [[ "$arg" == --bump ]]; then
        bump=true
    else
        args+=("$arg")
    fi
done
if (( ${#args} != 1 )); then
    print -r -u2 -- "$usage"
    exit 2
fi
case "${args[1]:l}" in
    rain) name=Rain ;;
    line) name=Line ;;
    -h|--help) print -r -- "$usage"; exit 0 ;;
    *) print -r -u2 -- "$usage"; exit 2 ;;
esac

# Serialize packaging so two overlapping builds cannot publish (or bump) at the same time.
out="$PWD/dist/Release"
mkdir -p "$out"
zmodload zsh/system
: >> "$PWD/dist/.pack.lock"
zsystem flock -f pack_lock "$PWD/dist/.pack.lock"

swift build -c release --arch arm64 --product "$name"
bin=$(swift build -c release --arch arm64 --show-bin-path)

# The staging directory is removed on any early exit until publish.sh takes it over.
stage=$(mktemp -d "$out/.pack.XXXXXXXX")
trap 'rm -r "$stage" </dev/null' EXIT

# Use the checked-in .icns when present; otherwise render one from the source artwork.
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

# Write the bundle's Info.plist: either the current version, or the next one with --bump.
write_info_plist() {
    local name=$1 plist=$2
    local template="Resources/$name/Info.plist"
    if [[ "$bump" == true ]]; then
        # publish.sh compares against this snapshot to detect concurrent edits and to roll back.
        install -m 644 "$template" "$stage/$name.original.plist"
        /bin/zsh scripts/next-version.sh < "$stage/$name.original.plist" > "$plist"
    else
        install -m 644 "$template" "$plist"
    fi
    local version build mode
    version=$(plutil -extract CFBundleShortVersionString raw "$plist")
    build=$(plutil -extract CFBundleVersion raw "$plist")
    if [[ "$bump" == true ]]; then mode='推进版本'; else mode='沿用当前版本'; fi
    printf '%s %s (build %s) · %s\n' "$name" "$version" "$build" "$mode"
}

package_app() {
    local name=$1
    local app="$stage/$name.app" bundle="RainIDE_$name.bundle"
    local resources="$app/Contents/Resources"
    mkdir -p "$app/Contents/MacOS" "$resources"
    # Strip only the bundled copy; the SwiftPM build directory keeps its debug symbols.
    strip -o "$app/Contents/MacOS/$name" "$bin/$name"
    write_info_plist "$name" "$app/Contents/Info.plist"
    install -m 644 LICENSE "$resources/LICENSE.txt"
    install -m 644 THIRD_PARTY_NOTICES.md "$resources/THIRD_PARTY_NOTICES.md"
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

package_app "$name"

# Hand cleanup to the publisher before it moves any existing artifacts.
publish_flags=()
if [[ "$bump" == true ]]; then
    publish_flags=(--bump)
fi
trap - EXIT
./scripts/publish.sh "${publish_flags[@]}" "$stage" "$name.app" "$name.zip"
