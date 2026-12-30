@testable import AppCore
import AppKit
import SwiftTerm
import Testing

@Suite struct TerminalPaletteTests {
    private func luminance(_ hex: Int) -> Double {
        func channel(_ shift: Int) -> Double {
            let c = Double((hex >> shift) & 0xff) / 255
            return c <= 0.03928 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    @Test func providesSixteenColorsWithFullRangeChannels() {
        #expect(TerminalPalette.ansi.count == 16)
        let colors = TerminalPalette.swiftTermColors
        #expect(colors.count == 16)
        #expect(colors[1].red == 0xf0 * 257)
        #expect(colors[1].green == 0x80 * 257)
        #expect(colors[1].blue == 0x88 * 257)
        #expect(colors[15].red == 0xf4 * 257)
    }

    @Test func brightBlackIsReadableOnTerminalBackground() throws {
        let background = try #require(NSColor.terminalBackground.rgb)
        let (a, b) = (luminance(TerminalPalette.ansi[8]), luminance(background))
        #expect((max(a, b) + 0.05) / (min(a, b) + 0.05) >= 4.5)
    }
}
