# RainIDE 代理操作手册

本手册是在本仓库工作的所有 AI 代理与贡献者必须遵守的规则。用语约定：**必须**、**禁止**为硬性要求；**应当**为默认做法，偏离时必须在汇报中说明理由。用户在对话中的明确指示优先于本手册。

[基本约定](#基本约定) · [仓库地图](#仓库地图) · [标准工作流程](#标准工作流程) · [检查入口](#检查入口) · [编码约定](#编码约定) · [测试约定](#测试约定) · [文档维护](#文档维护) · [禁止事项](#禁止事项)

## 基本约定

- 远程仓库 `origin` 的拉取和推送地址均为 `git@github.com:jingjiangyuan923/Rain.git`。
- 文档使用中文，[docs/README.en.md](docs/README.en.md) 为首页英文版。代码注释与提交信息使用英文。用户可见文案（菜单、提示、错误信息）使用中文。
- 本仓库包含两套相互独立的实现：macOS 的 Rain 与 Line（Swift，仓库根目录的 SwiftPM 工程），Windows 11 的 Rio（Rust，[windows/](windows/) 下的 Cargo 工程）。两者只共享 `Sources/Rain/Assets/` 中预构建的编辑器脚本。

## 仓库地图

代码必须放在职责对应的位置。模块内部结构见 [开发指南](docs/Architecture.md#模块依赖) 与 [Rio 架构](docs/Rain-Windows.md#模块化架构)，本节只规定边界。

| 路径 | 职责 | 边界（必须遵守） |
|---|---|---|
| [Sources/AppCore](Sources/AppCore) | Rain 与 Line 共用的启动、菜单、终端、文件读取与监听、预览和微指标 | 禁止引用 Rain、Line、RainKit、RainSyntax 中的任何类型。应用级命令和工作区编排放在对应应用 |
| [Sources/RainSyntax](Sources/RainSyntax) | Tree-sitter 解析、高亮查询、行号索引、文本改动跟踪 | 只依赖 AppCore 与 Tree-sitter。禁止依赖 Rain 或 RainKit 的类型 |
| [Sources/RainKit](Sources/RainKit) | Rain 的非界面领域模型：文档持久化、Git 状态与仓库跟踪、项目文件与搜索、布局几何计算 | 只依赖 AppCore 与 RainSyntax。禁止引入 AppKit 视图或窗口类型，使核心逻辑可直接单测 |
| [Sources/Rain](Sources/Rain) | Rain 的窗口、工作区、会话与偏好设置 | Application 管理窗口和菜单，Terminal 管理终端标签和布局，底层分屏与进程管理归 AppCore |
| [Sources/Line](Sources/Line) | 独立终端的窗口、菜单、字体设置与只读预览 | 只依赖 AppCore 与 SwiftTerm，Rain 和 Line 互不引用 |
| `Sources/*/Assets/` | 随应用分发的预构建脚本与许可文件 | 生成产物，禁止手改。修改源码后按[资源维护](docs/Architecture.md#资源维护)重新生成 |
| [MarkdownEditor](MarkdownEditor)、[OfficeEditor](OfficeEditor) | Rain Markdown 与 Office 编辑器的 JavaScript 源码 | 产物同时被 Rio 打包复用，修改后必须同时考虑两端 |
| [Tests](Tests) | 每个 Swift 源码目标对应一个 `<Target>Tests` 测试目标 | 只测纯逻辑，规则见 [测试指南](docs/Testing.md) |
| [Resources](Resources) | Rain 和 Line 的 `Info.plist` 与图标 | 版本号只能由 `./build.sh <app> --bump` 修改 |
| [scripts](scripts) | 打包、版本、资源与文档检查脚本 | 构建脚本禁止调用测试，测试脚本禁止打包 |
| [windows/src/core](windows/src/core) | Rio 的跨平台纯逻辑：目录树、Git 解析、搜索、持久化、布局、偏好 | 禁止依赖 crate 内其他模块，禁止使用 GPUI、wry 或 Win32 界面 API。必须在 `--no-default-features` 下编译和测试 |
| [windows/src/syntax](windows/src/syntax) | Tree-sitter 高亮 | 只依赖 `core` |
| [windows/src/services](windows/src/services) | 文件监听、Git、搜索、语法、微指标等后台协调器 | 禁止依赖 `ui` 与 GPUI，通过消息通道向界面回传结果 |
| [windows/src/editor](windows/src/editor)、[terminal](windows/src/terminal)、[preview](windows/src/preview)、[platform](windows/src/platform) | 文本缓冲、终端会话、文档预览、Win32 封装 | 依赖 GPUI 或 wry 的代码必须放在以 `#[cfg(feature = "ui")]` 隔离的文件中（如 `view.rs`、`webview.rs`） |
| [windows/src/ui](windows/src/ui) | GPUI 界面层 | 仅在 `ui` feature 下编译。业务逻辑必须放在下层模块，界面层只做编排与渲染 |
| [docs](docs) | 全部项目文档 | 见[文档维护](#文档维护) |

## 标准工作流程

每项任务必须按以下顺序推进，禁止跳步：

1. **理解需求**：复述目标与验收标准。需求含糊或与本手册冲突时，先向用户确认再动手。
2. **阅读文档与代码**：阅读相关的 [docs/](docs/) 章节和将要修改的代码及其测试，确认改动属于[仓库地图](#仓库地图)中的哪一层。
3. **小步修改**：每一步只做一件事，保持可编译。禁止顺手重构与任务无关的代码，禁止改动无关文件的格式。
4. **补测试**：新增纯逻辑必须有测试。修复 Bug 必须先补一个能复现问题的回归测试。
5. **运行检查**：按[检查入口](#检查入口)运行对应命令，必须全部通过。
6. **更新文档**：用户可见行为、快捷键、架构、构建或测试流程有变化时，更新对应文档的唯一章节。
7. **汇报**：列出修改的文件、运行过的检查命令及结果、未完成事项与需要用户决定的问题。

**完成的定义**：只有同时满足以下条件，任务才算完成。

- 需求中的每一条验收标准都已实现。
- 新增或修改的纯逻辑有测试覆盖，Bug 修复附有回归测试。
- 对应的 `./test.sh` 检查全部通过，且没有新增编译警告。
- 相关文档已同步，`./test.sh docs` 通过。
- 汇报中如实说明了做了什么、没做什么、哪些需要人工验证。

## 检查入口

[test.sh](test.sh) 是唯一的检查入口，CI 运行同样的命令。改动哪一端就运行哪一端：

| 改动范围 | 必须运行 |
|---|---|
| 仅 Rain（`Sources/Rain`、`Sources/RainKit`、`Tests/RainTests`、`Tests/RainKitTests`） | `./test.sh rain` |
| 仅 Line（`Sources/Line`、`Tests/LineTests`） | `./test.sh line` |
| 仅 Rio（`windows/`） | `./test.sh rio` |
| 仅文档 | `./test.sh docs` |
| AppCore、RainSyntax、`Sources/*/Assets/`、编辑器脚本、`Package.swift`、`test.sh`、`scripts/`、CI，或跨端改动 | `./test.sh all` |
| 编辑器脚本源码或 `Sources/*/Assets/` | 另加 `./test.sh assets` |

检查失败时必须修复后重新运行，禁止跳过、禁用或删除失败的测试来让检查通过。

## 编码约定

**通用**

- 注释用英文，解释“为什么”而不是复述代码。用户可见文案用中文。
- 新代码必须遵循所在文件与模块的既有风格。格式由 [.editorconfig](.editorconfig) 约束。

**Swift**

- 所有 Swift 目标（含测试目标）使用 Swift 6 语言模式，新代码必须满足严格并发检查：界面相关类型标注 `@MainActor`，跨线程传递的值必须是 `Sendable`。禁止用 `@unchecked Sendable` 或 `nonisolated(unsafe)` 掩盖数据竞争，确有必要时必须在注释中说明同步方式。
- 跨模块共享的 API 应当使用 `package` 访问级别，禁止为了测试而改成 `public`。
- 禁止强制解包（`!`）、`try!` 和 `as!`。可失败的操作必须显式处理或向上传递错误。
- 主线程禁止执行阻塞 IO（读写文件、等待进程、网络请求），必须放到后台队列或任务中，结果回到主线程更新界面。
- 需要文件系统、进程或网络的逻辑必须通过协议或闭包注入依赖，使核心逻辑可以被纯逻辑测试覆盖。

**Rust**

- 代码必须通过 `cargo fmt --check` 与 `cargo clippy -- -D warnings`，不得新增警告。
- 非测试代码禁止 `unwrap()`、`expect()`、`dbg!` 和 `todo!`（由 [windows/Cargo.toml](windows/Cargo.toml) 的 clippy lints 检查），必须返回 `Result` 或显式处理。
- `core` 与 `syntax` 禁止引入 UI 依赖。新增平台相关代码必须放在 `platform/`，并为非 Windows 平台提供可编译的回退实现。

## 测试约定

完整规则、模板与测试目录见 [测试指南](docs/Testing.md)。摘要：

- 只写轻量的纯逻辑测试：禁止在自动化测试中创建窗口、启动 PTY 或 Shell、联网、读写真实用户文件、创建临时 Git 仓库或启动 `git` 进程。
- Swift 只使用 Swift Testing。测试文件命名为 `<Feature>Tests.swift`，目录镜像 `Sources` 子目录，每个文件一个同名 `@Suite struct`。
- Rust 测试放在模块末尾的 `#[cfg(test)] mod tests`，必须能在 `--no-default-features` 下运行。
- 以下属于实机检查，**只有用户明确要求或发布前人工验收时才允许运行**：启动终端或登录 Shell、等待自动保存或磁盘通知或 Git 状态刷新、操作真实窗口或重启应用、打开和预览文档（Word、PPT、PDF、Markdown、图片）、对真实文件导入复制改名移动删除、性能基准，以及 [Windows 11 虚拟机验证](docs/Testing.md#windows-11-虚拟机验证)。
- 构建和打包与测试分开，构建脚本不自动运行测试。

## 文档维护

- 项目文档集中在 [docs/](docs/)。每个主题只维护一份详细说明，其他位置必须用相对链接引用，禁止复制内容。
- 主题归属：Rain 用法与快捷键 → [Rain.md](docs/Rain.md)；Line 用法与快捷键 → [Line.md](docs/Line.md)；Rio 用法、架构与构建 → [Rain-Windows.md](docs/Rain-Windows.md)；macOS 安装、架构、构建与发布 → [Architecture.md](docs/Architecture.md)；测试策略与验收清单 → [Testing.md](docs/Testing.md)；贡献流程 → [CONTRIBUTING.md](CONTRIBUTING.md)。
- 首页 [README.md](README.md) 与 [docs/README.en.md](docs/README.en.md) 必须保持内容一致，修改一方必须同步另一方。
- 优先更新已有章节。新增或调整章节时必须同步检查各文档的导航链接，并运行 `./test.sh docs`。
- 文档必须准确、可核实：性能数字必须写明测量条件，禁止使用无法核实的绝对化或营销措辞。

## 禁止事项

除非用户明确要求，禁止：

- 运行上文列出的实机检查或 Windows 11 虚拟机冒烟。
- 运行 `./build.sh <app> --bump`、发布 GitHub Release 或其他发布操作。普通的 `./build.sh <app>` 也只在用户要求打包时运行。
- 执行 `git commit`、`git push`，或改写 Git 历史（`rebase`、`reset --hard`、强制推送）。
- 新增第三方依赖（SwiftPM、Cargo、npm）。确需新增时必须先说明理由并取得用户同意，然后更新 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
- 修改微指标功能的行为（数据来源、刷新频率、显示规则）。
- 手改生成的脚本产物：`Sources/Rain/Assets/Markdown/editor.js`、`Sources/Rain/Assets/Office/main.js` 及各 `Assets` 目录下的 `LICENSE`。必须修改 [MarkdownEditor](MarkdownEditor) 或 [OfficeEditor](OfficeEditor) 的源码后重新生成。
- 手动修改 `Resources/*/Info.plist` 中的版本号与构建号。
- 在代码、文档或脚本中写入个人信息或凭据，包括 IP 地址、用户名、私钥路径和访问令牌。
