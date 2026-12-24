import Foundation

// Each block stores UTF-16 line starts relative to its first line. Inserting
// characters shifts a few block bases, without copying every later line.
package struct LineIndex: Sendable {
    private struct Block: Sendable {
        var row: Int
        var base: Int
        var offsets: [Int]
    }

    private static let capacity = 512
    private var blocks: [Block] = []
    package private(set) var count = 0
    package private(set) var length = 0

    package init(_ string: String = "") {
        var offsets = [0]
        var base = 0
        for unit in string.utf16 {
            length += 1
            if unit != 10 { continue }
            if offsets.count == Self.capacity {
                blocks.append(Block(row: count, base: base, offsets: offsets))
                count += offsets.count
                base = length
                offsets = []
            }
            offsets.append(length - base)
        }
        blocks.append(Block(row: count, base: base, offsets: offsets))
        count += offsets.count
    }

    private func blockIndex(_ fits: (Block) -> Bool) -> Int {
        var lo = 0, hi = blocks.count
        while lo + 1 < hi {
            let mid = (lo + hi) / 2
            if fits(blocks[mid]) { lo = mid } else { hi = mid }
        }
        return lo
    }

    package subscript(row: Int) -> Int {
        let block = blocks[blockIndex { $0.row <= row }]
        return block.base + block.offsets[row - block.row]
    }

    package func row(at position: Int) -> Int {
        let block = blocks[blockIndex { $0.base <= position }]
        var lo = 0, hi = block.offsets.count
        while lo + 1 < hi {
            let mid = (lo + hi) / 2
            if block.base + block.offsets[mid] <= position { lo = mid } else { hi = mid }
        }
        return block.row + lo
    }

    // NSTextStorage reports the replacement range in the new text.
    package mutating func update(_ text: NSString, range: NSRange, delta: Int) {
        let oldEnd = NSMaxRange(range) - delta
        guard length + delta == text.length, oldEnd >= range.location, oldEnd <= length,
              NSMaxRange(range) <= text.length, !(range.location == 0 && oldEnd == length) else {
            self = LineIndex(text as String)
            return
        }
        let lower = blockIndex { $0.base <= range.location }
        let upper = blockIndex { $0.base <= oldEnd }
        let first = blocks[lower], last = blocks[upper]
        let startRow = row(at: range.location), endRow = row(at: oldEnd)
        let inserted = text.substring(with: range)
        let breaks = inserted.utf16.enumerated().compactMap { i, unit in unit == 10 ? range.location + i + 1 : nil }
        let rowDelta = breaks.count - (endRow - startRow)
        length = text.length
        if delta == 0 && breaks.isEmpty && rowDelta == 0 { return }

        var positions = first.offsets.prefix(startRow - first.row + 1).map { first.base + $0 }
        positions.append(contentsOf: breaks)
        positions.append(contentsOf: last.offsets.dropFirst(endRow - last.row + 1).map { last.base + $0 + delta })
        let blockCount = (positions.count + Self.capacity - 1) / Self.capacity
        let width = (positions.count + blockCount - 1) / blockCount
        var replacement = [Block]()
        for i in stride(from: 0, to: positions.count, by: width) {
            let base = positions[i]
            let offsets = positions[i..<min(i + width, positions.count)].map { $0 - base }
            replacement.append(Block(row: first.row + i, base: base, offsets: offsets))
        }
        blocks.replaceSubrange(lower...upper, with: replacement)
        count += rowDelta
        for index in (lower + replacement.count)..<blocks.count {
            blocks[index].base += delta
            blocks[index].row += rowDelta
        }
    }
}
