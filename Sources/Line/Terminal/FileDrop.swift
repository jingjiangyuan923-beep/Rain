import AppKit

enum FileDrop {
    private static let plain = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "/-._+@%:,="))

    @MainActor
    static func shellText(from pasteboard: NSPasteboard) -> String? {
        guard let urls = pasteboard.readObjects(forClasses: [NSURL.self],
            options: [.urlReadingFileURLsOnly: true]) as? [URL], !urls.isEmpty else { return nil }

        var arguments: [String] = []
        for url in urls {
            let path = url.path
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
