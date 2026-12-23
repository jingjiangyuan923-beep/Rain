import AppCore
import AppKit

extension NSTextView {
    func useEditingMenu() {
        if #available(macOS 15, *) { writingToolsBehavior = .none }
        let editing = NSMenu.toolContext()
        editing.addClipboardCommands(includeCut: true, target: self)
        menu = editing
    }
}

// AppKit rebuilds the field editor's menu when there is a selection. Return the
// original menu after that step so lookup, translation and services stay out.
class EditingField: NSTextField, NSTextViewDelegate {
    func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}

final class SearchField: NSSearchField, NSTextViewDelegate {
    func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }
}
