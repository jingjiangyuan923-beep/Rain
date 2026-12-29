import AppCore
import Foundation
import RainKit

@MainActor
final class Entry: NSObject {
    let url: URL
    let folder: Bool
    let depth: Int
    var children: [Entry] = []
    var watch: FileWatch?
    var generation = 0
    var pendingReveal: (name: String, expand: Bool)?

    init(_ url: URL, _ folder: Bool, depth: Int = -1) {
        self.url = url
        self.folder = folder
        self.depth = depth
    }

    func clearWatchesRecursively() {
        generation += 1
        watch = nil
        for child in children { child.clearWatchesRecursively() }
    }
}

/// Manages directory scanning, child diffing, and per-directory kqueue watches off the UI layer.
@MainActor
final class DirectoryTreeModel {
    private nonisolated static let resourceKeys: [URLResourceKey] = [.isDirectoryKey, .isSymbolicLinkKey]
    private nonisolated static let resourceKeySet: Set<URLResourceKey> = Set(resourceKeys)

    private let reader = DispatchQueue(label: "rain.explorer", qos: .userInitiated)
    private(set) var root: Entry?
    private(set) var rootUnreadable = false

    var onGitFolderDetected: (URL) -> Void = { _ in }
    var onRootStateChanged: () -> Void = {}
    var onEntryLoaded: (_ entry: Entry, _ changed: Bool) -> Void = { _, _ in }

    func reset(to url: URL) {
        root?.clearWatchesRecursively()
        rootUnreadable = false
        let entry = Entry(url.resolvingSymlinksInPath(), true)
        root = entry
        load(entry)
    }

    func clearAllWatches() {
        root?.clearWatchesRecursively()
    }

    func load(_ entry: Entry) {
        if entry.watch == nil {
            entry.watch = FileWatch(entry.url) { [weak self, weak entry] in
                if let entry { self?.load(entry) }
            }
        }
        entry.generation += 1
        let ticket = entry.generation
        let dirURL = entry.url
        reader.async { [weak self, weak entry] in
            let files = try? FileManager.default.contentsOfDirectory(
                at: dirURL,
                includingPropertiesForKeys: Self.resourceKeys
            )
            let hasGit = files?.contains { $0.lastPathComponent == ".git" } == true
            let items = (files ?? []).compactMap { file -> (URL, Bool)? in
                if ProjectFiles.ignoredNames.contains(file.lastPathComponent) { return nil }
                let attrs = try? file.resourceValues(forKeys: Self.resourceKeySet)
                let folder = attrs?.isDirectory == true && attrs?.isSymbolicLink != true
                // Preserve the root's path spelling (FileManager may expand /var to /private/var).
                return (dirURL.appendingPathComponent(file.lastPathComponent, isDirectory: folder), folder)
            }.sorted {
                if $0.1 != $1.1 { return $0.1 }
                return $0.0.lastPathComponent.localizedStandardCompare($1.0.lastPathComponent) == .orderedAscending
            }
            DispatchQueue.main.async { [weak self, weak entry] in
                guard let self, let entry, ticket == entry.generation else { return }
                if hasGit { self.onGitFolderDetected(entry.url) }
                if entry === self.root {
                    self.rootUnreadable = files == nil
                    self.onRootStateChanged()
                }
                let unchanged = items.count == entry.children.count
                    && zip(items, entry.children).allSatisfy { next, old in
                        next.0 == old.url && next.1 == old.folder
                    }
                if unchanged {
                    self.onEntryLoaded(entry, false)
                    return
                }
                var existing = Dictionary(uniqueKeysWithValues: entry.children.map { ($0.url, $0) })
                entry.children = items.map { url, isFolder in
                    if let cached = existing[url], cached.folder == isFolder {
                        existing.removeValue(forKey: url)
                        return cached
                    }
                    return Entry(url, isFolder, depth: entry.depth + 1)
                }
                for removed in existing.values { removed.clearWatchesRecursively() }
                self.onEntryLoaded(entry, true)
            }
        }
    }
}
