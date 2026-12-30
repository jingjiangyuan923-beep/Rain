import AppKit

/// Asks the user to choose or type something. Injected through `Alerts.prompter` so code that
/// prompts can be exercised in tests without a modal run loop.
@MainActor
package protocol UserPrompting {
    /// Returns the zero-based index of the chosen button.
    func choose(_ message: String, detail: String, choices: [String]) -> Int
    /// Returns the entered text, or `nil` when cancelled.
    func askText(_ message: String, detail: String, initial: String, confirm: String, placeholder: String?) -> String?
}

/// Modal `NSAlert` prompts.
@MainActor
package struct AlertPrompter: UserPrompting {
    package init() {}

    package func choose(_ message: String, detail: String, choices: [String]) -> Int {
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        for choice in choices { alert.addButton(withTitle: choice) }
        return alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    }

    package func askText(
        _ message: String,
        detail: String,
        initial: String,
        confirm: String,
        placeholder: String?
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

/// Confirmation and single-line text prompts, routed through the injected `prompter`.
@MainActor
package enum Alerts {
    /// Replace in tests; production uses modal alerts.
    package static var prompter: any UserPrompting = AlertPrompter()

    @discardableResult
    package static func choose(_ message: String, detail: String, choices: [String]) -> Int {
        prompter.choose(message, detail: detail, choices: choices)
    }

    /// The cancel button comes first, so the action is index 1.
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
        prompter.askText(message, detail: detail, initial: initial, confirm: confirm, placeholder: placeholder)
    }
}
