import AppCore
import AppKit
@testable import Line
import Testing

@Suite struct PaneLayoutTests {
    private static let bounds = CGRect(x: 0, y: 0, width: 1009, height: 609)
    private static let sample = PaneLayout.pane(1)
        .inserting(2, after: 1, axis: .columns)
        .inserting(3, after: 2, axis: .rows)

    @Test func nestedPanesAndDirectionalNeighbors() {
        let grid = Self.sample.geometry(in: Self.bounds)
        #expect(grid.panes[1] == CGRect(x: 0, y: 0, width: 500, height: 609))
        #expect(grid.panes[2] == CGRect(x: 509, y: 0, width: 500, height: 300))
        #expect(grid.panes[3] == CGRect(x: 509, y: 309, width: 500, height: 300))
        #expect(grid.neighbor(of: 1, toward: .right) == 2)
        #expect(grid.neighbor(of: 2, toward: .down) == 3)
        #expect(grid.neighbor(of: 3, toward: .up) == 2)
        #expect(grid.neighbor(of: 3, toward: .left) == 1)
        #expect(grid.neighbor(of: 1, toward: .down) == nil)
    }

    @Test func clickTargetsVisiblePaneIncludingPadding() {
        let grid = Self.sample.geometry(in: Self.bounds)
        #expect(grid.pane(at: CGPoint(x: 100, y: 500), zoomedPane: nil) == 1)
        #expect(grid.pane(at: CGPoint(x: 510, y: 2), zoomedPane: nil) == 2)
        #expect(grid.pane(at: CGPoint(x: 800, y: 500), zoomedPane: nil) == 3)
        #expect(grid.pane(at: CGPoint(x: 504, y: 100), zoomedPane: nil) == nil)
        #expect(grid.pane(at: CGPoint(x: 800, y: 304), zoomedPane: nil) == nil)
        #expect(grid.pane(at: CGPoint(x: 800, y: 500), zoomedPane: 1) == 1)
        #expect(grid.pane(at: CGPoint(x: 504, y: 100), zoomedPane: 3) == 3)
        #expect(grid.pane(at: CGPoint(x: 1100, y: 300), zoomedPane: 2) == nil)
        #expect(grid.pane(at: CGPoint(x: 100, y: -10), zoomedPane: nil) == nil)
    }

    @MainActor
    @Test func stockOverlayPassesClicksThroughItsSubviews() {
        let root = NSView(frame: Self.bounds)
        let content = NSView(frame: Self.bounds)
        let overlay = StockOverlay(frame: NSRect(x: 745, y: 0, width: 252, height: 20))
        overlay.addSubview(NSView(frame: overlay.bounds))
        root.addSubview(content)
        root.addSubview(overlay)
        #expect(root.hitTest(NSPoint(x: 900, y: 14)) === content)
    }

    @Test func draggingNestedSplitClampsMinimumSizes() throws {
        let grid = Self.sample.geometry(in: Self.bounds)
        let inner = try #require(grid.dividers[3])
        let fraction = inner.ratio(at: CGPoint(x: 750, y: 244.5))
        let moved = Self.sample.moving(3, to: fraction).geometry(in: Self.bounds)
        #expect(moved.panes[2]?.height == 240)
        #expect(moved.panes[3]?.height == 360)
        #expect(moved.panes[1] == grid.panes[1])
        let clamped = Self.sample.moving(2, to: -0.2).moving(3, to: 1.3).geometry(in: Self.bounds)
        #expect(clamped.panes[1]?.width == PaneLayout.minimum.width)
        #expect(clamped.panes[3]?.height == PaneLayout.minimum.height)
    }

    @Test func closingDoesNotRecreateSurvivors() throws {
        let right = try #require(Self.sample.removing(1))
        #expect(right.ids == [2, 3])
        #expect(right.geometry(in: Self.bounds).panes[2]?.width == Self.bounds.width)
        let last = try #require(right.removing(2))
        #expect(last.geometry(in: Self.bounds).panes[3] == Self.bounds)
        #expect(last.removing(3) == nil)
    }
}
