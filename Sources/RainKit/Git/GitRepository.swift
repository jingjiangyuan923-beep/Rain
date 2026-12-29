import CoreServices
import Foundation

/// Refresh scope chosen for a batch of file-system events in a repository.
package enum GitEventRefresh: Equatable, Sendable {
    case none
    case incremental(Set<String>)
    case full
}

/// Watches one repository with a file-level FSEvents stream and keeps its status current.
///
/// Ordinary file events refresh just those paths; changes to `.git`, `.gitignore`, folders
/// or more than a handful of files trigger a full refresh. Only one `git status` runs at a
/// time per repository, and events arriving meanwhile are coalesced into the next run.
@MainActor
package final class GitRepository {
    /// Events are batched briefly so a save that touches several files runs Git once.
    package static let refreshDelay: TimeInterval = 0.12
    package static let eventLatency: CFTimeInterval = 0.35
    /// Beyond this many changed paths a full refresh is cheaper than a pathspec list.
    package static let maximumIncrementalPaths = 64

    let root: URL
    private(set) var status: GitStatus?
    private let changed: () -> Void
    // Created and invalidated on the main actor; deinit only releases it.
    nonisolated(unsafe) private var stream: FSEventStreamRef?
    private var pending: DispatchWorkItem?
    private var running = false
    private var pendingPaths = Set<String>()
    private var needsFull = false

    init(root: URL, watching paths: [String], changed: @escaping () -> Void) {
        self.root = root
        self.changed = changed
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagFileEvents)
        stream = FSEventStreamCreate(nil, { _, info, count, eventPaths, eventFlags, _ in
            guard let info, count > 0 else { return }
            // The stream is scheduled on the main queue below.
            MainActor.assumeIsolated {
                let repo = Unmanaged<GitRepository>.fromOpaque(info).takeUnretainedValue()
                guard let paths = Unmanaged<CFArray>.fromOpaque(eventPaths).takeUnretainedValue() as? [String],
                      paths.count == count else {
                    repo.refresh()
                    return
                }
                repo.handleEvents(paths, flags: Array(UnsafeBufferPointer(start: eventFlags, count: count)))
            }
        }, &context, paths as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), Self.eventLatency, flags)
        if let stream {
            FSEventStreamSetDispatchQueue(stream, .main)
            FSEventStreamStart(stream)
        }
        refresh()
    }

    // A queued refresh holds only a weak reference, so it lapses with the repository.
    deinit {
        if let stream {
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
        }
    }

    /// Classifies raw FSEvents absolute paths and flags into an incremental path set, a full
    /// rescan, or a no-op (when only lock/object/ignored files were touched).
    package nonisolated static func classifyEvents(
        paths: [String],
        flags: [FSEventStreamEventFlags],
        rootPath: String,
        status: GitStatus?
    ) -> GitEventRefresh {
        guard let status, paths.count == flags.count, paths.count <= 128 else { return .full }
        let rescan = FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs |
            kFSEventStreamEventFlagUserDropped | kFSEventStreamEventFlagKernelDropped |
            kFSEventStreamEventFlagRootChanged)
        let folder = FSEventStreamEventFlags(kFSEventStreamEventFlagItemIsDir)
        let prefix = rootPath.hasSuffix("/") ? rootPath : rootPath + "/"
        var touched = Set<String>()
        for (raw, flag) in zip(paths, flags) {
            if flag & rescan != 0 { return .full }
            var path = raw
            if !path.hasPrefix(prefix) && path.hasPrefix("/private" + prefix) { path.removeFirst(8) }
            guard path.hasPrefix(prefix) else { return .full } // linked worktree metadata
            let name = String(path.dropFirst(prefix.count))
            if name == ".git/index.lock" || name.hasPrefix(".git/objects/") { continue }
            if name == ".git" || name.hasPrefix(".git/") || name.hasSuffix("/.git") ||
                name == ".gitignore" || name.hasSuffix("/.gitignore") || name.isEmpty {
                return .full
            }
            if status.change(at: path)?.isIgnored == true { continue }
            if flag & folder != 0 { return .full }
            touched.insert(name)
        }
        return touched.isEmpty ? .none : .incremental(touched)
    }

    // FSEvents reports absolute file names. Use literal Git pathspecs so
    // metacharacters in a filename cannot expand the refresh to other files.
    private func handleEvents(_ paths: [String], flags: [FSEventStreamEventFlags]) {
        switch Self.classifyEvents(paths: paths, flags: flags, rootPath: root.path, status: status) {
        case .none:
            break
        case .incremental(let touched):
            refresh(paths: touched)
        case .full:
            refresh()
        }
    }

    /// Queues a refresh of `paths` (repository-relative), or of everything when nil.
    func refresh(paths: Set<String>? = nil) {
        if let paths { pendingPaths.formUnion(paths) } else { needsFull = true }
        if pendingPaths.count > Self.maximumIncrementalPaths { needsFull = true }
        if needsFull { pendingPaths.removeAll() }
        guard !running, pending == nil else { return }
        let job = DispatchWorkItem { [weak self] in
            MainActor.assumeIsolated { self?.startRefresh() }
        }
        pending = job
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.refreshDelay, execute: job)
    }

    private func startRefresh() {
        pending = nil
        running = true
        let paths = needsFull || status == nil ? [] : Array(pendingPaths)
        needsFull = false
        pendingPaths.removeAll()
        let root = root
        Task { [weak self] in
            let result = await Self.readStatus(at: root, paths: paths)
            self?.finishRefresh(result, paths: paths)
        }
    }

    @concurrent
    private static func readStatus(at root: URL, paths: [String]) async -> GitCommand.Result {
        GitCommand.status(at: root, paths: paths)
    }

    private func finishRefresh(_ result: GitCommand.Result, paths: [String]) {
        running = false
        let next: GitStatus?
        switch result {
        case .output(let data):
            next = GitStatus(data: data, root: root)
        case .failed:
            next = nil
        case .timedOut:
            // Keep the last known badges. The next file event retries with a full scan,
            // instead of immediately spawning another process that may hang the same way.
            needsFull = true
            return
        }
        if paths.isEmpty {
            if status != next {
                status = next
                changed()
            }
        } else if let next, next.branch == status?.branch {
            let absolute = paths.map { root.path + "/" + $0 }
            if absolute.contains(where: { status?.requiresFullScan(at: $0) == true || next.requiresFullScan(at: $0) }) {
                needsFull = true
            } else if status?.merge(next, paths: absolute, root: root) == true {
                changed()
            }
        } else {
            needsFull = true
        }
        if needsFull || !pendingPaths.isEmpty { refresh(paths: needsFull ? nil : []) }
    }
}
