#!/bin/zsh
set -eu
cd "${0:A:h}"
source scripts/products.sh
select_products "$@"

flags=(-c release)
if (( ${#products} == 1 )); then
    if [[ "${products[1]}" == Rain ]]; then
        flags+=(--filter "^(AppCore|Rain|RainSyntax)Tests\.")
    else
        flags+=(--filter "^(AppCore|${products[1]})Tests\.")
    fi
fi
swift test "${flags[@]}"
