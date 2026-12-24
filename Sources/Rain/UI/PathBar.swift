import AppCore
import AppKit

/// Keep the breadcrumb anchored while the save notice changes length.
final class PathBar: Pane {
    static let height: CGFloat = 28

    private let path = label("", FontSize.status, .muted)
    private let message = label("", FontSize.status, .dim)
    private var file: URL?
    private var folder: URL?

    init() {
        super.init(.bg)
        path.lineBreakMode = .byTruncatingMiddle
        message.alignment = .right
        add(path, message)
    }

    required init?(coder: NSCoder) { fatalError() }

    func update(file: URL?, folder: URL?, notice: String, warning: Bool) {
        if self.file != file || self.folder != folder {
            self.file = file
            self.folder = folder
            var parts = file?.pathComponents ?? []
            if let root = folder?.resolvingSymlinksInPath().pathComponents, parts.starts(with: root) {
                parts.removeFirst(max(0, root.count - 1))
            }
            path.stringValue = parts.joined(separator: "   ›   ")
            path.toolTip = file?.path
        }
        message.textColor = warning ? .warning : .dim
        if message.stringValue != notice {
            message.stringValue = notice
            message.toolTip = notice.isEmpty ? nil : notice
            needsLayout = true
        }
    }

    override func layout() {
        super.layout()
        let available = max(0, bounds.width - 30)
        // Ordinary notices always fit in the same slot. Warnings may use more space.
        let width = min(available * 0.6, max(80, ceil(message.intrinsicContentSize.width)))
        path.place(15, 5, available - width - 12, 19)
        message.place(15 + available - width, 5, width, 19)
    }
}
