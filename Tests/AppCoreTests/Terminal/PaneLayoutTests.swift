@testable import AppCore
import AppKit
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

    @Test func minimumSizeAccountsForNestedSplits() {
        let required = Self.sample.minimumSize
        #expect(Self.sample.fits(in: required))
        #expect(!Self.sample.fits(in: CGSize(width: required.width, height: required.height - 1)))
        #expect(!Self.sample.fits(in: CGSize(width: required.width - 1, height: required.height)))
        #expect(Self.sample.geometry(in: Self.bounds).panes.count == 3)
    }

    @Test func previewLeavesRoomForExistingSplitsWheneverPossible() {
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: nil, canvasMinimum: 420) == 420)
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: 100, canvasMinimum: 420) == 320)
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: 600, canvasMinimum: 620) == 380)
        #expect(TerminalPreviewLayout.width(available: 790, preferred: 600, canvasMinimum: 620) == 320)
    }

    @Test func dockedPreviewLeavesUsableSpaceForTerminalAndPreviewControls() {
        let compact = TerminalPreviewLayout.width(available: 523, preferred: nil, canvasMinimum: 184)
        #expect(compact >= 240)
        #expect(523 - compact >= 260)
        let split = TerminalPreviewLayout.width(available: 645, preferred: 460, canvasMinimum: 377)
        #expect(split == 268)
    }

    @Test func restoringADockedPanelKeepsNestedPanesAndDividerRatios() throws {
        let tree = Self.sample.moving(2, to: 0.6).moving(3, to: 0.4)
        let docked = CGRect(x: 0, y: 0, width: 530, height: 170)
        let original = tree.geometry(in: docked)
        #expect(tree.canDisplayAll(in: docked.size))
        #expect(!tree.canDisplayAll(in: CGSize(width: 530, height: 70)))
        #expect(original.panes.count == 3)
        let upper = try #require(original.panes[2])
        let lower = try #require(original.panes[3])
        #expect(upper.height < lower.height)
        #expect(upper.height >= 64)
        #expect(original.neighbor(of: 3, toward: .up) == 2)
        #expect(tree.geometry(in: Self.bounds).panes[2]?.height == 240)
        #expect(tree.geometry(in: docked).panes == original.panes)
    }
}
