import Foundation

package enum Axis: Sendable { case columns, rows }
package enum Direction: Sendable { case left, right, up, down }

/// Geometry uses the same top-left origin as the terminal canvas.
indirect enum PaneLayout: Sendable {
    case pane(Int)
    case split(Int, Axis, CGFloat, PaneLayout, PaneLayout)

    static let gap: CGFloat = 9
    static let minimum = CGSize(width: 184, height: 108)

    var ids: [Int] {
        switch self {
        case let .pane(id): return [id]
        case let .split(_, _, _, a, b): return a.ids + b.ids
        }
    }

    var minimumSize: CGSize { requiredSize(perPane: Self.minimum) }

    // Keep the original proportions when restoring a tall terminal into a shallow panel.
    private static let compact = CGSize(width: 128, height: 64)

    func canDisplayAll(in size: CGSize) -> Bool {
        let required = requiredSize(perPane: Self.compact)
        return size.width >= required.width && size.height >= required.height
    }

    private func requiredSize(perPane: CGSize) -> CGSize {
        switch self {
        case .pane: return perPane
        case let .split(_, axis, _, a, b):
            let x = a.requiredSize(perPane: perPane), y = b.requiredSize(perPane: perPane)
            return axis == .columns
                ? CGSize(width: x.width + Self.gap + y.width, height: max(x.height, y.height))
                : CGSize(width: max(x.width, y.width), height: x.height + Self.gap + y.height)
        }
    }

    func fits(in size: CGSize) -> Bool {
        let required = minimumSize
        return size.width >= required.width && size.height >= required.height
    }

    func inserting(_ id: Int, after target: Int, axis: Axis) -> PaneLayout {
        switch self {
        case let .pane(old):
            return old == target ? .split(id, axis, 0.5, self, .pane(id)) : self
        case let .split(key, direction, ratio, a, b):
            return .split(key, direction, ratio,
                          a.inserting(id, after: target, axis: axis),
                          b.inserting(id, after: target, axis: axis))
        }
    }

    func removing(_ id: Int) -> PaneLayout? {
        switch self {
        case let .pane(old): return old == id ? nil : self
        case let .split(key, axis, ratio, a, b):
            guard let left = a.removing(id) else { return b }
            guard let right = b.removing(id) else { return a }
            return .split(key, axis, ratio, left, right)
        }
    }

    func moving(_ id: Int, to ratio: CGFloat) -> PaneLayout {
        guard case let .split(key, axis, current, a, b) = self else { return self }
        if id == key { return .split(key, axis, ratio, a, b) }
        return .split(key, axis, current, a.moving(id, to: ratio), b.moving(id, to: ratio))
    }

    struct Divider {
        let axis: Axis
        let frame: CGRect
        let parent: CGRect

        func ratio(at point: CGPoint) -> CGFloat {
            let (value, length) = axis == .columns
                ? (point.x - parent.minX, parent.width)
                : (point.y - parent.minY, parent.height)
            return (value - PaneLayout.gap / 2) / max(1, length - PaneLayout.gap)
        }
    }

    struct Geometry {
        let bounds: CGRect
        var panes: [Int: CGRect] = [:]
        var dividers: [Int: Divider] = [:]

        func pane(at point: CGPoint, zoomedPane: Int?) -> Int? {
            guard bounds.contains(point) else { return nil }
            return zoomedPane ?? panes.first(where: { $0.value.contains(point) })?.key
        }

        // Prefer a pane along the same row/column, then its nearest edge.
        func neighbor(of id: Int, toward direction: Direction) -> Int? {
            guard let from = panes[id] else { return nil }
            let horizontal = direction == .left || direction == .right
            let forward = direction == .right || direction == .down
            func along(_ rect: CGRect) -> CGFloat { horizontal ? rect.midX : rect.midY }
            func across(_ rect: CGRect) -> CGFloat { horizontal ? rect.midY : rect.midX }
            func half(_ rect: CGRect) -> CGFloat { (horizontal ? rect.height : rect.width) / 2 }
            func edge(_ rect: CGRect) -> CGFloat { (horizontal ? rect.width : rect.height) / 2 }
            var best: (CGFloat, CGFloat, Int)?
            for (key, rect) in panes where key != id {
                let distance = (along(rect) - along(from)) * (forward ? 1 : -1)
                let offset = abs(across(rect) - across(from))
                guard distance > 0, offset < half(rect) + half(from) else { continue }
                let score = (distance - edge(rect), offset, key)
                if let current = best {
                    if score < current { best = score }
                } else {
                    best = score
                }
            }
            return best?.2
        }
    }

    func geometry(in rect: CGRect) -> Geometry {
        var result = Geometry(bounds: rect)
        place(in: rect, result: &result)
        return result
    }

    private func place(in rect: CGRect, result: inout Geometry) {
        switch self {
        case let .pane(id):
            result.panes[id] = rect
        case let .split(id, axis, ratio, a, b):
            let columns = axis == .columns
            let edge: CGRectEdge = columns ? .minXEdge : .minYEdge
            func length(_ size: CGSize) -> CGFloat { columns ? size.width : size.height }
            let available = max(0, length(rect.size) - Self.gap)
            let floor = length(rect.size) >= length(minimumSize) ? Self.minimum : Self.compact
            let lo = length(a.requiredSize(perPane: floor))
            let hi = available - length(b.requiredSize(perPane: floor))
            let first = lo <= hi ? min(hi, max(lo, (available * ratio).rounded())) : available / 2
            let (left, rest) = rect.divided(atDistance: first, from: edge)
            let (bar, right) = rest.divided(atDistance: Self.gap, from: edge)
            result.dividers[id] = Divider(axis: axis, frame: bar, parent: rect)
            a.place(in: left, result: &result)
            b.place(in: right, result: &result)
        }
    }
}

package enum TerminalPreviewLayout {
    // Narrow docked panels can trade some preview width for a second terminal column.
    package static func width(available: CGFloat, preferred: CGFloat?, canvasMinimum: CGFloat) -> CGFloat {
        let minimum = min(320, max(240, available - 420))
        let reserved = min(420, max(260, available - 320))
        let desired = max(minimum, preferred ?? round(available * 0.42))
        let limit = max(minimum, available - canvasMinimum)
        return min(desired, limit, max(0, available - reserved))
    }
}
