import AppKit

/// Modal alert helpers for confirmation and single-line text prompts.
@MainActor
package enum Alerts {
    @discardableResult
    package static func choose(_ message: String, detail: String, choices: [String]) -> Int {
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        for choice in choices { alert.addButton(withTitle: choice) }
        return alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    }

    package static func confirm(_ message: String, detail: String, action: String, cancel: String = "取消") -> Bool {
        choose(message, detail: detail, choices: [cancel, action]) == 1
    }

    package static func askText(
        _ message: String,
        detail: String,
        initial: String,
        confirm: String,
        placeholder: String? = nil
    ) -> String? {
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        let field = EditingField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        field.usesSingleLineMode = true
        field.placeholderString = placeholder
        field.stringValue = initial
        alert.accessoryView = field
        alert.addButton(withTitle: confirm)
        alert.addButton(withTitle: "取消")
        alert.window.initialFirstResponder = field
        field.selectText(nil)
        (field.currentEditor() as? NSTextView)?.useEditingMenu()
        guard alert.runModal() == .alertFirstButtonReturn else { return nil }
        return field.stringValue
    }
}
