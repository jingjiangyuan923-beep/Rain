import Foundation

/// Width of the left sidebar. Dragging below half the minimum width collapses it, and
/// the width from before the drag is kept for when it reopens.
package struct SidebarLayout: Equatable, Sendable {
    package let minimumWidth: CGFloat
    package var preferredWidth: CGFloat
    package var collapsed = false

    package init(minimumWidth: CGFloat, preferredWidth: CGFloat, collapsed: Bool = false) {
        self.minimumWidth = minimumWidth
        self.preferredWidth = preferredWidth
        self.collapsed = collapsed
    }

    package func width(in available: CGFloat) -> CGFloat {
        collapsed ? 0 : min(preferredWidth, max(0, available))
    }

    // Leave the terminal's first column (12pt inset) free for selection.
    package func dividerFrame(in content: CGRect) -> CGRect {
        let x = width(in: content.width - WorkspaceMetrics.minimumMainWidth)
        return CGRect(x: content.minX + max(0, x - 3), y: content.minY,
                      width: collapsed ? 12 : 6, height: content.height)
    }

    // The empty editor can offer a wider grip clear of the system window resize border.
    package func revealFrame(in editor: CGRect) -> CGRect {
        guard collapsed, editor.height >= 48 else { return .zero }
        return CGRect(x: editor.minX, y: editor.minY, width: 24, height: editor.height - 4)
    }

    // Keep the pre-drag width when snapping closed, even after intermediate moves.
    package func dragged(to x: CGFloat, in available: CGFloat) -> Self {
        var result = self
        // A short pull from the window edge should reveal a usable panel.
        result.collapsed = x < (collapsed ? 16 : minimumWidth / 2)
        if !result.collapsed {
            result.preferredWidth = max(minimumWidth, min(available, x))
        }
        return result
    }
}

/// Height of the bottom terminal panel as a ratio of the content height. Dragging near
/// the bottom hides it and near the top expands it over the editor.
package struct TerminalLayout: Equatable, Sendable {
    package enum Mode: Equatable, Sendable { case hidden, split, expanded }

    private static let minimumHeight: CGFloat = 72 // Header, padding and one terminal row.
    private static let topSnap: CGFloat = 32
    private static let bottomSnap: CGFloat = 48
    private var ratio: CGFloat = 0.45
    package var mode: Mode = .split

    package init() {}

    package func height(in available: CGFloat) -> CGFloat {
        switch mode {
        case .hidden: return 0
        case .expanded: return available
        case .split:
            let height = max(Self.minimumHeight, (available * ratio).rounded())
            return min(max(0, available - Self.topSnap), height)
        }
    }

    // A split can grow the panel, but should never take over the editor or shrink a larger panel.
    package mutating func ensureHeight(_ requested: CGFloat, in available: CGFloat) {
        guard mode == .split, requested > height(in: available),
              requested <= available - Self.topSnap, available > 0 else { return }
        ratio = requested.rounded(.up) / available
    }

    // Always start from the mouse-down layout so restoring after a snap
    // returns to the split the user had before dragging.
    package func dragged(by delta: CGFloat, in available: CGFloat) -> Self {
        guard available > 0 else { return self }
        let target = height(in: available) + delta
        var result = self
        if target <= Self.bottomSnap {
            result.mode = .hidden
        } else if available - target <= Self.topSnap {
            result.mode = .expanded
        } else {
            result.mode = .split
            result.ratio = max(Self.minimumHeight, target) / available
        }
        return result
    }
}
