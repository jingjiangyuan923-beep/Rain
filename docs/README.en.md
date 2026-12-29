<h1 align="center">RainIDE</h1>

<p align="center">
  <a href="../README.md">中文</a> · <strong>English</strong>
</p>

<p align="center">
  <strong>Write code, run commands, and read docs in one window on your Mac.</strong><br>
  Rain is a project editor with a built-in terminal. Line is a split-pane terminal with a document preview. Use either native macOS app on its own.
</p>

![Interface illustration. Rain shows a Swift project, code, and output on the left. Line shows two shells beside a Markdown weather report on the right.](assets/rain-line.svg)

<p align="center"><sub>Interface illustration · Write a weather script in Rain (left) and read the report in Line (right).</sub></p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="Rain.md">Rain guide (中文)</a> ·
  <a href="Line.md">Line guide (中文)</a> ·
  <a href="Architecture.md">Developer guide (中文)</a>
</p>

## Where do you start?

### Start with a project folder in Rain

Browse files on the left, edit on the right, and run commands below. The terminal starts in your project root. If you’re writing a script to generate a weather report, run it, open `Today.md`, and edit headings and tables directly in the preview.

- **Track changes as you work.** See Git status in the file tree and tabs. Highlight syntax offline, find and replace across files, and let Rain save as you type. Autosave pauses if an external edit conflicts with yours.
- **Pass paths to command-line tools.** Drag files into a shell prompt or a terminal-based AI chat. Rain escapes the paths and lets you review the input before you press Return.
- **Check the output.** Preview HTML, PDFs, images, and video. View Word and PowerPoint files and edit body text in DOCX and PPTX files. [Supported formats and limits (中文)](Rain.md#文档预览)

### Start with a shell in Line

Line opens your local login shell. Run a script in the top pane, check Git changes below, then click `Today.md` in the output. The report opens on the right while both shells stay in view.

- **Run tasks side by side.** Split horizontally or vertically. Each new pane starts an independent shell in the same local directory. Zoom in on one pane to read a long log, then restore the layout.
- **Follow paths in terminal output.** Click a local Markdown or image path to preview it in the sidebar. Directories open in Finder and other files open in their default apps.

## Quick start

The packaging script targets **Apple silicon Macs running macOS 14 or later**. Building from source requires Swift 6.2 or later and an internet connection to fetch dependencies on the first build.

```sh
git clone https://github.com/jingjiangyuan923-beep/Rain.git
cd Rain
./build.sh all
```

Open `Rain.app` or `Line.app` in `dist/Release/`. To build just one app, replace `all` with `rain` or `line`. The standard build requires no Node.js installation. Office previews work without Microsoft Office installed.

The script increments the version of each selected app. The resulting apps are ad hoc signed and haven’t been notarized by Apple. See the [installation notes (中文)](Architecture.md#安装说明) and [build and test instructions (中文)](Architecture.md#构建与测试).

## Contributing

Both apps use Swift and AppKit and share [AppCore](../Sources/AppCore) and [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm). Rain uses [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) for syntax highlighting. The [module map (中文)](Architecture.md#模块依赖) links each feature to its source files.

Share a use case or report a bug in [Issues](https://github.com/jingjiangyuan923-beep/Rain/issues). For bugs, please include the app name and version, your macOS version, steps to reproduce, and what you expected and observed.
