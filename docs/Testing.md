# 测试指南

[项目首页](../README.md) · [开发指南](Architecture.md) · [Rio（Windows 11 版）](Rain-Windows.md) · [贡献指南](../CONTRIBUTING.md) · [代理操作手册](../AGENTS.md)

本文是测试主题的唯一详细说明：测试策略、目录与命名、如何新增测试、各目标的覆盖范围，以及无法自动化场景的人工验收清单。

[测试策略](#测试策略) · [运行检查](#运行检查) · [目录与命名](#目录与命名) · [新增测试](#新增测试) · [测试目录](#测试目录) · [发布前人工验收清单](#发布前人工验收清单) · [Windows 11 虚拟机验证](#windows-11-虚拟机验证)

## 测试策略

自动化测试只覆盖**纯逻辑**：给定输入，断言输出或状态变化，不依赖真实环境。

| 自动化测试中允许 | 自动化测试中禁止 |
|---|---|
| 值类型与状态机（布局、标签、分屏、Git 状态解析） | 创建窗口、视图或 WebView |
| 字符串与路径处理（转义、格式识别、相对路径解析） | 启动 PTY、Shell 或其他子进程，包括 `git` |
| 内存中的文本缓冲、行索引、语法映射 | 联网，包括微指标行情请求 |
| 通过协议或闭包注入的文件、进程、时钟替身 | 读写真实用户文件，创建临时 Git 仓库 |
| 仓库内只读的小型夹具文件（`Fixtures/`） | 等待自动保存、磁盘通知或 Git 刷新等计时行为 |

**这样划分的原因**：窗口、终端、文件监听和 Git 刷新依赖系统调度与时序，在 CI 和不同机器上容易不稳定，运行也慢；它们的正确性由下文的[发布前人工验收清单](#发布前人工验收清单)保证。把可测试的决策逻辑从这些边界中抽出来，用纯逻辑测试覆盖，既快又稳定。代码难以测试时，应当先把逻辑与 IO 分离，而不是在测试中启动真实环境。

**Bug 修复必须附回归测试**：先写一个在修复前失败的测试，再修复代码。问题只能在实机复现时，必须把触发问题的判断逻辑抽成可测试的纯函数；确实无法抽离时，在 PR 中说明原因，并把复现步骤补充到人工验收清单。

## 运行检查

[test.sh](../test.sh) 是唯一入口，CI（[ci.yml](../.github/workflows/ci.yml)）运行同样的命令。

| 命令 | 内容 |
|---|---|
| `./test.sh rain` | 以 release 模式筛选 `AppCoreTests`、`RainSyntaxTests`、`RainKitTests`、`RainTests` |
| `./test.sh line` | 以 release 模式筛选 `AppCoreTests`、`LineTests` |
| `./test.sh rio` | 委托 [windows/scripts/check.sh](../windows/scripts/check.sh)：格式与静态检查、`cargo test --no-default-features --lib`、macOS 上的界面编译检查，以及用 `cargo-xwin` 做的 Windows ARM64 / x64 交叉 clippy。未安装 `cargo-xwin` 时直接失败；CI 的 macOS 任务设置 `RIO_SKIP_XWIN=1`，Windows 目标改由原生 Windows 任务检查 |
| `./test.sh docs` | [scripts/check-docs.py](../scripts/check-docs.py) 检查所有 Markdown 的相对链接与锚点；[scripts/check-theme.py](../scripts/check-theme.py) 比对两端的界面色、终端色、16 色、语法色和文件图标色 |
| `./test.sh assets` | [scripts/check-editor-assets.sh](../scripts/check-editor-assets.sh) 从源码重新构建编辑器脚本，与已提交的产物不一致时失败。需要 Node.js 和网络，不包含在 `all` 中，CI 单独运行 |
| `./test.sh all` | 依次运行 `rain`、`line`、`rio`、`docs` |

改动范围与应运行的命令见 [AGENTS.md 检查入口](../AGENTS.md#检查入口)。

## 目录与命名

### Swift

- 只使用 [Swift Testing](https://developer.apple.com/documentation/testing)（`import Testing`、`@Suite`、`@Test`、`#expect`、`#require`），不使用 XCTest。
- 每个源码目标对应一个测试目标：`AppCore` → `Tests/AppCoreTests`，`RainSyntax` → `Tests/RainSyntaxTests`，`RainKit` → `Tests/RainKitTests`，`Rain` → `Tests/RainTests`，`Line` → `Tests/LineTests`。
- 测试文件命名为 `<Feature>Tests.swift`，目录镜像 `Sources` 的子目录。例如 `Sources/RainKit/Layout/ConsoleLayout.swift` 的测试放在 `Tests/RainKitTests/Layout/ConsoleLayoutTests.swift`。
- 每个文件一个与文件同名的 `@Suite struct`。测试函数名用英文描述行为，例如 `closingLastTabOnOneSideCollapsesSplit`。
- 夹具文件放在 `Tests/<Target>/Fixtures/`，必须小而可读，并在 `Package.swift` 中声明为测试资源。

### Rust

- 单元测试放在被测模块末尾的 `#[cfg(test)] mod tests`。跨模块的纯逻辑测试可以放在 `windows/tests/`。
- 测试必须能在 `--no-default-features`（不编译 GPUI 界面层）下运行。
- 测试函数用 snake_case 描述行为，例如 `quotes_paths_with_spaces_for_powershell`。
- 测试代码中允许 `unwrap()` 与 `expect()`（见 [windows/clippy.toml](../windows/clippy.toml)），非测试代码禁止。

## 新增测试

### Swift 模板

```swift
import RainKit
import Testing

@Suite struct ConsoleLayoutTests {
    @Test func closingCurrentSelectsNeighbor() {
        var layout = ConsoleLayout<Int>()
        layout.append(1)
        layout.append(2)
        layout.remove(2)
        #expect(layout.current == 1)
    }
}
```

需要文件、进程或时钟的逻辑，应当让被测类型接收一个协议或闭包（例如 `read: (URL) throws -> Data`），测试中传入内存实现，而不是读写磁盘。

### Rust 模板

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_paths_with_spaces_for_powershell() {
        let text = shell_drop_text(&[r"C:\My Docs\a b.txt".into()], ShellKind::PowerShell);

        assert_eq!(text.as_deref(), Some(r"'C:\My Docs\a b.txt'"));
    }
}
```

## 测试目录

各测试目标的覆盖范围。新增测试文件时必须同步更新本节。

### AppCoreTests

| 文件 | 覆盖内容 |
|---|---|
| `App/ResourceLimitsTests.swift` | 进程文件描述符软上限（`RLIMIT_NOFILE`）目标值与系统上限边界计算 |
| `IO/FileFormatsTests.swift` | 文件格式分类、目录排除与 SHA-256 文件指纹跟踪 |
| `Preview/PreviewSecurityTests.swift` | 预览 HTML 转义、CSP 构建与本地资源路径越界拦截 |
| `Stocks/StockQuoteTests.swift` | 微指标代码顺序与数量限制、A/港/美股行情数据解析 |
| `Terminal/CoalescedMainSignalTests.swift` | 后台线程的连续通知合并为一次主线程回调，回调执行后的新通知再次触发 |
| `Terminal/ShellPathTests.swift` | 登录 Shell 的 `PATH`：缺失时使用系统默认值，补充 Homebrew 路径时保持原顺序、不重复、丢弃空项 |
| `Terminal/LoginShellTests.swift` | 登录 Shell 账户与环境变量优先级解析、回退及短程序名提取 |
| `Terminal/TerminalTests.swift` | 终端配色、焦点恢复、路径转义、剪贴板文件读取、Shell 环境与图像协议配置、链接点击保护 |
| `Terminal/TerminalPaletteTests.swift` | 终端 16 色数量与 SwiftTerm 通道换算，亮黑色对终端背景的对比度不低于 4.5:1 |
| `Terminal/LocalPathTests.swift` | 终端输出中相对路径、带引号与带行列号后缀的本地路径解析，文件和项目目录分派，拒绝非本地路径 |
| `Terminal/PaneLayoutTests.swift` | 嵌套分屏与方向邻居、含留白点击命中、紧凑窗口判定、分隔线最小尺寸限制与关闭分屏保留存活节点 |
| `UI/UserPromptingTests.swift` | 确认弹窗的按钮顺序（取消在前）与结果映射、文本输入弹窗回传答案（通过可替换的 `UserPrompting` 测试，不弹出真实窗口） |

### RainSyntaxTests

| 文件 | 覆盖内容 |
|---|---|
| `PendingPaintTests.swift` | 待绘制高亮区间只取相交部分且只取一次、替换时保留范围外的旧区间、随插入删除平移、被整体替换的区间丢弃、新输入文字沿用相邻颜色 |
| `GrammarTests.swift` | 扩展名与 Shell 配置文件到语法的映射、各语法的查询与语言声明 |
| `TextIndexTests.swift` | 跨块增量行号索引、文本改动与撤回跟踪、UTF-16 偏移到字节行列转换 |

### RainKitTests

| 文件 | 覆盖内容 |
|---|---|
| `Documents/DocumentPersistenceTests.swift` | 基线重置、脏状态与撤回检测、外部改动自动重载与冲突保护、后台写入期间继续编辑保留脏标记 |
| `Documents/PathRelocationTests.swift` | 文件夹移动或重命名后嵌套路径映射到新位置，按路径分量比较，不把 `/a/bc` 当作 `/a/b` 的子项 |
| `Documents/PreviewKindTests.swift` | 预览与源码编辑加载策略、格式可编辑性能力映射 |
| `Git/GitStatusTests.swift` | Porcelain 状态解析、祖先目录直方图增量合并、异常截断记录容错与中文状态描述 |
| `Git/GitTrackerTests.swift` | 项目外关闭文档的仓库回收集合计算、无副作用命令参数、超时处理与 FSEvents 事件分类 |
| `Layout/ConsoleLayoutTests.swift` | 终端标签顺序、重复选择与失效标签的过滤、工具栏状态复用、关闭后焦点选择、最大化和还原时的标签选择、单屏与多分屏的放大目标和图标状态 |
| `Layout/GutterMetricsTests.swift` | 行号位数统计、行号槽随行数变宽且不小于最小宽度、行号右对齐 |
| `Layout/PanelLayoutTests.swift` | 侧边栏收起与宽度恢复、欢迎页与终端左侧的拖动范围、终端分屏拖动最大化与隐藏恢复 |
| `Layout/ResizeThrottleTests.swift` | 拖动调整尺寸时间隔内的调用延后、重置后立即生效 |
| `Layout/WorkspaceGeometryTests.swift` | 顶栏居中文件夹按钮限宽、终端最大化后标签与操作按钮同排及避让窗口控件、底栏状态/微指标/详情在不同窗口宽度下的几何分配 |
| `Project/ProjectFilesTests.swift` | 项目文件目标路径校验、复制重名递增后缀与单文件导入自动预览状态机 |
| `Search/ProjectSearchTests.swift` | 大小写敏感与行号摘要匹配、遍历顺序与脏缓冲优先扫描、指纹核对倒序替换 |
| `Terminal/ProgramRefreshScheduleTests.swift` | 前台进程刷新：首次请求等待延迟、连续请求合并为一次检查、两次检查保持最小间隔、取消后可重新请求 |
| `Terminal/TerminalNameTests.swift` | 终端标签名默认跟随前台程序加序号，自定义名称去除首尾空白后保持不变，清空后恢复自动名称 |

### RainTests

| 文件 | 覆盖内容 |
|---|---|
| `Editor/EditorDropTests.swift` | 编辑器保留文本拖拽并将单文件拖放转交工作区打开 |
| `Preview/HTMLStreamTests.swift` | HTML 静态与交互模式脚本策略、256 KiB 分块流式读取跨边界 UTF-8 完整性 |
| `Terminal/ShellDropTests.swift` | 终端接收桌面文件 URL 与目录树路径拖放 |
| `UI/TabStripScrollTests.swift` | 标签栏滚动：滚轮按行换算为点数、触控板增量原样使用、偏移限制在可滚动范围内 |
| `UI/TabStateTests.swift` | 标签按钮复用条件、当前标签与未保存标记、Git 状态标题配色 |

### LineTests

| 文件 | 覆盖内容 |
|---|---|
| `Terminal/ShellConfigurationTests.swift` | 登录环境白名单、默认语言和 Homebrew 搜索路径 |
| `Preview/PreviewFileTests.swift` | 本地 Markdown 和图片格式、目录与远程地址排除 |
| `Preview/TerminalPreviewLayoutTests.swift` | 侧栏宽度与分屏最小宽度 |
| `Preview/MarkdownRendererTests.swift` | 内存字符串的 HTML 转义、本地图片协议与远程图片链接 |
| `Settings/TextStyleTests.swift` | 默认字号、边界和颜色换算 |

### Rio（`windows/src`）

| 模块 | 覆盖内容 |
|---|---|
| `core` | 终端标签隔离、嵌套分屏与方向聚焦、缩放与关闭后的布局恢复、文件操作命名、未变重命名短路与拖出时的盘符和 UNC 路径转换、SHA-256 指纹、格式识别、Git 状态解析、快捷键路由表（`keymap`，保护终端控制键）、窗口布局约束、路径处理与 Shell 转义、持久化冲突检查、跨平台滚轮增量换算与触控板累积（`scroll`）、编辑器/终端/窗口几何的统一公式与命中测试（`editor_geometry`）、编辑增量下的区间重映射（`edits`）、跨线程唤醒合并（`wake`）、光标闪烁节拍与圆角间距档位（`theme`）、项目搜索与模糊匹配、微指标解析、标签状态、文本解码、目录树 |
| `editor` | 文本缓冲编辑与撤销、空缓冲与越界编辑保护、编辑日志与增量重新查找、文档存储与路径重定位（预览类型变化时更新或关闭）、大文件后台载入 |
| `preview` | 预览脚本桥接消息、Office 备份会话、预览策略 |
| `services` | 文件监听去噪、Git 请求合并、搜索取消与去重、终端侧边预览的后台载入与图片格式识别（`side_preview_loader`） |
| `syntax` | 11 种语法的 `Rope` 分块解析、高亮与区间规范化 |
| `terminal` | 内置混合 Shell 的环境构造、工作目录上报、可预览路径识别和侧边预览宽度、VT 同步更新超时保护、终端网格渲染快照提取与配色、xterm 鼠标上报（`mouse`）、按网格列切分的行渲染段（`row_runs`）、选区与复制文本（`selection`） |

## 发布前人工验收清单

以下场景无法可靠地自动化。维护者在发布前必须在真实设备上逐项检查，并在发布记录中注明测试设备与系统版本。代理只有在用户明确要求时才执行这些步骤。

### Rain

- [ ] 首次启动显示欢迎页；⌘O 打开项目后，目录树、编辑区、终端正常显示；重启后恢复上次项目
- [ ] 打开 Git 仓库，修改、新增、删除文件后，目录树与标签的 Git 标记和底栏变更数正确刷新
- [ ] 编辑源码，停止输入约 1 秒后自动保存；外部程序修改同一文件时提示冲突且不覆盖
- [ ] 11 种语言的语法高亮正常；超大文件以纯文本打开且界面可操作
- [ ] ⌘F / ⌘R 当前文件查找替换；⌥F / ⌥R 项目查找替换，替换结果写入磁盘
- [ ] 预览 Markdown（可编辑）、HTML（静态与交互）、PDF、图片、视频、DOCX、PPTX；编辑 DOCX 后备份文件生成
- [ ] 从程序坞和「终端」菜单新建终端窗口，确认只有一个会话、工作目录为个人主目录。按 ⇧⌘J 可还原编辑区，既有项目与会话不受影响
- [ ] ⌘T 新建终端，⌘D 左右分屏，拖入文件插入转义后的路径；关闭窗口后子进程结束
- [ ] 在底部终端用 ⌘D / ⇧⌘D 嵌套分屏，⌥⌘方向键切换，⇧⌘Return 放大与还原。按 ⇧⌘J 最大化再还原，确认分屏和进程都保留
- [ ] 在多个终端标签中分别运行命令、保留较长输出并拆分不同数量的窗格。最大化后快速来回切换，检查首次显示的尺寸、输入焦点、标题和分屏比例。切换到另一个窗口再返回，检查编辑中的文档仍正常自动保存
- [ ] 最大化终端后，标签和操作按钮与窗口控件同排，终端内容紧贴顶栏。进入全屏，确认首个标签贴左边缘。退出全屏，确认标签避开窗口控件。缩窄窗口并添加多个标签，检查标签滚动、重命名、窗口拖动和按钮点击。还原后，标签和按钮回到底部终端，顶栏恢复项目控件
- [ ] 从终端点击 Markdown、图片、源文件和已有改动的文件，确认复用 Rain 的文档标签。最大化时打开文件应还原编辑区，进程与分屏保持不变。点击目录应复用或新建 Rain 项目窗口
- [ ] ⌘W 根据焦点关闭文档标签或终端分屏，关闭有任务的终端标签时收到提示
- [ ] 单屏时点击斜箭头最大化并还原整个终端，多分屏时只放大和还原当前分屏。切换标签后图标和提示跟随当前布局。终端使用默认的 15 点字号和配色，无字体设置入口
- [ ] 在欢迎页与底部终端同时可见时收起目录树，从左侧短竖线向右拖动展开并继续调整宽度。确认可选中终端首列文字，最大化终端时短竖线隐藏，还原后可再次展开目录树
- [ ] 目录树新建、重命名、移到废纸篓、拖入复制、拖出复制均正常
- [ ] 「关于」窗口显示正确的版本号

### Line

- [ ] 启动后直接进入登录 Shell，⌘N 打开独立窗口。分屏、切换、放大、还原和关闭时检查工作目录、焦点与前台任务确认
- [ ] 拖入含空格的文件路径，确认只插入路径。点击本地 Markdown 或图片打开只读侧栏，测试源码切换、返回、重载和关闭后的焦点
- [ ] 通过 ⌘, 修改字号与颜色，检查所有窗口和新分屏。确认右下角微指标不拦截选字和滚动
- [ ] 对照 [Line 快捷键](Line.md#快捷键)检查菜单与标题栏按钮，确认偏好设置与 Rain 分开保存

### Rio

- [ ] 解压发布包后双击 `Rio.exe` 正常启动，无缺失运行库提示
- [ ] 打开项目，目录树、Git 状态、`Ctrl+P` 快速打开、`Ctrl+G` 跳转正常
- [ ] 从目录树缓慢拖出文件到桌面，再快速跨过窗口边缘拖出带空格或中文名的文件夹。核对原件与副本内容。拖出后按 `Esc` 或拖回原树松手，确认没有额外副本
- [ ] 鼠标停在桌面，先在 Rio 用方向键移动光标，再直接从桌面拖入目录树。分别放到文件夹行、文件行和空白处，按[目录树拖放规则](Rain-Windows.md#设计特点)核对位置、同名副本和原件
- [ ] 编辑并自动保存；外部修改时提示冲突
- [ ] 内置 Linux Shell 可运行 `ls`、`grep`，也可运行 `git`、`powershell` 等 Windows 程序；切换到 PowerShell、CMD、Git Bash、WSL
- [ ] 在内置 sh 中切换目录，用 `Ctrl+Shift+D` 和 `Ctrl+Shift+E` 嵌套分屏，检查新分屏的目录。切换标签后，焦点与分隔线位置各自保留
- [ ] 用 `Ctrl+Alt+方向键` 切换分屏，`Ctrl+Shift+Enter` 放大与还原。拖动和双击分隔线，缩小再放大窗口，确认会话继续运行
- [ ] `Ctrl+Shift+J` 最大化后只保留一行顶栏和底栏，恢复后侧栏宽度不变。收起侧栏后能从欢迎页左侧拖出
- [ ] 从目录树或资源管理器拖入带空格路径到指定分屏。点击输出路径预览 Markdown 和图片，切换源码、刷新、关闭预览，确认编辑器文档未切换
- [ ] 关闭当前分屏后焦点转到相邻分屏。关闭含运行中任务的整个标签时先确认，取消后所有会话继续运行
- [ ] 预览 Markdown、HTML、PDF、DOCX、PPTX、XLSX、图片、视频；关闭预览后 WebView2 进程释放
- [ ] 中文输入法候选框跟随光标
- [ ] 带多个活动终端关闭窗口后，任务管理器中无残留 `Rio.exe` 或 `busybox.exe`
- [ ] 崩溃日志 `%LOCALAPPDATA%\Rio\logs\crash.log` 中没有新的条目

## Windows 11 虚拟机验证

在 macOS 上开发 Rio 时，可以通过 SSH 在 Windows 11 虚拟机或实体机上运行单元测试、原生构建和界面冒烟。**这属于实机检查**：只有用户明确要求或发布前验收时才运行，不属于日常 `./test.sh` 检查。

### 准备

1. 在 Windows 上以管理员身份运行 [windows/scripts/win11-setup.ps1](../windows/scripts/win11-setup.ps1)：启用 OpenSSH Server、可选安装 SSH 公钥，并检查 Rust、Git、MSVC 是否就绪。
2. 在 macOS 的 `~/.ssh/config` 中为该机器配置一个主机别名。脚本默认使用别名 `win11`，可用环境变量 `RIO_WIN_HOST` 覆盖；远程工作目录默认 `C:/dev/RainIDE`，可用 `RIO_WIN_DIR` 覆盖。不要把主机地址、用户名或私钥路径写进仓库。

### 远程命令

[windows/scripts/win11-remote.sh](../windows/scripts/win11-remote.sh) 封装了同步、远程单测与桌面会话冒烟验证：

- `zsh windows/scripts/win11-remote.sh remote-test [target]`：无需在虚拟机内安装 Rust 工具链，先在 macOS 上交叉编译 `--no-default-features --lib` 测试二进制，上传到远程临时目录执行并自动清理。
- `zsh windows/scripts/win11-remote.sh smoke [arm64|x64]`：将 `dist/Windows/Rio-Windows-<arch>.zip` 上传到远程临时目录解压，通过带 `/IT` 的一次性计划任务在用户桌面会话（Session 1）启动 `Rio.exe`，校验存活状态、内存工作集、发送 `WM_CLOSE` 后的退出耗时、无残留进程以及 `crash.log` 无新增条目。
- `sync`、`test`、`build [target]`、`package [arm64|x64]`、`fetch-shaders`：适用于已安装原生 Rust + MSVC 工具链的 Windows 主机，详见脚本帮助输出。

编写远程命令时注意：

- **默认远程 Shell 是 PowerShell**。命令按 PowerShell 语法编写；在 zsh 中用单引号包住整条命令，避免 `$env:...` 被本地展开。
- **`; exit 0` 的用途**：PowerShell 把最后一条命令的状态作为 SSH 的退出码。`schtasks`、`taskkill` 等命令在目标已存在或不存在时会返回非零，即使操作已达到目的，也会让 macOS 端 `set -e` 的脚本中断。只在这类结果可以忽略的启动或清理命令末尾加 `; exit 0`，**禁止**加在需要判断成败的编译或测试命令后面。
- **SSH 会话没有桌面**。OpenSSH 服务运行在无桌面的 Session 0，直接启动 `Rio.exe` 看不到窗口，也无法测试界面。需要启动界面时，创建一个带 `/IT`（仅在用户已登录的交互会话中运行）的一次性计划任务，让程序运行在已登录用户的桌面会话中，然后删除该任务（删除任务不会结束已启动的进程）：

```sh
ssh "${RIO_WIN_HOST:-win11}" 'schtasks /Create /TN RioSmoke /TR "C:\dev\RainIDE\dist\Rio-arm64\Rio.exe" /SC ONCE /ST 00:00 /IT /F; schtasks /Run /TN RioSmoke; schtasks /Delete /TN RioSmoke /F; exit 0'
```

  其中 `/TR` 的路径请替换为实际解压位置。该方式要求虚拟机中已有用户登录到桌面。

- **崩溃日志**：Rio 崩溃时写入 `%LOCALAPPDATA%\Rio\logs\crash.log`，可远程查看：

```sh
ssh "${RIO_WIN_HOST:-win11}" 'Get-Content "$env:LOCALAPPDATA\Rio\logs\crash.log" -Tail 50 -ErrorAction SilentlyContinue; exit 0'
```
