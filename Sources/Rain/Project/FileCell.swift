import AppCore
import AppKit
import RainKit

final class FileCell: NSTableCellView {
    override var isFlipped: Bool { true }
    static let badgeWidth: CGFloat = 21
    let badge = label("", 12, .muted, .semibold)
    private var decoratedURL: URL?
    private var displayedChange: GitChange?

    func decorate(_ entry: Entry, change: GitChange?) {
        guard decoratedURL != entry.url || displayedChange != change else { return }
        decoratedURL = entry.url
        displayedChange = change
        textField?.textColor = change?.isIgnored == true ? .dim : .secondaryText
        imageView?.alphaValue = change?.isIgnored == true ? 0.55 : 1
        badge.isHidden = change == nil || change?.isIgnored == true
        badge.textColor = change?.color
        badge.stringValue = badge.isHidden ? "" : (entry.folder ? "●" : change?.badge ?? "")
        let detail = change.map { entry.folder && !$0.isIgnored ? "包含 Git 变更" : "Git · " + $0.detail }
        toolTip = [entry.url.path, detail].compactMap { $0 }.joined(separator: "\n")
        needsLayout = true
    }

    func setIcon(for item: Entry, expanded: Bool) {
        if item.folder {
            imageView?.image = symbol(expanded ? "folder.fill" : "folder")
            imageView?.contentTintColor = expanded ? .accent : .muted
        } else {
            let (name, color) = fileStyle(item.url)
            imageView?.image = symbol(name)
            imageView?.contentTintColor = color.blended(withFraction: 0.65, of: .dim)
        }
    }

    override func layout() {
        super.layout()
        imageView?.place(1, 6, 16, 16)
        let reserve = badge.isHidden ? 0 : Self.badgeWidth
        textField?.place(23, 4, bounds.width - 26 - reserve, bounds.height - 7)
        badge.place(bounds.width - Self.badgeWidth, 6, 18, 17)
    }
}

final class Row: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        (isEmphasized ? NSColor.selected : NSColor.selectedInactive).setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 5, dy: 1), xRadius: 5, yRadius: 5).fill()
    }
}
