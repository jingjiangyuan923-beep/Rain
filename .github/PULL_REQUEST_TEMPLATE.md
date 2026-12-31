## 改动内容

<!-- 这次改了什么、为什么改。关联 Issue 请写 Closes #123。 -->

## 影响范围

- [ ] Rain / RainKit（macOS）
- [ ] Line（macOS）
- [ ] AppCore / RainSyntax（共享模块）
- [ ] Rio（Windows 11）
- [ ] 文档 / 构建脚本 / CI

## 检查清单

- [ ] 已按影响范围运行 `./test.sh rain|line|rio|docs`；改动共享模块或跨端时已运行 `./test.sh all`，全部通过
- [ ] 新增逻辑或修复 Bug 时已补充测试（Bug 修复附回归测试），遵循 [测试指南](../docs/Testing.md)
- [ ] 用户可见的行为、快捷键、构建或发布流程有变化时，已更新 [docs/](../docs/) 中对应的唯一章节
- [ ] 未新增第三方依赖；如有新增，已在 Issue 中获得同意并更新 [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)
- [ ] 未手改生成的脚本（`Sources/*/Assets/` 下的 `editor.js`、`main.js` 等），未提交 Info.plist 版本号变更（发布除外）

## 人工验证（如适用）

<!-- 涉及窗口、终端、预览、Git、自动保存等无法自动化的场景时，说明手动验证了哪些步骤，可参考 docs/Testing.md 的发布前人工验收清单。 -->
