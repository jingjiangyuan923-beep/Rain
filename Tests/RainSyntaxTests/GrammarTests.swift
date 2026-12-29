import Foundation
import RainSyntax
import Testing

@Suite struct GrammarTests {
    @Test func mapsExtensionsAndShellProfilesToGrammars() {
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
        #expect(Grammar(file: URL(fileURLWithPath: "/Users/test/.zshrc", isDirectory: false)) == .bash)
    }

    @Test func allGrammarsDeclareQueriesAndLanguage() {
        for grammar in Grammar.allCases {
            #expect(!grammar.queries.isEmpty)
            _ = grammar.language
        }
    }
}
