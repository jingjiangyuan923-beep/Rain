import AppKit
import RainSyntax

@MainActor
final class SyntaxCoordinator {
    /// Results up to this many spans are painted at once; larger ones paint as text scrolls into view.
    private static let eagerSpanLimit = 4_000

    private var revision = 0
    private var pending: DispatchWorkItem?
    private var tree: SyntaxTree?
    private var edits = TextEdits()
    private var unpainted = Syntax.PendingPaint()
    private(set) var lastPaintRange: NSRange?
    /// Characters worth painting now: the viewport plus a margin. Supplied by the document.
    var visibleRange: () -> NSRange = { NSRange(location: 0, length: Int.max / 2) }

    func recordEdit(_ range: NSRange, delta: Int, length: Int) {
        revision += 1
        edits.include(range, length: length)
        unpainted.shift(edited: range, delta: delta)
    }

    func cancel() {
        pending?.cancel()
        pending = nil
        revision += 1
        tree = nil
        unpainted = Syntax.PendingPaint()
    }

    func rebuild(
        snapshot: @autoclosure () -> NSString,
        file: URL,
        starts: LineIndex,
        layoutManager: NSLayoutManager?,
        incremental: Bool,
        suppressed: Bool
    ) {
        pending?.cancel()
        pending = nil
        lastPaintRange = nil
        let hadColor = tree != nil
        if !incremental {
            tree = nil
            edits = TextEdits()
            unpainted = Syntax.PendingPaint()
        }
        revision += 1
        let ticket = revision
        guard !suppressed else { return }
        // Plain text without previous highlights needs no whole-document attribute removal.
        if !hadColor, starts.length > Syntax.maximumLength || Grammar(file: file) == nil {
            lastPaintRange = NSRange(location: 0, length: 0)
            return
        }
        pending = Syntax.highlight(
            snapshot(),
            file: file,
            starts: starts,
            previous: tree,
            edits: edits
        ) { [weak self, weak layoutManager] result in
            guard let self, self.revision == ticket, let layoutManager else { return }
            layoutManager.removeTemporaryAttribute(.foregroundColor, forCharacterRange: result.range)
            self.unpainted.replace(result.range, with: result.spans)
            let eager = self.unpainted.spans.count <= Self.eagerSpanLimit
            Syntax.paint(eager ? self.unpainted.takeAll() : self.unpainted.take(self.visibleRange()), on: layoutManager)
            self.lastPaintRange = result.range
            self.tree = result.tree
            self.edits = TextEdits()
            self.pending = nil
        }
    }

    /// Paints spans that scrolled into view since the last result arrived.
    func paintVisible(on layoutManager: NSLayoutManager?) {
        guard let layoutManager, !unpainted.isEmpty else { return }
        Syntax.paint(unpainted.take(visibleRange()), on: layoutManager)
    }

    /// Gives just-typed characters the color of their neighbor so they do not flash the default
    /// foreground before the next incremental highlight lands.
    func inheritColor(into range: NSRange, text: NSString, layoutManager: NSLayoutManager?) {
        guard tree != nil, let layoutManager,
              let source = Syntax.colorSource(forInsertion: range, in: text),
              let color = layoutManager.temporaryAttribute(.foregroundColor, atCharacterIndex: source, effectiveRange: nil)
        else { return }
        layoutManager.addTemporaryAttribute(.foregroundColor, value: color, forCharacterRange: range)
    }
}
