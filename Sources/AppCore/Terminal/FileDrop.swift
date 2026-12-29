import AppKit

/// Converts dropped file URLs or paths into POSIX-quoted shell arguments, rejecting control bytes.
package enum FileDrop {
    private static let plain = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "/-._+@%:,="))

    @MainActor
    package static func shellText(from pasteboard: NSPasteboard) -> String? {
        guard let urls = pasteboard.readObjects(forClasses: [NSURL.self],
            options: [.urlReadingFileURLsOnly: true]) as? [URL] else { return nil }
        return shellText(paths: urls.map(\.path))
    }

    package static func shellText(paths: [String]) -> String? {
        guard !paths.isEmpty else { return nil }
        var arguments: [String] = []
        for path in paths {
            // A control byte can submit the command or trigger a terminal shortcut.
            guard path.hasPrefix("/"),
                  !path.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
            else { return nil }
            if path.unicodeScalars.allSatisfy(plain.contains) {
                arguments.append(path)
            } else {
                let escaped = path.replacingOccurrences(of: "'", with: "'\\''", options: .literal)
                arguments.append("'\(escaped)'")
            }
        }
        return arguments.joined(separator: " ")
    }
}
