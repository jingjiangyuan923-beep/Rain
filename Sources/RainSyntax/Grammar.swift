import Foundation
import TreeSitter
import TreeSitterBash
import TreeSitterC
import TreeSitterCPP
import TreeSitterGo
import TreeSitterJavaScript
import TreeSitterJSON
import TreeSitterPython
import TreeSitterRust
import TreeSitterSwift
import TreeSitterTSX
import TreeSitterTypeScript

/// Supported Tree-sitter grammars and their file-extension / highlight-query mappings.
package enum Grammar: String, CaseIterable, Sendable {
    case swift, python, javascript, typescript, tsx, c, cpp, go, rust, bash, json

    package init?(file: URL) {
        switch file.pathExtension.lowercased() {
        case "swift": self = .swift
        case "py", "pyw", "pyi": self = .python
        case "js", "jsx", "mjs", "cjs": self = .javascript
        case "ts", "mts", "cts": self = .typescript
        case "tsx": self = .tsx
        case "c": self = .c
        case "cpp", "cc", "cxx", "h", "hpp", "hh", "hxx": self = .cpp
        case "go": self = .go
        case "rs": self = .rust
        case "bash", "sh", "zsh": self = .bash
        case "json", "jsonc", "jsonl": self = .json
        default:
            guard [".bashrc", ".bash_profile", ".zshrc", ".zprofile"].contains(file.lastPathComponent) else { return nil }
            self = .bash
        }
    }

    package var language: OpaquePointer {
        switch self {
        case .swift: tree_sitter_swift()
        case .python: tree_sitter_python()
        case .javascript: tree_sitter_javascript()
        case .typescript: tree_sitter_typescript()
        case .tsx: tree_sitter_tsx()
        case .c: tree_sitter_c()
        case .cpp: tree_sitter_cpp()
        case .go: tree_sitter_go()
        case .rust: tree_sitter_rust()
        case .bash: tree_sitter_bash()
        case .json: tree_sitter_json()
        }
    }

    package var queries: [String] {
        switch self {
        case .javascript: ["javascript", "jsx"]
        case .typescript: ["javascript", "typescript"]
        case .tsx: ["javascript", "typescript", "jsx"]
        case .cpp: ["c", "cpp"]
        default: [rawValue]
        }
    }
}
