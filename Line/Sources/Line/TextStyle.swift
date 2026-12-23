import AppKit

extension NSColor {
    convenience init(rgb: Int) {
        self.init(srgbRed: CGFloat((rgb >> 16) & 255) / 255,
                  green: CGFloat((rgb >> 8) & 255) / 255,
                  blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }

    var rgb: Int? {
        guard let c = usingColorSpace(.sRGB) else { return nil }
        func byte(_ value: CGFloat) -> Int { Int((min(1, max(0, value)) * 255).rounded()) }
        return byte(c.redComponent) << 16 | byte(c.greenComponent) << 8 | byte(c.blueComponent)
    }

    static let canvas = NSColor(rgb: 0x22262E)
    static let mintAccent = NSColor(rgb: 0x71DEC6)
}

struct TextStyle: Equatable {
    static let sizes = 10...36
    static let defaultSize = 17
    static let defaultRGB = 0xE1E6EE
    var size: Int {
        didSet { size = min(Self.sizes.upperBound, max(Self.sizes.lowerBound, size)) }
    }
    var rgb: Int
    var color: NSColor { NSColor(rgb: rgb) }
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
