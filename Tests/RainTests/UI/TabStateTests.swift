import AppCore
@testable import Rain
import RainKit
import Testing

@Suite struct TabStateTests {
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

    @Test func tabCloseMarkReflectsHoverChangesAndActiveTab() {
        var tab = TabState(id: ObjectIdentifier(String.self), title: "Rain", active: false)
        #expect(tab.closeMark(hovered: false) == .hidden)
        #expect(tab.closeMark(hovered: true) == .cross)
        tab.dirty = true
        #expect(tab.closeMark(hovered: false) == .dot)
        #expect(tab.closeMark(hovered: true) == .cross)

        var active = TabState(id: ObjectIdentifier(Int.self), title: "zsh 1", active: true)
        #expect(active.closeMark(hovered: false) == .cross)
        active.dirty = true
        #expect(active.closeMark(hovered: false) == .dot)
        #expect(active.closeMark(hovered: true) == .cross)
    }

    @Test func gitChangeColorsDistinguishAdditionsConflictsRenamesAndModifications() {
        #expect(GitChange.ignored.color.rgb == 0x858e9c)
        #expect(GitChange(code: "??").color.rgb == 0x87ce91)
        #expect(GitChange(code: "UU").color.rgb == 0xff8188)
        #expect(GitChange(code: "R ").color.rgb == 0x82bdff)
        #expect(GitChange(code: " M").color.rgb == 0xe9bd78)
    }
}
