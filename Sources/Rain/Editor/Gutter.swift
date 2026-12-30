import AppCore
import AppKit
import RainKit

final class Gutter: Pane {
    private static let numberFont = NSFont.monospacedDigitSystemFont(ofSize: FontSize.gutter, weight: .regular)
    private static let activeAttributes: [NSAttributedString.Key: Any] = [
        .font: numberFont,
        .foregroundColor: NSColor.fg
    ]
    private static let inactiveAttributes: [NSAttributedString.Key: Any] = [
        .font: numberFont,
        .foregroundColor: NSColor.dim
    ]

    /// Every digit has this advance in the monospaced-digit font, so labels are never measured.
    static let digitWidth = ("0" as NSString).size(withAttributes: inactiveAttributes).width

    weak var doc: Document?
    private var displayedRow = -1
    private var displayedLineCount = -1

    func setCurrentRow(_ row: Int) {
        guard row != displayedRow else { return }
        displayedRow = row
        needsDisplay = true
    }

    func updateState(currentRow: Int, lineCount: Int, force: Bool) {
        guard force || currentRow != displayedRow || lineCount != displayedLineCount else { return }
        displayedRow = currentRow
        displayedLineCount = lineCount
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard let doc,
              let layout = doc.text.layoutManager,
              let container = doc.text.textContainer else { return }
        let offset = doc.text.textContainerOrigin.y - doc.scroll.contentView.bounds.minY
        let current = doc.row(doc.text.selectedRange().location)
        displayedRow = current
        displayedLineCount = doc.starts.count

        func drawNumber(_ index: Int, y: CGFloat) {
            let label = "\(index + 1)" as NSString
            let attrs = index == current ? Self.activeAttributes : Self.inactiveAttributes
            let x = GutterMetrics.labelX(line: index + 1, gutterWidth: bounds.width, digitWidth: Self.digitWidth)
            label.draw(at: NSPoint(x: x, y: y + offset + 2), withAttributes: attrs)
        }

        let viewport = doc.scroll.contentView.bounds
        let clippedTop = max(viewport.minY, dirtyRect.minY + viewport.minY - 4)
        let clippedBottom = min(viewport.maxY, dirtyRect.maxY + viewport.minY + 4)
        var box = NSRect(
            x: viewport.minX,
            y: clippedTop - doc.text.textContainerOrigin.y,
            width: viewport.width,
            height: max(0, clippedBottom - clippedTop)
        )
        if box.height == 0 {
            box = viewport
            box.origin.y -= doc.text.textContainerOrigin.y
        }
        let range = layout.glyphRange(forBoundingRect: box, in: container)
        layout.enumerateLineFragments(forGlyphRange: range) { rect, _, _, glyphs, _ in
            let pos = layout.characterIndexForGlyph(at: glyphs.location)
            let index = doc.row(pos)
            if doc.starts[index] == pos { drawNumber(index, y: rect.minY) }
        }
        if layout.extraLineFragmentTextContainer != nil {
            drawNumber(doc.starts.count - 1, y: layout.extraLineFragmentRect.minY)
        }
    }
}
