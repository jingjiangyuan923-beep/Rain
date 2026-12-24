#!/bin/zsh
# Stage and destination are siblings on the same volume, so moves are renames.
set -eu
stage=$1
shift
[[ -d "$stage" && "${stage:t}" == .pack.???????? && $# -gt 0 ]] || exit 2
out=${stage:h}
backup="$stage/previous"
published=()
updated=()
committed=false

finish() {
    local file name
    if [[ "$committed" == false ]]; then
        # If recovery itself fails, leave the staging directory intact.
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

# Only advance versions once all requested apps and archives are in place.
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
committed=true
printf '%s\n' "$out"/${^published}
