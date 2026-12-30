import Foundation

/// `PATH` handed to login shells. Apps launched from Finder inherit a minimal `PATH`, so the
/// Homebrew locations are appended when missing; existing order and entries are kept.
package enum ShellPath {
    package static let fallback = "/usr/bin:/bin:/usr/sbin:/sbin"
    package static let extras = ["/opt/homebrew/bin", "/usr/local/bin"]

    package static func merged(_ existing: String?) -> String {
        var entries = (existing ?? fallback).split(separator: ":").map(String.init)
        for extra in extras where !entries.contains(extra) {
            entries.append(extra)
        }
        return entries.joined(separator: ":")
    }
}
