import AppKit

package extension NSTextView {
    func useEditingMenu() {
        if #available(macOS 15, *) { writingToolsBehavior = .none }
        let editing = NSMenu.toolContext()
        editing.addClipboardCommands(includeCut: true, target: self)
        menu = editing
    }
}

// AppKit rebuilds the field editor's menu when there is a selection. Return the
// original menu after that step so lookup, translation and services stay out.
open class EditingField: NSTextField, NSTextViewDelegate {
    open func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}

package final class SearchField: NSSearchField, NSTextViewDelegate {
    package func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}
