import AppKit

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
