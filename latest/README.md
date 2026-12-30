# Rio · Windows 11 最新开发包

[下载 x64 版（Intel 或 AMD）](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/latest/Rio-Windows-x64.zip) · [下载 ARM64 版（Windows on Arm）](https://raw.githubusercontent.com/jingjiangyuan923/Rain/rio-downloads/latest/Rio-Windows-arm64.zip) · [SHA-256](SHA256SUMS.txt)

包内版本沿用 0.2.0-rc.1。本次开发构建修复了目录树与桌面之间的双向拖放，包括快速跨过窗口边缘，以及键盘操作后从桌面拖入的情况。两个方向都保留原件。

在下载目录运行 `Get-FileHash .\Rio-Windows-*.zip -Algorithm SHA256`，与下方校验值比对。完整解压到新目录，保留 `tools` 和 `assets`，再运行 `Rio.exe`。

两个架构的程序均已在 Windows 11 ARM64 虚拟机中通过双向拖放和启动退出检查，x64 程序使用兼容模式。附带 [BusyBox 对应源码](busybox-w32-FRP-6354-g5f09fb446.tar.gz)。

[使用指南](https://github.com/jingjiangyuan923/Rain/blob/227decb0283d399850cd207af2c5f5e77b3136c2/docs/Rain-Windows.md) · [原预发布包](../0.2.0-rc.1/)

[对应源码 `227decb`](https://github.com/jingjiangyuan923/Rain/tree/227decb0283d399850cd207af2c5f5e77b3136c2)

```text
2a8121665df4505759c5c08d410888145b27fda61958bb5e99cc74fb6b7fd7f0  Rio-Windows-arm64.zip
9ef120ca1f50aae17ae65bbca2c7efdb947dd54d96ea6175c2000bf26eb37e59  Rio-Windows-x64.zip
1e8060248bd5d05d402e93e86effa6f3ddca34b9254945bbf53e55772968a2c4  busybox-w32-FRP-6354-g5f09fb446.tar.gz
```
