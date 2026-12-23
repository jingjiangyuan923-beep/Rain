#!/bin/zsh
set -eu
cd "${0:A:h:h}"
out="$1"
mkdir -p "$out/Licenses"
for grammar in swift python javascript typescript c cpp go rust bash json; do
    repo=".build/checkouts/tree-sitter-$grammar"
    install -m 644 "$repo/queries/highlights.scm" "$out/$grammar.scm"
    install -m 644 "$repo/LICENSE" "$out/Licenses/$grammar.txt"
done
install -m 644 .build/checkouts/tree-sitter-javascript/queries/highlights-jsx.scm "$out/jsx.scm"
install -m 644 .build/checkouts/tree-sitter/LICENSE "$out/Licenses/tree-sitter.txt"
install -m 644 .build/checkouts/tree-sitter/lib/src/unicode/LICENSE "$out/Licenses/unicode.txt"
