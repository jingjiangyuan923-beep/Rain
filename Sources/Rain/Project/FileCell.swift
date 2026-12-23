import AppCore
import AppKit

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
        textField?.textColor = change?.color ?? .fg
        imageView?.alphaValue = change?.isIgnored == true ? 0.55 : 1
        badge.isHidden = change == nil || change?.isIgnored == true
        badge.textColor = change?.color
        badge.stringValue = badge.isHidden ? "" : (entry.folder ? "●" : change?.badge ?? "")
        let detail = change.map { entry.folder && !$0.isIgnored ? "包含 Git 变更" : "Git · " + $0.detail }
        toolTip = [entry.url.path, detail].compactMap { $0 }.joined(separator: "\n")
        needsLayout = true
    }

    private static let openFolderIcon = NSImage(size: NSSize(width: 16, height: 16), flipped: true) { _ in
        NSColor(0x4e7aa8).setFill()
        let back = NSBezierPath(roundedRect: NSRect(x: 0.5, y: 4, width: 13, height: 10), xRadius: 1.4, yRadius: 1.4)
        back.appendRoundedRect(NSRect(x: 0.5, y: 2, width: 6, height: 5), xRadius: 1.2, yRadius: 1.2)
        back.fill()

        NSColor.accent.setFill()
        let front = NSBezierPath()
        front.move(to: NSPoint(x: 1.5, y: 14))
        front.line(to: NSPoint(x: 3.5, y: 7.8))
        front.curve(to: NSPoint(x: 5, y: 6.9), controlPoint1: NSPoint(x: 3.7, y: 7), controlPoint2: NSPoint(x: 4.2, y: 6.9))
        front.line(to: NSPoint(x: 15, y: 6.9))
        front.curve(to: NSPoint(x: 15.7, y: 8), controlPoint1: NSPoint(x: 15.9, y: 6.9), controlPoint2: NSPoint(x: 16, y: 7.3))
        front.line(to: NSPoint(x: 14, y: 13))
        front.curve(to: NSPoint(x: 12.7, y: 14), controlPoint1: NSPoint(x: 13.8, y: 13.7), controlPoint2: NSPoint(x: 13.4, y: 14))
        front.close()
        front.fill()
        return true
    }

    func setIcon(for item: Entry, expanded: Bool) {
        if item.folder && expanded {
            imageView?.contentTintColor = nil
            imageView?.image = Self.openFolderIcon
        } else {
            let style = item.folder ? ("folder.fill", NSColor(0x8c9eb6)) : fileStyle(item.url)
            imageView?.image = symbol(style.0)
            imageView?.contentTintColor = style.1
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
        NSColor.selected.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 5, dy: 1), xRadius: 5, yRadius: 5).fill()
    }
}
