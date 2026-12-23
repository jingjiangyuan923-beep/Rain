import AppKit
import CoreServices

struct GitChange: Equatable {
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
            count += 1
            var path = root.path
            let parts = value.split(separator: "/")
            // Mark collapsed parent folders, giving conflicts priority.
            for part in parts {
                if changes[path] == nil || change.badge == "!" { changes[path] = change }
                if path != "/" { path += "/" }
                path += part
            }
            changes[path] = change
        }
    }

    static func read(at root: URL) -> GitStatus? {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/git")
        process.arguments = ["--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null",
                             "-C", root.path, "status", "--porcelain=v1", "-z", "--branch", "--untracked-files=all",
                             "--ignore-submodules=dirty", "--ignored=matching"]
        process.environment = ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": NSHomeDirectory(),
                               "LC_ALL": "C", "GIT_TERMINAL_PROMPT": "0", "GIT_NO_LAZY_FETCH": "1"]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        do {
            try process.run()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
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
    private var again = false

    init(root: URL, paths: [String], changed: @escaping () -> Void) {
        self.root = root
        self.changed = changed
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        stream = FSEventStreamCreate(nil, { _, info, _, _, _, _ in
            guard let info else { return }
            Unmanaged<GitRepository>.fromOpaque(info).takeUnretainedValue().refresh()
        }, &context, paths as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.35, 0)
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

    func refresh() {
        guard !running else { again = true; return }
        guard pending == nil else { return }
        let job = DispatchWorkItem { [weak self] in
            guard let self else { return }
            pending = nil
            running = true
            DispatchQueue.global(qos: .utility).async { [weak self, root] in
                let next = GitStatus.read(at: root)
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    running = false
                    if status != next {
                        status = next
                        changed()
                    }
                    if again { again = false; refresh() }
                }
            }
        }
        pending = job
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15, execute: job)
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

    func discover(from directory: URL) {
        let ticket = generation
        DispatchQueue.global(qos: .utility).async { [weak self] in
            var dir = directory.resolvingSymlinksInPath()
            while !FileManager.default.fileExists(atPath: dir.appendingPathComponent(".git").path) {
                guard dir.path != "/" else { return }
                dir.deleteLastPathComponent()
            }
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
        return repositories.values.filter { path == $0.root.path || path.hasPrefix($0.root.path + "/") }
            .max { $0.root.path.count < $1.root.path.count }?.status
    }

    func change(for url: URL) -> GitChange? { status(for: url)?.change(at: url.path) }
}
