import Foundation

/// Tracks every repository relevant to a project window.
///
/// A folder such as ~/workspace can contain several independent repositories, and files
/// opened from outside the project bring their own. Repositories are discovered lazily
/// and released once neither the project nor an open document needs them.
@MainActor
package final class GitTracker {
    package var changed: () -> Void = {}
    private var repositories = [String: GitRepository]()
    private var generation = 0

    package init() {}

    /// Drops every repository and invalidates discoveries still in flight.
    package func reset() {
        generation += 1
        repositories.removeAll()
    }

    /// The nearest ancestor (or `directory` itself) that contains `.git`.
    package nonisolated static func repositoryRoot(from directory: URL) -> URL? {
        var dir = directory.resolvingSymlinksInPath()
        while !FileManager.default.fileExists(atPath: dir.appendingPathComponent(".git").path) {
            guard dir.path != "/" else { return nil }
            dir.deleteLastPathComponent()
        }
        return dir
    }

    /// Starts tracking the repository containing `directory`, if any. The file system walk
    /// runs off the main actor.
    package func discover(from directory: URL) {
        let ticket = generation
        Task { [weak self] in
            guard let found = await Self.locateRepository(from: directory) else { return }
            guard let self, generation == ticket, repositories[found.root.path] == nil else { return }
            repositories[found.root.path] = GitRepository(root: found.root, watching: found.watched) { [weak self] in
                self?.changed()
            }
        }
    }

    private struct Location: Sendable {
        let root: URL
        let watched: [String]
    }

    @concurrent
    private static func locateRepository(from directory: URL) async -> Location? {
        guard let root = repositoryRoot(from: directory) else { return nil }
        var watched = [root.path]
        // Linked worktrees have a small pointer file instead of a .git directory.
        let marker = root.appendingPathComponent(".git")
        if let attrs = try? marker.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
           attrs.isRegularFile == true, let size = attrs.fileSize, size <= 4096,
           let text = try? String(contentsOf: marker, encoding: .utf8), text.hasPrefix("gitdir: ") {
            let target = text.dropFirst(8).trimmingCharacters(in: .newlines)
            watched.append(URL(fileURLWithPath: target, relativeTo: root).standardizedFileURL.path)
        }
        return Location(root: root, watched: watched)
    }

    package func refresh() { repositories.values.forEach { $0.refresh() } }

    /// Releases repositories that neither the project nor any open document uses.
    package func release(keepingProject project: URL?, documents: [URL]) {
        let projectPath = project?.resolvingSymlinksInPath().path
        let documentPaths = documents.map { $0.resolvingSymlinksInPath().path }
        let unused = Self.unusedRoots(Array(repositories.keys), project: projectPath, documents: documentPaths)
        for root in unused { repositories.removeValue(forKey: root) }
    }

    /// A repository is used when it contains the project, lies inside it, or contains an
    /// open document. All paths must be resolved the same way (symlinks resolved).
    package nonisolated static func unusedRoots(_ roots: [String], project: String?, documents: [String]) -> [String] {
        func contains(_ ancestor: String, _ path: String) -> Bool {
            path == ancestor || path.hasPrefix(ancestor.hasSuffix("/") ? ancestor : ancestor + "/")
        }
        return roots.filter { root in
            if let project, contains(root, project) || contains(project, root) { return false }
            return !documents.contains { contains(root, $0) }
        }.sorted()
    }

    /// The status of the innermost repository containing `url`.
    package func status(for url: URL) -> GitStatus? {
        let path = url.path
        return repositories.values.lazy.filter { path == $0.root.path || path.hasPrefix($0.root.path + "/") }
            .max { $0.root.path.count < $1.root.path.count }?.status
    }

    package func change(for url: URL) -> GitChange? { status(for: url)?.change(at: url.path) }

    /// Current statuses keyed by repository root, for background work such as project search.
    package var snapshot: [String: GitStatus] {
        repositories.compactMapValues(\.status)
    }
}
