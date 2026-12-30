import SwiftTerm

/// ANSI 0-15 shared with Rio (`windows/src/core/theme.rs` `colors::ANSI16`).
/// Bright black is tuned to at least 4.5:1 against `NSColor.terminalBackground`.
package enum TerminalPalette {
    package static let ansi: [Int] = [
        0x242830, 0xf08088, 0x87ce91, 0xe9bd78, 0x79baff, 0xc79af4, 0x70d0d9, 0xdce0e5,
        0x838d9d, 0xff949b, 0x9ee0a7, 0xf4cf8e, 0x97cbff, 0xd9b3ff, 0x8be4ec, 0xf4f6f9
    ]

    /// SwiftTerm colors use 16-bit channels.
    package static var swiftTermColors: [SwiftTerm.Color] {
        ansi.map { hex in
            func channel(_ shift: Int) -> UInt16 { UInt16((hex >> shift) & 0xff) * 257 }
            return SwiftTerm.Color(red: channel(16), green: channel(8), blue: channel(0))
        }
    }
}
