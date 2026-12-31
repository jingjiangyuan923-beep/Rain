import AppKit

@MainActor
package protocol TerminalPathOpening: AnyObject {
    func openTerminalPath(_ path: TerminalPath)
}

package enum TerminalPath: Equatable {
    case document(URL)
    case directory(URL)

    package init?(_ url: URL) {
        guard url.isFileURL, ["", "localhost"].contains(url.host ?? "") else { return nil }
        self = url.hasDirectoryPath ? .directory(url) : .document(url)
    }
}

package enum LocalPath {
    package static func resolve(
        _ input: String,
        directory: String,
        exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }
    ) -> URL? {
        var text = input.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, text.utf8.count <= 4096,
              text.rangeOfCharacter(from: .controlCharacters) == nil else { return nil }
        if text.count >= 2, let first = text.first, "'\"\u{60}".contains(first), text.last == first {
            text = String(text.dropFirst().dropLast())
        }
        if text.hasPrefix("file:") {
            guard let file = URL(string: text), file.isFileURL,
                  ["", "localhost"].contains(file.host ?? ""),
                  file.path.hasPrefix("/"), file.path.rangeOfCharacter(from: .controlCharacters) == nil else { return nil }
            text = file.path
        } else {
            guard !text.contains("://") else { return nil }
            text = text.replacingOccurrences(of: "\\ ", with: " ")
                .replacingOccurrences(of: "'\\''", with: "'")
        }
        guard !text.isEmpty else { return nil }
        let base = URL(fileURLWithPath: directory, isDirectory: true)
        func existing(_ path: String) -> URL? {
            guard !path.isEmpty else { return nil }
            let expanded = path.hasPrefix("~/") ? NSHomeDirectory() + path.dropFirst() : path
            let url = URL(fileURLWithPath: expanded, relativeTo: base).standardizedFileURL
            return exists(url.path) ? url : nil
        }
        if let exact = existing(text) { return exact }
        let cleaned = text.replacingOccurrences(of: #"(?::\d+){0,2}[:.,;，。；：!?）\]}>]*$"#,
                                                with: "", options: .regularExpression)
        return cleaned == text ? nil : existing(cleaned)
    }

    // Match the clicked token, keeping quoted names and escaped spaces intact.
    private static let tokens = try? NSRegularExpression(
        pattern: #""[^"]+"|'[^']+'|\x60[^\x60]+\x60|(?:\\ |[^\s"'<>()\[\]\x60])+"#)

    static func find(
        in line: String,
        offset: Int,
        directory: String,
        exists: (String) -> Bool = { FileManager.default.fileExists(atPath: $0) }
    ) -> URL? {
        guard let tokens, offset >= 0, offset < line.utf16.count else { return nil }
        let range = NSRange(location: 0, length: line.utf16.count)
        let string = line as NSString
        let matches = tokens.matches(in: line, range: range)
        guard let index = matches.firstIndex(where: { NSLocationInRange(offset, $0.range) }) else { return nil }
        let token = string.substring(with: matches[index].range)
        if token.contains("://") && !token.hasPrefix("file:") { return nil }
        if token != ".", token != "..", token.contains("/") || token.contains("."),
           let url = resolve(token, directory: directory, exists: exists) { return url }
        // Unquoted paths printed by shell tools can also contain spaces.
        for start in stride(from: index, through: max(0, index - 6), by: -1) {
            let first = string.substring(with: matches[start].range)
            guard first.contains("/") else { continue }
            for end in index...min(index + 6, matches.count - 1) where start < end {
                let span = NSUnionRange(matches[start].range, matches[end].range)
                if let url = resolve(string.substring(with: span), directory: directory, exists: exists) { return url }
            }
        }
        return nil
    }

    @MainActor
    package static func copy(_ url: URL, to board: NSPasteboard = .general) {
        board.clearContents()
        board.setString(url.path, forType: .string)
    }
}
