import Foundation

package enum TextLimits {
    package static let preview = 4 * 1024 * 1024
}

package func readUTF8File(_ url: URL, limit: Int? = TextLimits.preview) throws -> String {
    let attrs = try url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
    guard attrs.isRegularFile == true else { throw CocoaError(.fileReadUnknown) }
    if let limit {
        guard let size = attrs.fileSize, size <= limit else { throw CocoaError(.fileReadTooLarge) }
    }
    let data = try Data(contentsOf: url)
    if let limit, data.count > limit { throw CocoaError(.fileReadTooLarge) }
    guard !data.contains(0), let text = String(data: data, encoding: .utf8) else {
        throw CocoaError(.fileReadInapplicableStringEncoding)
    }
    return text
}

package extension Bundle {
    func script(_ name: String, in directory: String) throws -> String {
        guard let url = url(forResource: name, withExtension: "js", subdirectory: directory) else {
            throw CocoaError(.fileNoSuchFile)
        }
        return try String(contentsOf: url, encoding: .utf8)
    }
}
