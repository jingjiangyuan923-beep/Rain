#!/bin/zsh
# Move packaged artifacts from a staging directory into dist/Release/.
#
#   publish.sh [--bump] <stage> <artifact>...
#
# <stage> is the .pack.XXXXXXXX directory created by build.sh. It sits next to the
# destination on the same volume, so every move is an atomic rename. Existing
# artifacts are parked in <stage>/previous until all new ones are in place.
#
# With --bump, the Info.plist inside each published .app is written back to
# Resources/<App>/Info.plist, but only after every artifact has been published.
# Any failure restores the previous artifacts and Info.plist files.
set -eu

bump=false
if [[ "${1:-}" == --bump ]]; then
    bump=true
    shift
fi
stage=${1:-}
(( $# > 0 )) && shift
[[ -d "$stage" && "${stage:t}" == .pack.???????? && $# -gt 0 ]] || exit 2
out=${stage:h}
backup="$stage/previous"
published=()
updated=()
committed=false

# Runs on every exit. Until `committed` is set, undo whatever has been done so far.
finish() {
    local file name
    if [[ "$committed" == false ]]; then
        # If recovery itself fails, leave the staging directory intact for inspection.
        for name in "${updated[@]}"; do
            mv -f "$stage/$name.original.plist" "Resources/$name/Info.plist" || return 1
        done
        for file in "${published[@]}"; do
            mv "$out/$file" "$stage/$file" || return 1
        done
        for file in "$backup"/*(N); do
            mv "$file" "$out/" || return 1
        done
    fi
    rm -r "$stage" </dev/null
}
mkdir "$backup"
trap finish EXIT

for file in "$@"; do
    [[ "$file" == "${file:t}" && -e "$stage/$file" ]] || exit 2
    if [[ -e "$out/$file" || -L "$out/$file" ]]; then
        mv "$out/$file" "$backup/$file"
    fi
    mv "$stage/$file" "$out/$file"
    published+=("$file")
done

# Advance versions only once all requested apps and archives are in place.
if [[ "$bump" == true ]]; then
    for file in "${published[@]}"; do
        [[ "$file" == Rain.app || "$file" == Line.app ]] || continue
        name=${file:r}
        plist="Resources/$name/Info.plist"
        if ! cmp -s "$stage/$name.original.plist" "$plist"; then
            print -u2 "$plist 在打包期间发生了变化，取消发布。"
            exit 1
        fi
        install -m 644 "$out/$file/Contents/Info.plist" "$stage/$name.next.plist"
        mv -f "$stage/$name.next.plist" "$plist"
        updated+=("$name")
    done
fi
committed=true
printf '%s\n' "$out"/${^published}
