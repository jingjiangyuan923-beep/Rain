#!/bin/zsh
# Single entry point for the repository's lightweight checks. CI runs the same commands.
#
#   ./test.sh rain   Swift Testing suites for Rain, RainKit, RainSyntax and the shared AppCore
#   ./test.sh line   Swift Testing suites for Line and the shared AppCore
#   ./test.sh rio    Rio checks, delegated to windows/scripts/check.sh
#   ./test.sh docs   Relative links and anchors in every Markdown file
#   ./test.sh all    Everything above, in that order
#
# Checks never build an app bundle, change version numbers, or touch real windows,
# terminals, Git repositories, or user files. See docs/Testing.md.
set -eu
cd "${0:A:h}"

usage='用法  ./test.sh <rain|line|rio|docs|all>

  rain   Rain、RainKit、RainSyntax 与 AppCore 的 Swift 测试
  line   Line 与 AppCore 的 Swift 测试
  rio    Rio（Windows 11）的格式、静态检查、单元测试与编译检查
  docs   检查所有 Markdown 文档的相对链接与锚点
  all    依次运行以上全部检查

改动哪一端就运行哪一端；改动共享模块或跨端改动时运行 all。'

# Swift Testing suites run in the release configuration, filtered to one app's targets.
swift_tests() {
    swift test -c release --filter "$1"
}

run() {
    print -P "%B==> ./test.sh $1%b"
    case $1 in
        rain) swift_tests '^(AppCoreTests|RainSyntaxTests|RainKitTests|RainTests)\.' ;;
        line) swift_tests '^(AppCoreTests|LineTests)\.' ;;
        rio) zsh windows/scripts/check.sh ;;
        docs) python3 scripts/check-docs.py ;;
    esac
}

target=${1:-}
(( $# == 1 )) || target=invalid
case "${target:l}" in
    rain|line|rio|docs) run "${target:l}" ;;
    all) for t in rain line rio docs; do run $t; done ;;
    -h|--help) print -r -- "$usage" ;;
    *) print -r -u2 -- "$usage"; exit 2 ;;
esac
