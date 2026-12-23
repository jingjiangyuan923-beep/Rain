@testable import Rain
import AppKit

func terminalSplitTests(in window: RainWindow) throws {
    let console = window.space.console
    let left = console.current!
    let process = Child(left.process.shellPid)!
    let width = left.frame.width
    precondition(console.shells.count == 1 && console.split.image != nil)
    console.split.performClick(nil)
    pump(0.8)
    let right = console.shells[1]
    precondition(console.shells.count == 2 && window.firstResponder === right)
    precondition(!left.isHidden && !right.isHidden && !console.divider.isHidden && !console.rightStrip.isHidden)
    precondition(left.frame.maxX < right.frame.minX && abs(left.frame.width - right.frame.width) <= 1)
    let leftTab = console.strip.tab(at: 0)!
    let rightTab = console.rightStrip.tab(at: 0)!
    precondition(console.strip.tab(at: 1) == nil && console.rightStrip.tab(at: 1) == nil)
    precondition(leftTab.choose.image != nil && rightTab.choose.image != nil)
    precondition(console.strip.frame.maxX < console.rightStrip.frame.minX)
    precondition(console.rightStrip.frame.minX <= right.frame.minX && console.rightStrip.frame.maxX < console.create.frame.minX)

    console.divider.drag(console.bounds.width * 0.35)
    pump(0.2)
    precondition(left.frame.width < right.frame.width)
    precondition(console.strip.frame.maxX < console.rightStrip.frame.minX)
    precondition(abs(console.rightStrip.frame.minX - (console.divider.frame.midX + 1)) <= 1)
    let leftFrame = left.frame
    precondition(window.makeFirstResponder(left) && console.current === left)
    left.send(txt: "echo LEFT $(stty size)\r")
    right.send(txt: "echo RIGHT $(stty size)\r")
    func columns(_ shell: Shell, _ prefix: String) -> Int? {
        let rows = shell.terminalStateSnapshot().visibleRows
        guard let row = rows.first(where: { $0.text.hasPrefix(prefix + " ") }),
              let value = row.text.split(whereSeparator: { $0.isWhitespace }).last else { return nil }
        return Int(value)
    }
    for _ in 0..<50 {
        if columns(left, "LEFT") != nil && columns(right, "RIGHT") != nil { break }
        pump(0.1)
    }
    guard let a = columns(left, "LEFT"), let b = columns(right, "RIGHT") else {
        preconditionFailure("Both terminals should display their own PTY dimensions")
    }
    precondition(a > 0 && a < b && columns(left, "RIGHT") == nil && columns(right, "LEFT") == nil)
    if ProcessInfo.processInfo.environment["RAIN_TEST_RENDER"] != nil {
        let rep = console.bitmapImageRepForCachingDisplay(in: console.bounds)!
        console.cacheDisplay(in: console.bounds, to: rep)
        try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: ".build/split.png"))
    }
    // Verify inline rename works on the right-side tab strip too.
    console.beginRename(right)
    let rightEditor = console.tab(for: right)!.terminalName!.currentEditor() as! NSTextView
    rightEditor.insertText("右侧终端", replacementRange: rightEditor.selectedRange())
    rightEditor.doCommand(by: #selector(NSResponder.insertNewline(_:)))
    precondition(right.name == "右侧终端" && console.rightStrip.tab(at: 0)?.terminalName?.stringValue == "右侧终端")

    window.newShell()
    let third = console.current!
    precondition(third.frame == leftFrame && left.isHidden && !right.isHidden)
    precondition(console.strip.tab(at: 0) != nil && console.strip.tab(at: 1) != nil && console.rightStrip.tab(at: 1) == nil)
    console.strip.tab(at: 0)!.choose.performClick(nil)
    precondition(console.current === left && !left.isHidden && third.isHidden && !right.isHidden)
    console.rightStrip.tab(at: 0)!.choose.performClick(nil)
    precondition(console.current === right && window.firstResponder === right)
    console.strip.tab(at: 0)!.choose.performClick(nil)
    window.toggleSplit()
    precondition(left.frame.width == width && right.isHidden && console.divider.isHidden && console.rightStrip.isHidden)
    window.toggle()
    window.closeTab()
    precondition(console.shells.count == 3 && console.isHidden)
    window.toggleSplit()
    pump(0.3)
    precondition(!console.isHidden && left.frame == leftFrame && !third.isHidden && right.isHidden)
    precondition(console.rightStrip.tab(at: 0) != nil && console.rightStrip.tab(at: 1) != nil)
    precondition(window.makeFirstResponder(third) && console.current === third)
    for _ in 0..<50 where Child(third.process.shellPid)?.descendants.isEmpty == false { pump(0.1) }
    // Closing one tab on the right side switches to the remaining right-side tab while staying split.
    window.closeTab()
    pump(0.3)
    precondition(console.shells == [left, right] && console.current === right && process.alive)
    precondition(!left.isHidden && !right.isHidden && !console.divider.isHidden && !console.rightStrip.isHidden)
    // Closing the last tab on the right side exits split mode.
    right.send(txt: "exit\r")
    for _ in 0..<30 where console.shells.count > 1 { pump(0.1) }
    precondition(console.shells == [left] && console.divider.isHidden && console.rightStrip.isHidden && left.frame.width == width)
    precondition(console.current === left && process.alive)
    print("Side-by-side terminals, split tab strips, focus, PTY sizes, tab switching, close and exit OK")
}

func terminalRenameTests(in console: Console) {
    let window = console.window!
    let original = console.current!
    let target = console.shells[1]
    let tab = console.strip.tab(at: 1)!
    let name = tab.terminalName!
    let point = NSPoint(x: name.frame.midX, y: name.frame.midY)
    precondition(!name.isEditable && tab.hitTest(tab.convert(point, to: tab.superview)) === tab.choose)
    let event = NSEvent.mouseEvent(with: .leftMouseDown, location: tab.convert(point, to: nil),
                                   modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber,
                                   context: nil, eventNumber: 1, clickCount: 2, pressure: 1)!
    tab.choose.mouseDown(with: event)
    let editor = name.currentEditor() as! NSTextView
    precondition(editor === window.firstResponder && editor.string == target.name)
    precondition(editor.selectedRange() == NSRange(location: 0, length: target.name.utf16.count))
    editor.insertText("临时名称", replacementRange: editor.selectedRange())
    editor.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
    precondition(target.name == "zsh 2" && name.stringValue == target.name && !name.isEditable)
    precondition(window.firstResponder === original)

    let menu = tab.choose.menu!
    precondition(menu.items.first?.representedObject as? Shell === target)
    menu.performActionForItem(at: 0)
    let rename = name.currentEditor() as! NSTextView
    rename.insertText("  前端服务  ", replacementRange: rename.selectedRange())
    rename.doCommand(by: #selector(NSResponder.insertNewline(_:)))
    precondition(target.name == "前端服务" && console.current === original && window.firstResponder === original)
    precondition(console.strip.tab(at: 1)?.terminalName?.stringValue == target.name)

    func edit(_ value: String) -> NSTextView {
        console.beginRename(target)
        let editor = console.strip.tab(at: 1)!.terminalName!.currentEditor() as! NSTextView
        editor.insertText(value, replacementRange: editor.selectedRange())
        return editor
    }
    _ = edit("服务端")
    window.makeFirstResponder(original)
    precondition(target.name == "服务端" && !console.strip.tab(at: 1)!.terminalName!.isEditable)
    target.send(txt: "sleep 3\r")
    pump(1.5)
    precondition(target.program == "sleep" && target.name == "服务端")
    edit(" ").doCommand(by: #selector(NSResponder.insertNewline(_:)))
    precondition(target.name == "sleep 2")

    // The foreground process exits while its automatic name is being edited.
    let draft = edit("编辑中")
    pump(2.8)
    precondition(target.program == "zsh" && window.firstResponder === draft && draft.string == "编辑中")
    draft.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
    precondition(target.name == "zsh 2" && console.strip.tab(at: 1)?.terminalName?.stringValue == target.name)
    print("Inline terminal rename, selection, cancel, return, focus change and auto naming OK")
}
