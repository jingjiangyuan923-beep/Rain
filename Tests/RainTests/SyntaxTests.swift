@testable import Rain
import Foundation
import Testing

@Test func syntaxLanguageSelection() {
    let examples: [(String, Grammar)] = [
        ("swift", .swift), ("py", .python), ("js", .javascript), ("jsx", .javascript),
        ("ts", .typescript), ("tsx", .tsx), ("c", .c), ("cpp", .cpp), ("go", .go),
        ("rs", .rust), ("sh", .bash), ("json", .json)
    ]
    for (ext, expected) in examples {
        #expect(Grammar(file: URL(fileURLWithPath: "/syntax." + ext, isDirectory: false)) == expected)
    }
    for ext in ["txt", "yaml", "css", "unknown"] {
        #expect(Grammar(file: URL(fileURLWithPath: "/syntax." + ext, isDirectory: false)) == nil)
    }
}
