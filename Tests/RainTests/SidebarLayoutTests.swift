@testable import Rain
import Foundation
import Testing

@Test func sidebarDragCollapsesAndRestores() {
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
