import AppCore
import AppKit

extension NSColor {
    static let canvas = NSColor.terminalBackground
    static let mintAccent = NSColor(0x71DEC6)
}

struct TextStyle: Equatable {
    static let sizes = 10...36
    static let defaultSize = 17
    static let defaultRGB = 0xE1E6EE
    var size: Int {
        didSet { size = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, size)) }
    }
    var rgb: Int
    var color: NSColor { NSColor(rgb) }
    var font: NSFont { .monospacedSystemFont(ofSize: CGFloat(size), weight: .regular) }

    init(defaults: UserDefaults = .standard) {
        let saved = defaults.integer(forKey: "textSize")
        size = Self.sizes.contains(saved) ? saved : Self.defaultSize
        rgb = defaults.object(forKey: "textRGB") as? Int ?? Self.defaultRGB
    }

    func save(to defaults: UserDefaults = .standard) {
        defaults.set(size, forKey: "textSize")
        defaults.set(rgb, forKey: "textRGB")
    }
}
