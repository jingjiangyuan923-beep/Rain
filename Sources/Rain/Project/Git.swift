import AppCore
import AppKit
import CoreServices

struct GitChange: Hashable {
    let code: String
    var isIgnored: Bool { code == "!!" }

    var badge: String {
        switch code {
        case "!!": return ""
        case "??": return "?"
        case "DD", "AU", "UD", "UA", "DU", "AA", "UU": return "!"
        default: return String(code.last == " " ? code.first! : code.last!)
        }
    }

    var color: NSColor {
        switch badge {
        case "": return .dim
        case "?", "A", "C": return NSColor(0x87ce91)
        case "!", "D": return NSColor(0xff8188)
        case "R": return NSColor(0x82bdff)
        default: return NSColor(0xe9bd78)
        }
    }

    var detail: String {
        if isIgnored { return "已忽略" }
        if badge == "?" { return "未跟踪" }
        if badge == "!" { return "合并冲突" }
        let labels: [Character: String] = ["A": "新增", "M": "修改", "D": "删除", "R": "重命名", "C": "复制", "T": "类型变更"]
        return [labels[code.first!].map { "已暂存 · " + $0 }, labels[code.last!].map { "未暂存 · " + $0 }]
            .compactMap { $0 }.joined(separator: "，")
    }
}

struct GitStatus: Equatable {
    var branch = ""
    var count = 0
    var changes: [String: GitChange] = [:]
    private var ignored = Set<String>()
    // A histogram lets one file change update just its ancestors, even if
    // those folders still contain other modified or conflicted files.
    private var folders: [String: [GitChange: Int]] = [:]

    fileprivate func requiresFullScan(at path: String) -> Bool {
        guard folders[path] == nil else { return true }
        guard let code = changes[path]?.code else { return false }
        return code.contains("R") || code.contains("C")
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

    mutating func merge(_ delta: GitStatus, paths: [String], root: URL) -> Bool {
        var changed = false
        for path in paths {
            let was = change(at: path)
            if delta.ignored.contains(path) { ignored.insert(path) } else { ignored.remove(path) }
            setFile(path, to: delta.changes[path], root: root.path)
            if was != change(at: path) { changed = true }
        }
        return changed
    }

    func change(at path: String) -> GitChange? {
        if let change = changes[path] { return change }
        guard !ignored.isEmpty else { return nil }
        // Git reports an ignored directory once, even when its children are expanded.
        var part = path[...]
        while !part.isEmpty {
            if ignored.contains(String(part)) { return GitChange(code: "!!") }
            guard let slash = part.lastIndex(of: "/") else { break }
            part = part[..<slash]
        }
        return nil
    }

    // Porcelain v1 -z uses repository-relative paths, with the destination first for renames.
    init(data: Data, root: URL) {
        var records = data.split(separator: 0).makeIterator()
        while let record = records.next() {
            guard record.count > 3 else { continue }
            let code = String(decoding: record.prefix(2), as: UTF8.self)
            let value = String(decoding: record.dropFirst(3), as: UTF8.self)
            if code == "##" {
                branch = value.components(separatedBy: "...")[0]
                for prefix in ["No commits yet on ", "Initial commit on "] where branch.hasPrefix(prefix) {
                    branch.removeFirst(prefix.count)
                }
                if branch.hasPrefix("HEAD (") { branch = "HEAD" }
                continue
            }
            if code.contains("R") || code.contains("C") { _ = records.next() }
            let change = GitChange(code: code)
            if change.isIgnored {
                ignored.insert(root.appendingPathComponent(value, isDirectory: false).path)
                continue
            }
            setFile(root.path + "/" + value, to: change, root: root.path)
        }
    }

    static func read(at root: URL, paths: [String] = []) -> GitStatus? {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        process.arguments = ["--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null",
                             "-C", root.path, "status", "--porcelain=v1", "-z", "--branch", "--untracked-files=all",
                             "--ignore-submodules=dirty", "--ignored=matching", "--"] + paths
        process.environment = ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": NSHomeDirectory(),
                               "LC_ALL": "C", "GIT_TERMINAL_PROMPT": "0", "GIT_NO_LAZY_FETCH": "1"]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        let exited = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in exited.signal() }
        do {
            try process.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            exited.wait()
            return process.terminationStatus == 0 ? GitStatus(data: data, root: root) : nil
        } catch { return nil }
    }
}

private final class GitRepository {
    let root: URL
    private(set) var status: GitStatus?
    private let changed: () -> Void
    private var stream: FSEventStreamRef?
    private var pending: DispatchWorkItem?
    private var running = false
    private var pendingPaths = Set<String>()
    private var needsFull = false

    init(root: URL, paths: [String], changed: @escaping () -> Void) {
        self.root = root
        self.changed = changed
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        let streamFlags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes | kFSEventStreamCreateFlagFileEvents)
        stream = FSEventStreamCreate(nil, { _, info, numEvents, eventPaths, eventFlags, _ in
            guard let info, numEvents > 0 else { return }
            let repo = Unmanaged<GitRepository>.fromOpaque(info).takeUnretainedValue()
            guard let paths = Unmanaged<CFArray>.fromOpaque(eventPaths).takeUnretainedValue() as? [String],
                  paths.count == numEvents else {
                repo.refresh()
                return
            }
            repo.events(paths, flags: eventFlags)
        }, &context, paths as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.35, streamFlags)
        if let stream {
            FSEventStreamSetDispatchQueue(stream, .main)
            FSEventStreamStart(stream)
        }
        refresh()
    }

    deinit {
        pending?.cancel()
        if let stream {
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
        }
    }

    // FSEvents reports absolute file names. Use literal Git pathspecs so
    // metacharacters in a filename cannot expand the refresh to other files.
    private func events(_ paths: [String], flags: UnsafePointer<FSEventStreamEventFlags>) {
        guard status != nil, paths.count <= 128 else { refresh(); return }
        let rescan = FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs |
            kFSEventStreamEventFlagUserDropped | kFSEventStreamEventFlagKernelDropped |
            kFSEventStreamEventFlagRootChanged)
        let folder = FSEventStreamEventFlags(kFSEventStreamEventFlagItemIsDir)
        let prefix = root.path + "/"
        var touched = Set<String>()
        for (i, raw) in paths.enumerated() {
            if flags[i] & rescan != 0 { refresh(); return }
            var path = raw
            if !path.hasPrefix(prefix) && path.hasPrefix("/private" + prefix) { path.removeFirst(8) }
            guard path.hasPrefix(prefix) else { refresh(); return } // linked worktree metadata
            let name = String(path.dropFirst(prefix.count))
            if name == ".git/index.lock" || name.hasPrefix(".git/objects/") { continue }
            if name == ".git" || name.hasPrefix(".git/") || name.hasSuffix("/.git") ||
                name == ".gitignore" || name.hasSuffix("/.gitignore") || name.isEmpty {
                refresh(); return
            }
            if status?.change(at: path)?.isIgnored == true { continue }
            if flags[i] & folder != 0 { refresh(); return }
            touched.insert(name)
        }
        if !touched.isEmpty { refresh(paths: touched) }
    }

    func refresh(paths: Set<String>? = nil) {
        if let paths { pendingPaths.formUnion(paths) } else { needsFull = true }
        if pendingPaths.count > 64 { needsFull = true }
        if needsFull { pendingPaths.removeAll() }
        guard !running, pending == nil else { return }
        let job = DispatchWorkItem { [weak self] in self?.startRefresh() }
        pending = job
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.12, execute: job)
    }

    private func startRefresh() {
        pending = nil
        running = true
        let paths = needsFull || status == nil ? [] : Array(pendingPaths)
        needsFull = false
        pendingPaths.removeAll()
        DispatchQueue.global(qos: .utility).async { [weak self, root] in
            let next = GitStatus.read(at: root, paths: paths)
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                running = false
                if paths.isEmpty {
                    if status != next {
                        status = next
                        changed()
                    }
                } else if let next, next.branch == status?.branch {
                    let absolute = paths.map { root.path + "/" + $0 }
                    if absolute.contains(where: { self.status?.requiresFullScan(at: $0) == true || next.requiresFullScan(at: $0) }) {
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
    }
}

// A folder such as ~/workspace can contain several independent repositories.
final class GitTracker {
    var changed: () -> Void = {}
    private var repositories = [String: GitRepository]()
    private var generation = 0

    func reset() {
        generation += 1
        repositories.removeAll()
    }

    static func repositoryRoot(from directory: URL) -> URL? {
        var dir = directory.resolvingSymlinksInPath()
        while !FileManager.default.fileExists(atPath: dir.appendingPathComponent(".git").path) {
            guard dir.path != "/" else { return nil }
            dir.deleteLastPathComponent()
        }
        return dir
    }

    func discover(from directory: URL) {
        let ticket = generation
        DispatchQueue.global(qos: .utility).async { [weak self] in
            guard let dir = Self.repositoryRoot(from: directory) else { return }
            var paths = [dir.path]
            // Linked worktrees have a small pointer file instead of a .git directory.
            let marker = dir.appendingPathComponent(".git")
            if let attrs = try? marker.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
               attrs.isRegularFile == true, let size = attrs.fileSize, size <= 4096,
               let text = try? String(contentsOf: marker, encoding: .utf8), text.hasPrefix("gitdir: ") {
                let target = text.dropFirst(8).trimmingCharacters(in: .newlines)
                paths.append(URL(fileURLWithPath: target, relativeTo: dir).standardizedFileURL.path)
            }
            DispatchQueue.main.async { [weak self, dir, paths] in
                guard let self, generation == ticket, repositories[dir.path] == nil else { return }
                repositories[dir.path] = GitRepository(root: dir, paths: paths) { [weak self] in self?.changed() }
            }
        }
    }

    func refresh() { repositories.values.forEach { $0.refresh() } }

    func status(for url: URL) -> GitStatus? {
        let path = url.path
        return repositories.values.lazy.filter { path == $0.root.path || path.hasPrefix($0.root.path + "/") }
            .max { $0.root.path.count < $1.root.path.count }?.status
    }

    func change(for url: URL) -> GitChange? { status(for: url)?.change(at: url.path) }
}
