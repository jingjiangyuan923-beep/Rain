#!/bin/zsh
set -eu
cd "${0:A:h}"
source scripts/products.sh
select_products "$@"

flags=(-c release)
if (( ${#products} == 1 )); then flags+=(--filter "${products[1]}Tests"); fi
swift test "${flags[@]}"
