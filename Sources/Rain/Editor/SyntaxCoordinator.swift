import AppKit
import RainSyntax

@MainActor
final class SyntaxCoordinator {
    private var revision = 0
    private var pending: DispatchWorkItem?
    private var tree: SyntaxTree?
    private var edits = TextEdits()
    private(set) var lastPaintRange: NSRange?

    func recordEdit(_ range: NSRange, length: Int) {
        revision += 1
        edits.include(range, length: length)
    }

    func cancel() {
        pending?.cancel()
        pending = nil
        revision += 1
        tree = nil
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
            Syntax.paint(result, on: layoutManager)
            self.lastPaintRange = result.range
            self.tree = result.tree
            self.edits = TextEdits()
            self.pending = nil
        }
    }
}
