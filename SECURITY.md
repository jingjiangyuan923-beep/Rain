# 安全策略

## 支持的版本

只有最新发布版本会获得安全修复。请先确认问题能在 [最新版本](https://github.com/jingjiangyuan923/Rain/releases/latest) 或 `main` 分支上复现。

| 应用 | 平台 | 接收安全修复 |
|---|---|---|
| Rain、Line | macOS 14+（Apple 芯片） | 最新发布版本 |
| Rio | Windows 11（ARM64 / x64） | `main` 分支 |

## 报告漏洞

**请不要在公开 Issue、讨论区或 Pull Request 中披露漏洞。**

请通过 GitHub 的私密漏洞报告提交：打开仓库的 [Security → Report a vulnerability](https://github.com/jingjiangyuan923/Rain/security/advisories/new)，填写以下信息：

- 受影响的应用（Rain / Line / Rio）、版本号与操作系统版本
- 问题类型与影响范围，例如本地文件越权读取、预览中执行脚本、终端转义序列注入、路径转义错误
- 最小复现步骤或样例文件（请移除个人数据）
- 已知的缓解方法（如有）

## 处理流程

维护者会在 7 天内确认收到报告，评估后与你沟通修复计划。修复发布后会在 GitHub Security Advisory 中公开说明，并在你同意的情况下致谢。本项目由个人维护，以上时间为尽力而为的目标，不构成服务承诺。

## 范围说明

以下情况通常不视为本项目的漏洞：

- 用户在终端中主动执行的命令及其后果
- 用户选择「交互预览」后，可信 HTML 文件中脚本的正常行为
- 发布包未经 Apple 公证或 Windows 代码签名导致的系统提示（详见[安装说明](docs/Architecture.md#安装说明)）
- 第三方组件的已知问题。请同时向上游报告，组件清单见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
