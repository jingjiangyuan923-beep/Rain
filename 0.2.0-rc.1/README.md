# Rio 0.2.0-rc.1 · Windows 11 预发布版

这版把 Rain 的分屏和侧边预览带到了 Rio。安装时，Intel 或 AMD 电脑选 `Rio-Windows-x64.zip`，Windows on Arm 电脑选 `Rio-Windows-arm64.zip`。将压缩包完整解压到新目录，保留 `assets` 和 `tools`，再运行 `Rio.exe`。

## 终端新功能

- 按 `Ctrl+T` 新建终端，按 `Ctrl+Shift+D` 向右分屏，按 `Ctrl+Shift+E` 向下分屏。每个分屏都可以继续拆分。
- 用 `Ctrl+Alt+方向键` 切换焦点，按 `Ctrl+Shift+Enter` 放大当前分屏。按 `Ctrl+Shift+J` 最大化整个终端，标签和工具按钮会并入顶栏，底部状态栏保持可见。
- 点击终端输出中的本地 Markdown 或图片路径，在右侧只读预览。也可以按 `Ctrl+Alt+O` 选择文件。
- 将文件拖到指定分屏即可插入路径。Rio 按当前 Shell 转义路径，松开鼠标不会执行命令。

## 验证与回退

两个安装包都在 macOS 上交叉构建。`./test.sh all` 已通过，并已核对可执行文件架构、资源和压缩包内容。尚未在 Windows 实机验证。需要回退时，可下载 [Rio 0.1.0](https://github.com/jingjiangyuan923/Rain/releases/tag/v1.3.1)。

[对应源码](https://github.com/jingjiangyuan923/Rain/tree/48686c02f725744f14e1ac43ae61311d339e75a6) · [使用与构建指南](https://github.com/jingjiangyuan923/Rain/blob/main/docs/Rain-Windows.md)

## SHA-256

在下载目录运行 `Get-FileHash .\Rio-Windows-*.zip -Algorithm SHA256`，核对同名文件的值。附带的 `busybox-w32-FRP-6354-g5f09fb446.tar.gz` 是内置 BusyBox 的对应源码，运行 Rio 只需下载适合电脑架构的 ZIP。

```text
22f056874ff6876808361736fdaff4249eff4fc06d1cbbd0e1bc9aa2994cdea8  Rio-Windows-x64.zip
6bc335b6da92bc348ff62bb77994375bea60ebe4e79a7cd237323a477bf80c40  Rio-Windows-arm64.zip
1e8060248bd5d05d402e93e86effa6f3ddca34b9254945bbf53e55772968a2c4  busybox-w32-FRP-6354-g5f09fb446.tar.gz
```
