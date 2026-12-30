import AppKit

package extension NSColor {
    convenience init(_ hex: Int) {
        self.init(srgbRed: CGFloat((hex >> 16) & 255) / 255,
                  green: CGFloat((hex >> 8) & 255) / 255,
                  blue: CGFloat(hex & 255) / 255, alpha: 1)
    }

    var rgb: Int? {
        guard let c = usingColorSpace(.sRGB) else { return nil }
        func byte(_ value: CGFloat) -> Int { Int((min(1, max(0, value)) * 255).rounded()) }
        return byte(c.redComponent) << 16 | byte(c.greenComponent) << 8 | byte(c.blueComponent)
    }

    static let terminalBackground = NSColor(0x22262e)
    static let terminalForeground = NSColor(0xe1e6ee)
    static let terminalAccent = NSColor(0x71dec6)
    /// Same as the editor text selection so both surfaces read alike (Rio `TERMINAL_SELECTION`).
    static let terminalSelection = NSColor(0x344b67)
    static let panelDivider = NSColor(0x3b424f)
    static let panelBackground = NSColor(0x262b34)
}
