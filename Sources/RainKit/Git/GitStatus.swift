import Foundation

/// The parsed status of one repository, keyed by absolute path.
///
/// Folders carry the "strongest" change among their descendants (conflicts first), so the
/// tree can badge collapsed folders. Ignored directories are stored once and inherited by
/// everything below them.
package struct GitStatus: Equatable, Sendable {
    package var branch = ""
    /// Number of changed files (folders excluded).
    package var count = 0
    package private(set) var changes: [String: GitChange] = [:]
    private var ignored = Set<String>()
    // A histogram lets one file change update just its ancestors, even if
    // those folders still contain other modified or conflicted files.
    private var folders: [String: [GitChange: Int]] = [:]

    package init() {}

    /// Folders, renames and copies cannot be refreshed path by path.
    func requiresFullScan(at path: String) -> Bool {
        guard folders[path] == nil else { return true }
        return changes[path]?.involvesTwoPaths == true
    }

    private mutating func setFile(_ path: String, to new: GitChange?, root: String) {
        let old = changes[path]
        guard new != old else { return }
        changes[path] = new
        count += (new == nil ? 0 : 1) - (old == nil ? 0 : 1)
        var ancestor = path[...]
        while let slash = ancestor.lastIndex(of: "/") {
            ancestor = ancestor[..<slash]
            let key = String(ancestor)
            if let old {
                folders[key]?[old, default: 0] -= 1
                if folders[key]?[old] == 0 { folders[key]?[old] = nil }
            }
            if let new { folders[key, default: [:]][new, default: 0] += 1 }
            if folders[key]?.isEmpty == true { folders[key] = nil }
            if changes[key] == nil || new?.badge == "!" {
                changes[key] = new
            } else if changes[key] == old, let old, folders[key]?[old] == nil {
                changes[key] = folders[key]?.keys.first(where: { $0.badge == "!" }) ?? folders[key]?.keys.first
            }
            if key == root { break }
        }
    }

    /// Applies a status read for `paths` only. Returns true when any visible change differs.
    package mutating func merge(_ delta: GitStatus, paths: [String], root: URL) -> Bool {
        var changed = false
        for path in paths {
            let was = change(at: path)
            if delta.ignored.contains(path) { ignored.insert(path) } else { ignored.remove(path) }
            setFile(path, to: delta.changes[path], root: root.path)
            if was != change(at: path) { changed = true }
        }
        return changed
    }

    package func change(at path: String) -> GitChange? {
        if let change = changes[path] { return change }
        guard !ignored.isEmpty else { return nil }
        // Git reports an ignored directory once, even when its children are expanded.
        var part = path[...]
        while !part.isEmpty {
            if ignored.contains(String(part)) { return .ignored }
            guard let slash = part.lastIndex(of: "/") else { break }
            part = part[..<slash]
        }
        return nil
    }

    /// Parses porcelain v1 `-z` output, which uses repository-relative paths and lists the
    /// destination first for renames.
    package init(data: Data, root: URL) {
        var records = data.split(separator: 0).makeIterator()
        while let record = records.next() {
            guard record.count > 3 else { continue }
            let code = String(decoding: record.prefix(2), as: UTF8.self)
            let value = String(decoding: record.dropFirst(3), as: UTF8.self)
            if code == "##" {
                branch = Self.branchName(fromHeader: value)
                continue
            }
            let change = GitChange(code: code)
            if change.involvesTwoPaths { _ = records.next() }
            if change.isIgnored {
                ignored.insert(root.appendingPathComponent(value, isDirectory: false).path)
                continue
            }
            setFile(root.path + "/" + value, to: change, root: root.path)
        }
    }

    static func branchName(fromHeader header: String) -> String {
        var branch = header.components(separatedBy: "...")[0]
        for prefix in ["No commits yet on ", "Initial commit on "] where branch.hasPrefix(prefix) {
            branch.removeFirst(prefix.count)
        }
        if branch.hasPrefix("HEAD (") { branch = "HEAD" }
        return branch
    }

    /// Runs `git status` for the whole repository or for `paths` only. Blocks the calling
    /// thread for at most `GitCommand.statusTimeout`; returns nil on failure or timeout.
    package static func read(
        at root: URL,
        paths: [String] = [],
        runner: (URL, [String]) -> GitCommand.Result = { GitCommand.status(at: $0, paths: $1) }
    ) -> GitStatus? {
        guard case .output(let data) = runner(root, paths) else { return nil }
        return GitStatus(data: data, root: root)
    }
}
