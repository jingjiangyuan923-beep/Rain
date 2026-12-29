import AppKit

package extension NSTextView {
    /// Installs a minimal clipboard context menu and disables system writing tools.
    func useEditingMenu() {
        if #available(macOS 15, *) { writingToolsBehavior = .none }
        let editing = NSMenu.toolContext()
        editing.addClipboardCommands(includeCut: true, target: self)
        menu = editing
    }
}

/// Text field whose field editor keeps its minimal clipboard menu instead of system lookup items.
open class EditingField: NSTextField, NSTextViewDelegate {
    open func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}

/// Search field whose field editor keeps its minimal clipboard menu instead of system lookup items.
package final class SearchField: NSSearchField, NSTextViewDelegate {
    package func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}
