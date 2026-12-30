#!/bin/zsh
# Rebuild the prebuilt editor scripts from source and fail if they differ from the committed ones.
# Needs Node.js and network access (npm ci). Rebuilt files are written in place under
# Sources/Rain/Assets/{Markdown,Office}; on a mismatch, review and commit them, or restore with git.
set -eu
cd "${0:A:h:h}"

(cd MarkdownEditor && npm ci --no-audit --no-fund && npm run build && node notices.mjs)
(cd OfficeEditor && npm ci --no-audit --no-fund && npm run build)

assets=(Sources/Rain/Assets/Markdown Sources/Rain/Assets/Office)
if ! git diff --exit-code --stat -- $assets || [[ -n "$(git ls-files --others --exclude-standard -- $assets)" ]]; then
    print -u2 '编辑器脚本产物与源码不一致：请按 docs/Architecture.md#资源维护 重新生成并提交。'
    exit 1
fi
print '编辑器脚本产物与源码一致。'
