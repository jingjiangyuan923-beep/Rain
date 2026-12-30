import RainKit
import Testing

@Suite struct ConsoleLayoutTests {
    @Test func singlePaneZoomTracksTheEntireTerminal() {
        for count in 0...1 {
            let docked = ConsoleZoom(paneCount: count, expanded: false, paneZoomed: false)
            #expect(!docked.targetsPane)
            #expect(!docked.isZoomed)
            let expanded = ConsoleZoom(paneCount: count, expanded: true, paneZoomed: false)
            #expect(!expanded.targetsPane)
            #expect(expanded.isZoomed)
        }
    }

    @Test func splitPaneZoomIsIndependentOfTerminalHeight() {
        for expanded in [true, false] {
            let split = ConsoleZoom(paneCount: 2, expanded: expanded, paneZoomed: false)
            #expect(split.targetsPane)
            #expect(!split.isZoomed)
            let zoomed = ConsoleZoom(paneCount: 3, expanded: expanded, paneZoomed: true)
            #expect(zoomed.targetsPane)
            #expect(zoomed.isZoomed)
        }
    }

    @Test func toolbarCanReuseControlsOnlyForEquivalentZoomStates() {
        let expanded = ConsoleZoom(paneCount: 2, expanded: true, paneZoomed: false)
        #expect(expanded == ConsoleZoom(paneCount: 3, expanded: true, paneZoomed: false))
        #expect(expanded != ConsoleZoom(paneCount: 2, expanded: false, paneZoomed: false))
        #expect(expanded != ConsoleZoom(paneCount: 1, expanded: true, paneZoomed: false))
        #expect(expanded != ConsoleZoom(paneCount: 2, expanded: true, paneZoomed: true))
    }

    @Test func selectingTabsKeepsTheirOrderAndIgnoresStaleSelections() {
        var layout = ConsoleLayout<Int>()
        for id in 1...3 { layout.append(id) }
        #expect(layout.current == 3)
        layout.select(1)
        layout.select(99)
        #expect(layout.items == [1, 2, 3])
        #expect(layout.current == 1)
    }

    @Test func onlyChangingTheActiveTabRequiresAVisibilityTransition() {
        var layout = ConsoleLayout<Int>()
        layout.append(1)
        layout.append(2)
        let transitions = [2, 99, 1, 1].map { layout.select($0) }
        #expect(transitions == [false, false, true, false])
        #expect(layout.current == 1)
        #expect(layout.items == [1, 2])
    }

    @Test func closingBackgroundTabsPreservesFocusAndClosingCurrentSelectsNeighbor() {
        var layout = ConsoleLayout<Int>()
        for id in 1...4 { layout.append(id) }
        layout.select(2)
        layout.remove(1)
        #expect(layout.current == 2)
        layout.remove(2)
        #expect(layout.current == 3)
        layout.select(4)
        layout.remove(4)
        #expect(layout.current == 3)
        layout.remove(3)
        #expect(layout.items.isEmpty)
        #expect(layout.current == nil)
    }

    @Test func resizingMaximizingAndRestoringLeaveTheSameTabSelected() {
        var tabs = ConsoleLayout<Int>()
        tabs.append(1)
        tabs.append(2)
        tabs.select(1)
        var panel = TerminalLayout()
        panel.ensureHeight(256, in: 450)
        let height = panel.height(in: 450)
        #expect(height == 256)
        #expect(panel.mode == .split)
        panel.mode = .expanded
        #expect(panel.height(in: 450) == 450)
        tabs.select(2)
        panel.mode = .split
        #expect(panel.height(in: 450) == height)
        #expect(tabs.current == 2)
        #expect(tabs.items == [1, 2])
        tabs.reset()
        #expect(tabs.items.isEmpty)
        #expect(tabs.current == nil)
    }
}
