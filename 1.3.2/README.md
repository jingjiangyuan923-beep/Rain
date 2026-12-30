# Rain 1.3.2 · macOS

构建号 34，适用于搭载 Apple 芯片、运行 macOS 14 或更高版本的 Mac。

## 终端与编辑器

- 从程序坞右键菜单或「终端」菜单选择「新建终端窗口」，直接进入最大化终端。按 ⇧⌘J 可还原编辑区，上下状态栏保持可见。
- 按 ⌘D 向右分屏，按 ⇧⌘D 向下分屏。用 ⌥⌘方向键切换焦点，按 ⇧⌘Return 放大当前分屏，再按一次还原。
- 点击本地文件路径时，Rain 打开或切回对应的文档标签。点击目录会复用或新建项目窗口，当前终端的任务继续运行。

## 切换体验

最大化后切回后台标签时，先调整终端尺寸再显示。切换标签时只更新前后两个标签的选中状态，进程名称查询移到后台。窗口失去焦点时使用后台自动保存，关闭窗口或退出时仍等待保存完成。

## 安装与校验

下载 `Rain.zip` 后，在下载目录执行 `shasum -a 256 Rain.zip`。校验一致后解压，将 `Rain.app` 拖到「应用程序」。此构建使用本机临时签名，未经 Apple 公证。

```text
c57a4ca076e0c814f60f38bb1332ccfe8c7324ba70600c4227e32ec047f903ae  Rain.zip
```

已检查压缩包完整性、应用签名、处理器架构和内置资源。未做交互验收或切换耗时测量。

[使用指南](https://github.com/jingjiangyuan923/Rain/blob/v1.3.2/docs/Rain.md) · [安装说明](https://github.com/jingjiangyuan923/Rain/blob/v1.3.2/docs/Architecture.md#安装说明) · [回退到 Rain 1.3.1](https://github.com/jingjiangyuan923/Rain/releases/download/v1.3.1/Rain.zip)

[源代码](https://github.com/jingjiangyuan923/Rain/tree/v1.3.2) · 80 项 Swift 测试和 71 项 Rust 测试通过。
