@testable import Rain
import Foundation
import Testing

@Test func terminalDragExpandsAndRestores() {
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
