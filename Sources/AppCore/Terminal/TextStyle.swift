import AppKit

package extension NSColor {
    static let canvas = NSColor.terminalBackground
    static let mintAccent = NSColor(0x71DEC6)
}

package struct TextStyle: Equatable, Sendable {
    package static let sizes = 10...36
    package static let defaultSize = 17
    package static let defaultRGB = 0xE1E6EE
    package var size: Int {
        didSet { size = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, size)) }
    }
    package var rgb: Int
    package var color: NSColor { NSColor(rgb) }
    package var font: NSFont { .monospacedSystemFont(ofSize: CGFloat(size), weight: .regular) }

    package init(size: Int = Self.defaultSize, rgb: Int = Self.defaultRGB) {
        self.size = Self.sizes.contains(size) ? size : Self.defaultSize
        self.rgb = rgb
    }
}
