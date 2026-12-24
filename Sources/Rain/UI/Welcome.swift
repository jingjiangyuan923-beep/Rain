import AppCore
import AppKit

final class Welcome: Pane {
    let word = label("Rain", 36, .fg, .semibold)
    let mark = NSImageView()
    let project = Action("macwindow.badge.plus", "打开新项目", 11)
    let open = Action("folder", "打开文件夹")
    let terminal = Action("terminal", "新建终端")
    private var rows = [(button: Action, key: NSTextField)]()

    init() {
        super.init(.bg)
        mark.image = symbol("cloud.rain.fill", 36)
        mark.contentTintColor = .accent
        add(mark, word)
        for (button, title, shortcut) in [(project, "打开新项目", "⌘ N"), (open, "打开文件夹", "⌘ O"),
                                          (terminal, "新建终端", "⌘ T")] {
            button.attributedTitle = NSAttributedString(
                string: "   " + title,
                attributes: [.foregroundColor: NSColor.fg, .font: NSFont.systemFont(ofSize: FontSize.ui)]
            )
            button.imagePosition = .imageLeading
            button.alignment = .left
            button.contentTintColor = .accent
            let keyLabel = label(shortcut, FontSize.tab, .muted, .medium)
            keyLabel.alignment = .right
            rows.append((button, keyLabel))
            add(button, keyLabel)
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        let x = bounds.midX
        let rowsHeight = CGFloat(rows.count) * 38 - 6
        let header: CGFloat = bounds.height >= rowsHeight + 68 ? 68 : 0
        mark.isHidden = header == 0
        word.isHidden = header == 0
        let y = max(0, (bounds.height - header - rowsHeight) / 2)
        mark.place(x - 64, y + 5, 40, 40)
        word.place(x - 16, y, 100, 46)
        for (i, row) in rows.enumerated() {
            let top = y + header + CGFloat(i) * 38
            row.button.place(x - 116, top, 160, 32)
            row.key.place(x + 48, top + 6, 68, 20)
        }
    }
}

final class FolderButton: Action {
    override func draw(_ dirtyRect: NSRect) {
        cell?.draw(withFrame: bounds.insetBy(dx: 10, dy: 0), in: self)
    }
}
