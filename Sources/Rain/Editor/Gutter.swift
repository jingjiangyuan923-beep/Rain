import AppCore
import AppKit

final class Gutter: Pane {
    weak var doc: Document?

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard let doc,
              let layout = doc.text.layoutManager,
              let container = doc.text.textContainer else { return }
        let offset = doc.text.textContainerOrigin.y - doc.scroll.contentView.bounds.minY
        let current = doc.row(doc.text.selectedRange().location)
        let font = NSFont.monospacedDigitSystemFont(ofSize: FontSize.gutter, weight: .regular)

        func drawNumber(_ index: Int, y: CGFloat) {
            let label = "\(index + 1)" as NSString
            let attrs: [NSAttributedString.Key: Any] = [
                .font: font,
                .foregroundColor: index == current ? NSColor.fg : NSColor.dim
            ]
            let x = bounds.width - 7 - label.size(withAttributes: attrs).width
            label.draw(at: NSPoint(x: x, y: y + offset + 2), withAttributes: attrs)
        }

        var box = doc.scroll.contentView.bounds
        box.origin.y -= doc.text.textContainerOrigin.y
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
