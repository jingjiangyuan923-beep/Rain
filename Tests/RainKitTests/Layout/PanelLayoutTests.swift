import Foundation
import RainKit
import Testing

@Suite struct PanelLayoutTests {
    @Test func sidebarDragCollapsesAndRestoresPreferredWidth() {
        for minimum: CGFloat in [155, 260] {
            let start = SidebarLayout(minimumWidth: minimum, preferredWidth: minimum + 80)
            let narrow = start.dragged(to: minimum - 5, in: 500)
            #expect(narrow.width(in: 500) == minimum)
            #expect(start.dragged(to: 700, in: 500).width(in: 500) == 500)

            var hidden = start.dragged(to: 0, in: 500)
            #expect(hidden.collapsed)
            #expect(hidden.width(in: 500) == 0)
            #expect(hidden.dragged(to: 6, in: 500).collapsed)
            #expect(hidden.dragged(to: 24, in: 500).width(in: 500) == minimum)
            #expect(hidden.dragged(to: 320, in: 500).width(in: 500) == 320)

            hidden.collapsed = false
            #expect(hidden.width(in: minimum) == minimum)
            #expect(hidden.width(in: 500) == start.preferredWidth)
        }
    }

    @Test func collapsedSidebarCanBeGrabbedInsideTheWindowEdge() {
        let content = CGRect(x: 0, y: 32, width: 1470, height: 853)
        for minimum: CGFloat in [155, 260] {
            let hidden = SidebarLayout(minimumWidth: minimum, preferredWidth: 320, collapsed: true)
            let handle = hidden.dividerFrame(in: content)
            #expect(handle.contains(CGPoint(x: 11, y: 245)))
            #expect(handle.contains(CGPoint(x: 11, y: 810)))
            #expect(!handle.contains(CGPoint(x: 13, y: 810)))
            #expect(!handle.contains(CGPoint(x: 11, y: 15)))
            let editor = CGRect(x: 0, y: 32, width: 1470, height: 478)
            let reveal = hidden.revealFrame(in: editor)
            #expect(reveal.contains(CGPoint(x: 20, y: 245)))
            #expect(!reveal.contains(CGPoint(x: 20, y: 510)))
            #expect(!reveal.contains(CGPoint(x: 20, y: 810)))
            let open = hidden.dragged(to: 17, in: 940)
            #expect(open.revealFrame(in: editor).isEmpty)
            #expect(open.width(in: 940) == minimum)
            #expect(open.dividerFrame(in: content).midX == minimum)
        }
    }

    @Test func terminalDragExpandsAndRestoresSplitRatio() {
        for span: CGFloat in [450, 800, 1600] {
            let start = TerminalLayout().dragged(by: 40, in: span)
            let original = start.height(in: span)
            let distance = span - original
            let nearTop = start.dragged(by: distance - 60, in: span)
            #expect(nearTop.mode == .split)
            #expect(nearTop.height(in: span) == span - 60)

            var full = start.dragged(by: distance - 10, in: span)
            #expect(full.mode == .expanded)
            #expect(full.height(in: span) == span)
            #expect(full.height(in: span + 100) == span + 100)
            #expect(start.dragged(by: distance + 50, in: span).mode == .expanded)

            let pulledDown = full.dragged(by: -150, in: span)
            #expect(pulledDown.mode == .split)
            #expect(pulledDown.height(in: span) == span - 150)
            #expect(full.dragged(by: -span, in: span).height(in: span) == 0)
            full.mode = .split
            #expect(full.height(in: span) == original)
        }
    }

    @Test func terminalDragHidesAndReopens() {
        for span: CGFloat in [450, 800, 1600] {
            let start = TerminalLayout().dragged(by: 40, in: span)
            let original = start.height(in: span)
            let small = start.dragged(by: 90 - original, in: span)
            #expect(small.mode == .split)
            #expect(small.height(in: span) == 90)

            var hidden = start.dragged(by: 20 - original, in: span)
            #expect(hidden.mode == .hidden)
            #expect(hidden.height(in: span) == 0)
            #expect(hidden.height(in: span + 100) == 0)
            #expect(start.dragged(by: -original - 50, in: span).mode == .hidden)
            #expect(hidden.dragged(by: 5, in: span).mode == .hidden)

            let reopened = hidden.dragged(by: 160, in: span)
            #expect(reopened.mode == .split)
            #expect(reopened.height(in: span) == 160)
            #expect(hidden.dragged(by: span, in: span).mode == .expanded)
            hidden.mode = .split
            #expect(hidden.height(in: span) == original)
        }
    }

    @Test func makingRoomForPanesOnlyGrowsThePanelWhenNecessary() {
        var panel = TerminalLayout()
        let original = panel
        panel.ensureHeight(160, in: 800)
        #expect(panel == original)
        panel.ensureHeight(256, in: 450)
        #expect(panel.height(in: 450) == 256)
        let resized = panel
        panel.ensureHeight(520, in: 450)
        #expect(panel == resized)
        panel.mode = .hidden
        panel.ensureHeight(350, in: 450)
        #expect(panel.mode == .hidden)
        panel.mode = .expanded
        panel.ensureHeight(350, in: 450)
        panel.mode = .split
        #expect(panel == resized)
    }
}
