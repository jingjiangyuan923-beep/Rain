import AppCore
import AppKit

extension App {
    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let menu = NSMenu.toolContext()
        menu.bind("新建终端窗口", #selector(newTerminalWindow), "", target: self)
        return menu
    }

    func installMenus() -> MenuBar {
        let bar = MenuBar(accent: .accent)
        bar.application("Rain")

        let file = bar.menu("文件")
        file.bind("打开新项目…", #selector(RainWindow.chooseProject), "n")
        file.bind("打开文件夹…", #selector(RainWindow.chooseFolder), "o")
        file.bind("打开文件…", #selector(RainWindow.chooseFile), "o", [.shift, .command])
        file.bind("保存", #selector(RainWindow.save), "s")
        file.bind("关闭当前标签或分屏", #selector(RainWindow.closeTab), "w")
        file.bind("关闭窗口", #selector(NSWindow.performClose(_:)), "w", [.command, .shift])

        let edit = bar.menu("编辑")
        edit.bind("撤销", Selector(("undo:")), "z")
        edit.bind("重做", Selector(("redo:")), "z", [.command, .shift])
        edit.addItem(.separator())
        edit.addClipboardCommands(includeCut: true)
        edit.addItem(.separator())
        let local = #selector(RainWindow.fileSearch(_:))
        let project = #selector(RainWindow.projectSearch(_:))
        edit.bind("查找…", local, "f").tag = NSTextFinder.Action.showFindInterface.rawValue
        edit.bind("替换…", local, "r").tag = NSTextFinder.Action.showReplaceInterface.rawValue
        let f3 = "\u{F706}"
        edit.bind("查找下一个", local, f3, []).tag = NSTextFinder.Action.nextMatch.rawValue
        edit.bind("查找上一个", local, f3, .shift).tag = NSTextFinder.Action.previousMatch.rawValue
        edit.addItem(.separator())
        edit.bind("在项目中查找…", project, "f", .option).tag = NSTextFinder.Action.showFindInterface.rawValue
        edit.bind("在项目中替换…", project, "r", .option).tag = NSTextFinder.Action.showReplaceInterface.rawValue

        let view = bar.menu("显示")
        view.bind("切换编辑与预览", #selector(RainWindow.preview), "v", [.shift, .command])
        view.bind("切换侧边栏", #selector(RainWindow.sidebar), "b")
        view.bind("切换终端", #selector(RainWindow.toggle), "j")
        view.bind("最大化 / 还原终端", #selector(RainWindow.maximize), "j", [.command, .shift])
        bar.addStockSettings(to: view)
        view.bind("切换全屏", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control])

        let terminal = bar.menu("终端")
        terminal.bind("新建终端", #selector(RainWindow.newShell), "t")
        terminal.bind("新建终端窗口", #selector(newTerminalWindow), "", target: self)
        terminal.bind("重命名终端…", #selector(RainWindow.renameShell), "")
        terminal.bind("聚焦终端", #selector(RainWindow.focus), String(UnicodeScalar(96)), .control)
        terminal.addItem(.separator())
        terminal.bind("左右分屏", #selector(RainWindow.splitRight), "d")
        terminal.bind("上下分屏", #selector(RainWindow.splitBelow), "d", [.command, .shift])
        terminal.bind("放大或还原终端或当前分屏", #selector(RainWindow.zoomPane), "\r", [.command, .shift])
        let move: NSEvent.ModifierFlags = [.command, .option]
        terminal.bind("切换到左侧", #selector(RainWindow.focusLeft), "\u{F702}", move)
        terminal.bind("切换到右侧", #selector(RainWindow.focusRight), "\u{F703}", move)
        terminal.bind("切换到上方", #selector(RainWindow.focusUp), "\u{F700}", move)
        terminal.bind("切换到下方", #selector(RainWindow.focusDown), "\u{F701}", move)

        let windows = bar.menu("窗口")
        windows.bind("最小化", #selector(NSWindow.performMiniaturize(_:)), "m")
        bar.install(windows: windows) { $0 is RainWindow }
        return bar
    }
}
