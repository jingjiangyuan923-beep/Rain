# 贡献指南

感谢你愿意改进 RainIDE！本文说明提交改动的基本流程。构建细节见 [开发指南](docs/Architecture.md#构建与测试) 与 [Rio 构建与打包](docs/Rain-Windows.md#构建与打包)，测试规则见 [测试指南](docs/Testing.md)，这里不再重复。使用 AI 代理开发时，代理必须遵守 [AGENTS.md](AGENTS.md)。

## 开始之前

- 修复明显的 Bug 或文档错误可以直接提交 Pull Request。
- 新功能、交互变化或新增第三方依赖，请先开 [Issue](https://github.com/jingjiangyuan923/Rain/issues/new/choose) 讨论，确认方向后再动手。
- 安全问题请按 [SECURITY.md](SECURITY.md) 私密报告。

## 环境要求

| 目标 | 需要 |
|---|---|
| Rain / Line（macOS） | Apple 芯片 Mac、macOS 14 或更高版本、Swift 6.2 或更高版本（随 Xcode 26 提供） |
| Rio（Windows 11） | Rust stable 工具链。在 macOS 上交叉编译还需要 `llvm` 与 `cargo-xwin`；在 Windows 上原生构建需要 MSVC 生成工具 |
| 编辑器脚本（仅修改 `MarkdownEditor/`、`OfficeEditor/` 时） | Node.js 与 npm |

## 常用命令

```sh
./test.sh rain        # Rain + RainKit + RainSyntax + AppCore 的轻量测试
./test.sh line        # Line + AppCore 的轻量测试
./test.sh rio         # Rio 的格式、clippy、单元测试与编译检查
./test.sh docs        # 文档链接检查
./test.sh all         # 全部检查

swift build -c release   # 只编译 macOS 代码，不打包
./build.sh rain          # 打包 Rain（不改版本号），产物在 dist/Release/
./build.sh line          # 打包 Line（不改版本号），产物在 dist/Release/
```

改动哪一端就运行哪一端；改动共享模块（AppCore、RainSyntax、编辑器脚本）或跨端改动时运行 `./test.sh all`。打包与版本推进流程见 [打包与发布](docs/Architecture.md#打包与发布)，贡献者无需运行 `--bump`。

## 提交规范

- 每个 Pull Request 只做一件事，保持改动小而完整。
- 提交信息使用英文，首行用祈使句概括改动，不超过 72 个字符，例如 `Fix split focus after closing the last tab`。需要时空一行写明原因与影响。
- PR 描述说明改动内容、影响范围和验证方式，并勾选 [PR 模板](.github/PULL_REQUEST_TEMPLATE.md) 中的检查项。
- 不要提交 `Resources/*/Info.plist` 的版本号变化、`dist/` 中的产物或本地配置文件。

## 代码风格

- 遵循所在文件的既有风格，格式由 [.editorconfig](.editorconfig) 约束。Rust 代码必须通过 `cargo fmt` 与 `cargo clippy`。
- 代码注释使用英文，用户可见文案使用中文。
- 遵守模块边界：AppCore 不引用应用层，Rain 与 Line 互不引用，Rio 的 `core` 不依赖界面层。完整约定见 [AGENTS.md](AGENTS.md#编码约定)。
- 不要手改 `Sources/*/Assets/` 下的生成脚本，按 [资源维护](docs/Architecture.md#资源维护) 从源码重新生成。

## 测试范围

自动化测试只覆盖纯逻辑，不创建窗口、不启动终端、不联网、不读写真实文件。新增逻辑请补测试，修复 Bug 请附回归测试。窗口、终端、预览、Git 刷新等场景在发布前按 [人工验收清单](docs/Testing.md#发布前人工验收清单) 手动检查。

## 文档

文档集中在 [docs/](docs/)，每个主题只维护一份详细说明。用户可见行为变化时，请更新对应的使用指南；修改首页时，请同步 [README.md](README.md) 与 [docs/README.en.md](docs/README.en.md)。

## 许可

提交贡献即表示你同意以 [MIT 许可证](LICENSE) 发布你的改动。
