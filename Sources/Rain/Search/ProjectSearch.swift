import AppCore
import Foundation

struct ProjectSearch {
    struct Hit {
        let url: URL
        let fingerprint: FileFingerprint
        let range: NSRange
        let line: Int
        let snippet: String
        let highlight: NSRange

        func matches(_ text: String) -> Bool {
            fingerprint == FileFingerprint.of(Data(text.utf8))
        }
    }

    struct Results {
        var hits: [Hit] = []
        var files = 0
        var truncated = false
        var unreadable = 0
    }

    let root: URL
    let query: String
    let caseSensitive: Bool
    private static let excluded = ProjectFiles.ignoredNames.union(["node_modules", ".rain-backups"])
    private static let limit = 5000

    private final class Candidate {
        let url: URL
        var matches: [Hit] = []
        var unreadable = false
        init(_ url: URL) { self.url = url }
    }

    func scan(buffers: [String: String], cancelled: () -> Bool, progress: ((Results) -> Void)? = nil) -> Results {
        var results = Results()
        guard !query.isEmpty else { return results }
        let fm = FileManager.default
        let keys: Set<URLResourceKey> = [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
        let options: NSString.CompareOptions = caseSensitive ? .literal : [.literal, .caseInsensitive]

        func searchFile(_ candidate: Candidate, limit: Int) {
            let url = candidate.url
            let value: String
            do {
                if let buffer = buffers[url.path] { value = buffer }
                else { value = try readUTF8File(url) }
            } catch CocoaError.fileReadTooLarge, CocoaError.fileReadInapplicableStringEncoding { return }
            catch { candidate.unreadable = true; return }
            let text = value as NSString
            var offset = 0, line = 1
            var units = [UInt16]()
            var fingerprint: FileFingerprint?
            while offset < text.length && !cancelled() {
                let range = text.range(of: query, options: options, range: NSRange(location: offset, length: text.length - offset))
                guard range.location != NSNotFound, range.length > 0 else { break }
                if candidate.matches.count >= limit { return }
                if fingerprint == nil {
                    fingerprint = FileFingerprint.of(Data(value.utf8))
                    units = Array(value.utf16)
                }
                // Keep snippets bounded even for minified files. Offsets match NSTextView.
                for unit in units[offset..<range.location] where unit == 10 { line += 1 }
                var start = range.location, end = NSMaxRange(range)
                while start > 0 && range.location - start < 28 && units[start - 1] != 10 { start -= 1 }
                while end < text.length && end - NSMaxRange(range) < 80 && units[end] != 10 { end += 1 }
                let snippet = String(decoding: units[start..<end], as: UTF16.self)
                let highlight = NSRange(location: range.location - start, length: range.length)
                candidate.matches.append(Hit(url: url, fingerprint: fingerprint!, range: range, line: line,
                                        snippet: snippet, highlight: highlight))
                offset = NSMaxRange(range)
            }
        }

        // Workers own separate result arrays. Merge in traversal order, including
        // at the result cap, so a replacement always refers to the reviewed matches.
        let workerCount = min(6, max(1, ProcessInfo.processInfo.activeProcessorCount - 2))
        var batch: [Candidate] = []
        var lastDelivery: TimeInterval = 0
        func flush() {
            guard !batch.isEmpty, !cancelled() else { return }
            let files = batch
            batch.removeAll(keepingCapacity: true)
            let workers = min(workerCount, files.count)
            let remaining = Self.limit - results.hits.count
            DispatchQueue.concurrentPerform(iterations: workers) { worker in
                var budget = remaining + 1
                for i in stride(from: worker, to: files.count, by: workers) {
                    if cancelled() || budget <= 0 { return }
                    autoreleasepool { searchFile(files[i], limit: budget) }
                    budget -= files[i].matches.count
                }
            }
            let previousCount = results.hits.count
            for file in files {
                if file.unreadable { results.unreadable += 1 }
                let available = Self.limit - results.hits.count
                if available > 0 && !file.matches.isEmpty { results.files += 1 }
                results.hits.append(contentsOf: file.matches.prefix(available))
                if file.matches.count > available { results.truncated = true; break }
            }
            if let progress, results.hits.count > previousCount, !cancelled() {
                let now = ProcessInfo.processInfo.systemUptime
                if now - lastDelivery >= 0.1 {
                    lastDelivery = now
                    progress(results)
                }
            }
        }

        func visit(_ directory: URL, inherited: GitStatus?) {
            guard !cancelled(), !results.truncated else { return }
            guard let items = try? fm.contentsOfDirectory(at: directory, includingPropertiesForKeys: Array(keys)) else {
                results.unreadable += 1
                return
            }
            let git = items.contains { $0.lastPathComponent == ".git" } ? GitStatus.read(at: directory) : inherited
            for item in items.sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
                if cancelled() || results.truncated { return }
                let name = item.lastPathComponent
                guard !Self.excluded.contains(name), let info = try? item.resourceValues(forKeys: keys),
                      info.isSymbolicLink != true else { continue }
                let url = directory.appendingPathComponent(name, isDirectory: info.isDirectory == true)
                if git?.change(at: url.path)?.isIgnored == true { continue }
                if info.isDirectory == true {
                    if (try? item.resourceValues(forKeys: [.isPackageKey]))?.isPackage != true { visit(url, inherited: git) }
                } else if info.isRegularFile == true, (info.fileSize ?? 0) <= TextLimits.preview,
                          PreviewKind(url)?.isTextBacked != false {
                    batch.append(Candidate(url))
                    if batch.count == 96 { flush() }
                }
            }
        }
        let repo = GitTracker.repositoryRoot(from: root)
        visit(root, inherited: repo.flatMap { $0.path == root.path ? nil : GitStatus.read(at: $0) })
        if !results.truncated { flush() }
        return results
    }

    struct Report {
        var count = 0
        var written = [URL]()
        var skipped = [URL]()
    }

    // Replace only the reviewed occurrences. Never expand the scope with a second search.
    static func replace(_ hits: [Hit], with replacement: String, protected: Set<String>) -> Report {
        var report = Report()
        for (url, matches) in Dictionary(grouping: hits, by: \.url) {
            guard !protected.contains(url.path), url.resolvingSymlinksInPath().path == url.path,
                  let current = try? readUTF8File(url), matches[0].matches(current),
                  FileManager.default.isWritableFile(atPath: url.path) else {
                report.skipped.append(url)
                continue
            }
            guard replacement.utf8.count <= TextLimits.preview / matches.count else {
                report.skipped.append(url)
                continue
            }
            let output = NSMutableString(string: current)
            for hit in matches.reversed() { output.replaceCharacters(in: hit.range, with: replacement) }
            let updated = output as String
            guard updated.utf8.count <= TextLimits.preview else { report.skipped.append(url); continue }
            do {
                try updated.write(to: url, atomically: true, encoding: .utf8)
                report.written.append(url)
                report.count += matches.count
            } catch { report.skipped.append(url) }
        }
        return report
    }
}
