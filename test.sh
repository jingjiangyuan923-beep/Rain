#!/bin/zsh
# Single entry point for the repository's lightweight checks. CI runs the same commands.
#
#   ./test.sh rain   Swift Testing suites for Rain, RainKit, RainSyntax and AppCore
#   ./test.sh line   Swift Testing suites for Line and AppCore
#   ./test.sh rio    Rio checks, delegated to windows/scripts/check.sh
#   ./test.sh docs   Relative links and anchors in every Markdown file, and Rain/Rio color parity
#   ./test.sh assets Rebuild the editor scripts and compare them with the committed ones (needs network)
#   ./test.sh all    rain, line, rio and docs, in that order
#
# Checks never build an app bundle, change version numbers, or touch real windows,
# terminals, Git repositories, or user files. See docs/Testing.md.
set -eu
cd "${0:A:h}"

usage='用法  ./test.sh <rain|line|rio|docs|assets|all>

  rain   Rain、RainKit、RainSyntax 与 AppCore 的 Swift 测试
  line   Line 与 AppCore 的 Swift 测试
  rio    Rio（Windows 11）的格式、静态检查、单元测试与编译检查
  docs   检查所有 Markdown 文档的相对链接与锚点，以及两端配色是否一致
  assets 从源码重新构建编辑器脚本并与已提交的产物比对（需要 Node.js 与网络）
  all    依次运行 rain、line、rio、docs

改动哪一端就运行哪一端；改动共享模块或跨端改动时运行 all。'

run() {
    print -P "%B==> ./test.sh $1%b"
    case $1 in
        rain) swift test -c release --filter '^(AppCoreTests|RainSyntaxTests|RainKitTests|RainTests)\.' ;;
        line) swift test -c release --filter '^(AppCoreTests|LineTests)\.' ;;
        rio) zsh windows/scripts/check.sh ;;
        docs) python3 scripts/check-docs.py && python3 scripts/check-theme.py ;;
        assets) zsh scripts/check-editor-assets.sh ;;
    esac
}

target=${1:-}
(( $# == 1 )) || target=invalid
case "${target:l}" in
    rain|line|rio|docs|assets) run "${target:l}" ;;
    all) for t in rain line rio docs; do run $t; done ;;
    -h|--help) print -r -- "$usage" ;;
    *) print -r -u2 -- "$usage"; exit 2 ;;
esac
