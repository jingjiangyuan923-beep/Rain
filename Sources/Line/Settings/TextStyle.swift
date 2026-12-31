import AppCore
import AppKit

struct TextStyle: Equatable, Sendable {
    static let sizes = 10...36
    static let defaultSize = 17
    static let defaultRGB = 0xE1E6EE
    var size: Int {
        didSet { size = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, size)) }
    }
    var rgb: Int
    var color: NSColor { NSColor(rgb) }
    var font: NSFont { .monospacedSystemFont(ofSize: CGFloat(size), weight: .regular) }

    init(size: Int = Self.defaultSize, rgb: Int = Self.defaultRGB) {
        self.size = Self.sizes.contains(size) ? size : Self.defaultSize
        self.rgb = rgb
    }
}
