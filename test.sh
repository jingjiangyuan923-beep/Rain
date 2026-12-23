#!/bin/zsh
set -eu
cd "${0:A:h}"
source scripts/products.sh
select_products "$@"

flags=(-c release --no-parallel)
for name in "${products[@]}"; do
    case "$name" in
        Rain)
            swift test "${flags[@]}" --filter RainTests
            ;;
        Line)
            # Run the shared macOS color panel in its own process.
            swift test "${flags[@]}" --filter LineTests --skip fontPanelDismissesOnTerminalClick
            swift test "${flags[@]}" --skip-build --filter fontPanelDismissesOnTerminalClick
            ;;
    esac
done
