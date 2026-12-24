import Foundation

/// Pure state machine for Rain's tabbed & optionally left/right split terminal console.
struct ConsoleLayout<Item: Equatable> {
    enum Side: Equatable { case left, right }

    struct Split: Equatable {
        var leftItems: [Item]
        var rightItems: [Item]
        var left: Item
        var right: Item
    }

    private(set) var items: [Item] = []
    private(set) var current: Item?
    private(set) var split: Split?

    var isSplit: Bool { split != nil }

    func isVisible(_ item: Item) -> Bool {
        item == current || item == split?.left || item == split?.right
    }

    func location(of item: Item) -> (side: Side, index: Int)? {
        if let split {
            if let index = split.leftItems.firstIndex(of: item) { return (.left, index) }
            if let index = split.rightItems.firstIndex(of: item) { return (.right, index) }
            return nil
        }
        return items.firstIndex(of: item).map { (.left, $0) }
    }

    mutating func append(_ item: Item) {
        if var state = split {
            if current == state.left {
                state.leftItems.append(item)
                state.left = item
            } else {
                state.rightItems.append(item)
                state.right = item
            }
            split = state
            items = state.leftItems + state.rightItems
        } else {
            items.append(item)
        }
        current = item
    }

    mutating func select(_ item: Item?) {
        if let item, var state = split {
            if state.leftItems.contains(item) {
                state.left = item
            } else if state.rightItems.contains(item) {
                state.right = item
            }
            split = state
        }
        current = item
    }

    @discardableResult
    mutating func focusVisible(_ item: Item) -> Bool {
        guard let state = split, current != item, item == state.left || item == state.right else { return false }
        current = item
        return true
    }

    mutating func toggleSplit(makeItem: () -> Item) {
        if split != nil {
            split = nil
            select(current)
            return
        }
        while items.count < 2 { append(makeItem()) }
        guard let active = current, let index = items.firstIndex(of: active) else { return }
        let splitAt = min(index + 1, items.count - 1)
        let leftItems = Array(items[..<splitAt])
        let rightItems = Array(items[splitAt...])
        let left = leftItems.contains(active) ? active : leftItems.last!
        let right = rightItems.contains(active) ? active : rightItems.first!
        split = Split(leftItems: leftItems, rightItems: rightItems, left: left, right: right)
        select(active)
    }

    @discardableResult
    mutating func remove(_ item: Item) -> Bool {
        guard let index = items.firstIndex(of: item) else { return false }
        items.remove(at: index)
        var next = current
        if var state = split {
            if let i = state.leftItems.firstIndex(of: item) {
                state.leftItems.remove(at: i)
                if state.leftItems.isEmpty {
                    split = nil
                    next = state.right
                } else {
                    if state.left == item {
                        state.left = state.leftItems[min(i, state.leftItems.count - 1)]
                    }
                    split = state
                    if current == item { next = state.left }
                }
            } else if let i = state.rightItems.firstIndex(of: item) {
                state.rightItems.remove(at: i)
                if state.rightItems.isEmpty {
                    split = nil
                    next = state.left
                } else {
                    if state.right == item {
                        state.right = state.rightItems[min(i, state.rightItems.count - 1)]
                    }
                    split = state
                    if current == item { next = state.right }
                }
            }
        } else if current == item {
            next = items.isEmpty ? nil : items[min(index, items.count - 1)]
        }
        select(next)
        return true
    }

    mutating func reset() {
        items.removeAll()
        current = nil
        split = nil
    }
}
