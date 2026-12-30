import Foundation

/// Maps URLs under a moved or renamed folder to their new location, comparing path components
/// so `/a/bc` is never treated as inside `/a/b`.
package enum PathRelocation {
    /// Whether `url` is the folder at `prefix` or lies inside it.
    package static func contains(_ url: URL, prefix: [String]) -> Bool {
        url.pathComponents.starts(with: prefix)
    }

    /// `url` at the same relative place under `destination`; `nil` when the item was removed
    /// (no destination) or `url` is outside `prefix`.
    package static func relocated(_ url: URL, from prefix: [String], to destination: URL?) -> URL? {
        guard let destination, contains(url, prefix: prefix) else { return nil }
        return url.pathComponents.dropFirst(prefix.count).reduce(destination) {
            $0.appendingPathComponent($1)
        }
    }
}
