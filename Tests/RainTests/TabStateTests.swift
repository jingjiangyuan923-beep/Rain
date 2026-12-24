@testable import Rain
import Testing

@Test func tabReuseRequiresSameOwnerAndTitle() {
    let owner = ObjectIdentifier(String.self)
    let current = TabState(id: owner, title: "main.swift", active: true)
    let changed = TabState(id: owner, title: "main.swift", active: false, dirty: true, toolTip: "Sources/main.swift")
    let renamed = TabState(id: owner, title: "App.swift", active: true)
    let other = TabState(id: ObjectIdentifier(Int.self), title: "main.swift", active: true)

    #expect(current != changed)
    #expect(current.matchesButton(changed))
    #expect(!current.matchesButton(renamed))
    #expect(!current.matchesButton(other))
}

@Test func tabCloseMarkPreservesUnsavedAndSplitSelection() {
    var tab = TabState(id: ObjectIdentifier(String.self), title: "Rain", active: false)
    #expect(tab.closeMark(hovered: false) == .hidden)
    #expect(tab.closeMark(hovered: true) == .cross)
    tab.dirty = true
    #expect(tab.closeMark(hovered: false) == .dot)
    #expect(tab.closeMark(hovered: true) == .cross)

    // Both visible terminals have a selected tab, even though just one has focus.
    let visible = TabState(id: ObjectIdentifier(Int.self), title: "zsh 1", active: false, selected: true)
    #expect(visible.highlighted)
    #expect(visible.closeMark(hovered: false) == .cross)
}
