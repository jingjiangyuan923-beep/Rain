#!/bin/zsh
# Stage and destination are siblings on the same volume, so moves are renames.
set -eu
stage=$1
shift
[[ -d "$stage" && "${stage:t}" == .pack.???????? && $# -gt 0 ]] || exit 2
out=${stage:h}
backup="$stage/previous"
published=()
committed=false

finish() {
    local file
    if [[ "$committed" == false ]]; then
        # If recovery itself fails, leave the staging directory intact.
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
committed=true
printf '%s\n' "$out"/${^published}
