import RainKit
import Testing

@Suite struct ConsoleLayoutTests {
    @Test func splittingFocusingAndCollapsingTerminals() {
        var layout = ConsoleLayout<Int>()
        var nextID = 1
        func make() -> Int { defer { nextID += 1 }; return nextID }

        layout.append(make()) // 1
        #expect(layout.items == [1])
        #expect(layout.current == 1)
        #expect(!layout.isSplit)

        // Splitting with one terminal creates a second one on the right and focuses it.
        layout.toggleSplit(makeItem: make)
        #expect(layout.isSplit)
        #expect(layout.split?.leftItems == [1])
        #expect(layout.split?.rightItems == [2])
        #expect(layout.split?.left == 1)
        #expect(layout.split?.right == 2)
        #expect(layout.current == 2)

        // Appending adds to the focused (right) side.
        layout.append(make()) // 3
        #expect(layout.split?.rightItems == [2, 3])
        #expect(layout.split?.right == 3)
        #expect(layout.current == 3)
        #expect(layout.location(of: 3)?.side == .right)
        #expect(layout.location(of: 3)?.index == 1)

        // Clicking the visible left terminal switches focus without altering tab selections.
        let focusedLeft = layout.focusVisible(1)
        #expect(focusedLeft)
        #expect(layout.current == 1)
        let focusedHidden = layout.focusVisible(2)
        #expect(!focusedHidden)

        // Removing the sole left terminal collapses the split to the surviving right items.
        let removed1 = layout.remove(1)
        #expect(removed1)
        #expect(!layout.isSplit)
        #expect(layout.items == [2, 3])
        #expect(layout.current == 3)

        // Removing active tabs selects neighbors until empty.
        let removed3 = layout.remove(3)
        #expect(removed3)
        #expect(layout.current == 2)
        let removed2 = layout.remove(2)
        #expect(removed2)
        #expect(layout.current == nil)
        #expect(layout.items.isEmpty)
    }
}
