import Foundation

/// A terminal tab's display name: the user's custom name, or the foreground program followed by
/// the tab number ("zsh 2", "vim 2").
package struct TerminalName: Equatable, Sendable {
    package var program: String
    package let number: Int
    package private(set) var custom: String?

    package init(program: String, number: Int) {
        self.program = program
        self.number = number
    }

    package var display: String { custom ?? "\(program) \(number)" }

    /// Surrounding whitespace is trimmed; a blank name restores the automatic one.
    package mutating func rename(to value: String) {
        let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
        custom = trimmed.isEmpty ? nil : trimmed
    }
}
