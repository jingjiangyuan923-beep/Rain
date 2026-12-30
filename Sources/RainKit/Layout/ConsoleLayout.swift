/// Tabs own their pane trees. Resizing the console never changes tab membership or selection.
package struct ConsoleLayout<Item: Equatable> {
    package private(set) var items: [Item] = []
    package private(set) var current: Item?

    package init() {}

    package mutating func append(_ item: Item) {
        items.append(item)
        current = item
    }

    package mutating func select(_ item: Item) {
        guard items.contains(item) else { return }
        current = item
    }

    @discardableResult
    package mutating func remove(_ item: Item) -> Bool {
        guard let index = items.firstIndex(of: item) else { return false }
        items.remove(at: index)
        if current == item {
            current = items.indices.contains(index) ? items[index] : items.last
        }
        return true
    }

    package mutating func reset() {
        items.removeAll()
        current = nil
    }
}

/// Only a split tab can zoom a pane independently of the terminal panel.
package struct ConsoleZoom: Sendable {
    package let targetsPane: Bool
    package let isZoomed: Bool

    package init(paneCount: Int, expanded: Bool, paneZoomed: Bool) {
        targetsPane = paneCount > 1
        isZoomed = targetsPane ? paneZoomed : expanded
    }
}
