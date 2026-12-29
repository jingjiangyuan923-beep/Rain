import AppCore
import Foundation
import os

/// Concurrent literal text search and fingerprint-verified replacement across a project tree.
package struct ProjectSearch: Sendable {
    /// One literal match inside a UTF-8 text file, using UTF-16 ranges compatible with `NSTextView`.
    package struct Hit: Equatable, Sendable {
        package let url: URL
        package let fingerprint: FileFingerprint
        package let range: NSRange
        package let line: Int
        package let snippet: String
        package let highlight: NSRange

        package init(
            url: URL,
            fingerprint: FileFingerprint,
            range: NSRange,
            line: Int,
            snippet: String,
            highlight: NSRange
        ) {
            self.url = url
            self.fingerprint = fingerprint
            self.range = range
            self.line = line
            self.snippet = snippet
            self.highlight = highlight
        }

        /// True when `text` still has the exact SHA-256 fingerprint captured during search.
        package func matches(_ text: String) -> Bool {
            fingerprint == FileFingerprint.of(Data(text.utf8))
        }
    }

    /// Aggregated search hits in deterministic file-traversal order.
    package struct Results: Equatable, Sendable {
        package var hits: [Hit] = []
        package var files = 0
        package var truncated = false
        package var unreadable = 0

        package init() {}
    }

    /// Outcome of replacing a reviewed list of search hits on disk.
    package struct Report: Equatable, Sendable {
        package var count = 0
        package var written = [URL]()
        package var skipped = [URL]()

        package init() {}
    }

    package static let excluded = ProjectFiles.ignoredNames.union(["node_modules", ".rain-backups"])
    package static let limit = 5000
    private static let batchSize = 96

    package let root: URL
    package let query: String
    package let caseSensitive: Bool

    package init(root: URL, query: String, caseSensitive: Bool) {
        self.root = root
        self.query = query
        self.caseSensitive = caseSensitive
    }

    /// Finds up to `limit` literal occurrences of `query` in `value` with bounded single-line snippets.
    package static func searchText(
        _ value: String,
        url: URL,
        query: String,
        caseSensitive: Bool,
        limit: Int = Self.limit,
        cancelled: () -> Bool = { false }
    ) -> [Hit] {
        guard !query.isEmpty, limit > 0 else { return [] }
        let options: NSString.CompareOptions = caseSensitive ? .literal : [.literal, .caseInsensitive]
        let text = value as NSString
        var matches = [Hit]()
        var offset = 0
        var line = 1
        var units = [UInt16]()
        var cachedFingerprint: FileFingerprint?

        while offset < text.length && !cancelled() {
            let searchRange = NSRange(location: offset, length: text.length - offset)
            let range = text.range(of: query, options: options, range: searchRange)
            guard range.location != NSNotFound, range.length > 0 else { break }
            if matches.count >= limit { break }
            let fingerprint: FileFingerprint
            if let existing = cachedFingerprint {
                fingerprint = existing
            } else {
                let computed = FileFingerprint.of(Data(value.utf8))
                cachedFingerprint = computed
                units = Array(value.utf16)
                fingerprint = computed
            }
            // Keep snippets bounded even for minified files. Offsets match NSTextView.
            for unit in units[offset..<range.location] where unit == 10 { line += 1 }
            var start = range.location
            var end = NSMaxRange(range)
            while start > 0 && range.location - start < 28 && units[start - 1] != 10 { start -= 1 }
            while end < text.length && end - NSMaxRange(range) < 80 && units[end] != 10 { end += 1 }
            let snippet = String(decoding: units[start..<end], as: UTF16.self)
            let highlight = NSRange(location: range.location - start, length: range.length)
            matches.append(
                Hit(
                    url: url,
                    fingerprint: fingerprint,
                    range: range,
                    line: line,
                    snippet: snippet,
                    highlight: highlight
                )
            )
            offset = NSMaxRange(range)
        }
        return matches
    }

    private enum FileOutcome: Sendable {
        case matches([Hit])
        case skipped
        case unreadable
    }

    private static func workerBudget() -> Int {
        min(6, max(1, ProcessInfo.processInfo.activeProcessorCount - 2))
    }

    private static func searchBatch(
        _ files: [URL],
        query: String,
        caseSensitive: Bool,
        remaining: Int,
        workerCap: Int,
        buffers: [String: String],
        readFile: @Sendable (URL) throws -> String,
        cancelled: @Sendable () -> Bool
    ) -> [FileOutcome] {
        let workers = min(workerCap, files.count)
        // Each worker accumulates its strided slice locally and deposits it once at exit,
        // avoiding shared mutable state during file reads and string scans.
        let collected = OSAllocatedUnfairLock(initialState: [(Int, FileOutcome)]())
        DispatchQueue.concurrentPerform(iterations: workers) { worker in
            var local = [(Int, FileOutcome)]()
            var budget = remaining + 1
            for index in stride(from: worker, to: files.count, by: workers) {
                if cancelled() || budget <= 0 { break }
                let url = files[index]
                let outcome: FileOutcome = autoreleasepool {
                    let value: String
                    do {
                        if let buffer = buffers[url.path] {
                            value = buffer
                        } else {
                            value = try readFile(url)
                        }
                    } catch CocoaError.fileReadTooLarge, CocoaError.fileReadInapplicableStringEncoding {
                        return .skipped
                    } catch {
                        return .unreadable
                    }
                    let hits = Self.searchText(
                        value,
                        url: url,
                        query: query,
                        caseSensitive: caseSensitive,
                        limit: budget,
                        cancelled: cancelled
                    )
                    return .matches(hits)
                }
                if case .matches(let hits) = outcome {
                    budget -= hits.count
                }
                local.append((index, outcome))
            }
            if !local.isEmpty {
                let slice = local
                collected.withLock { $0.append(contentsOf: slice) }
            }
        }
        var ordered = Array(repeating: FileOutcome.skipped, count: files.count)
        for (index, outcome) in collected.withLock({ $0 }) {
            ordered[index] = outcome
        }
        return ordered
    }

    private func flushBatch(
        _ batch: inout [URL],
        into results: inout Results,
        workerCap: Int,
        buffers: [String: String],
        readFile: @Sendable (URL) throws -> String,
        cancelled: @Sendable () -> Bool,
        lastDelivery: inout TimeInterval,
        progress: ((Results) -> Void)?
    ) {
        guard !batch.isEmpty, !cancelled() else { return }
        let files = batch
        batch.removeAll(keepingCapacity: true)
        let outcomes = Self.searchBatch(
            files,
            query: query,
            caseSensitive: caseSensitive,
            remaining: Self.limit - results.hits.count,
            workerCap: workerCap,
            buffers: buffers,
            readFile: readFile,
            cancelled: cancelled
        )
        let previousCount = results.hits.count
        for outcome in outcomes {
            switch outcome {
            case .skipped:
                continue
            case .unreadable:
                results.unreadable += 1
            case .matches(let matches):
                let available = Self.limit - results.hits.count
                if available > 0 && !matches.isEmpty { results.files += 1 }
                results.hits.append(contentsOf: matches.prefix(available))
                if matches.count > available {
                    results.truncated = true
                    break
                }
            }
            if results.truncated { break }
        }
        if let progress, results.hits.count > previousCount, !cancelled() {
            let now = ProcessInfo.processInfo.systemUptime
            if now - lastDelivery >= 0.1 {
                lastDelivery = now
                progress(results)
            }
        }
    }

    /// Searches an explicit ordered list of file URLs in parallel, preserving `files` order.
    package func scanFiles(
        _ files: [URL],
        buffers: [String: String] = [:],
        readFile: @Sendable (URL) throws -> String = { try readUTF8File($0) },
        cancelled: @Sendable () -> Bool = { false },
        progress: ((Results) -> Void)? = nil
    ) -> Results {
        var results = Results()
        guard !query.isEmpty, !files.isEmpty else { return results }
        let workerCap = Self.workerBudget()
        var batch = [URL]()
        batch.reserveCapacity(min(Self.batchSize, files.count))
        var lastDelivery: TimeInterval = 0
        for file in files {
            if cancelled() || results.truncated { break }
            batch.append(file)
            if batch.count == Self.batchSize {
                flushBatch(
                    &batch,
                    into: &results,
                    workerCap: workerCap,
                    buffers: buffers,
                    readFile: readFile,
                    cancelled: cancelled,
                    lastDelivery: &lastDelivery,
                    progress: progress
                )
            }
        }
        if !results.truncated {
            flushBatch(
                &batch,
                into: &results,
                workerCap: workerCap,
                buffers: buffers,
                readFile: readFile,
                cancelled: cancelled,
                lastDelivery: &lastDelivery,
                progress: progress
            )
        }
        return results
    }

    /// Walks `root`, skipping ignored and non-text files, and scans candidate text files in parallel.
    package func scan(
        buffers: [String: String],
        gitStatuses: [String: GitStatus] = [:],
        cancelled: @Sendable () -> Bool,
        progress: ((Results) -> Void)? = nil
    ) -> Results {
        var results = Results()
        guard !query.isEmpty else { return results }
        let fm = FileManager.default
        let keys: Set<URLResourceKey> = [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]
        let workerCap = Self.workerBudget()
        var batch = [URL]()
        batch.reserveCapacity(Self.batchSize)
        var lastDelivery: TimeInterval = 0
        let readDisk: @Sendable (URL) throws -> String = { try readUTF8File($0) }

        func status(for directory: URL) -> GitStatus? {
            let resolved = directory.resolvingSymlinksInPath().path
            return gitStatuses[directory.path] ?? gitStatuses[resolved] ?? GitStatus.read(at: directory)
        }

        func visit(_ directory: URL, inherited: GitStatus?) {
            guard !cancelled(), !results.truncated else { return }
            guard let items = try? fm.contentsOfDirectory(at: directory, includingPropertiesForKeys: Array(keys)) else {
                results.unreadable += 1
                return
            }
            let git = items.contains { $0.lastPathComponent == ".git" } ? status(for: directory) : inherited
            for item in items.sorted(by: { $0.lastPathComponent < $1.lastPathComponent }) {
                if cancelled() || results.truncated { return }
                let name = item.lastPathComponent
                guard !Self.excluded.contains(name), let info = try? item.resourceValues(forKeys: keys),
                      info.isSymbolicLink != true else { continue }
                let url = directory.appendingPathComponent(name, isDirectory: info.isDirectory == true)
                if git?.change(at: url.path)?.isIgnored == true { continue }
                if info.isDirectory == true {
                    if (try? item.resourceValues(forKeys: [.isPackageKey]))?.isPackage != true {
                        visit(url, inherited: git)
                    }
                } else if info.isRegularFile == true, (info.fileSize ?? 0) <= TextLimits.preview,
                          PreviewKind(url).isTextEditable {
                    batch.append(url)
                    if batch.count == Self.batchSize {
                        flushBatch(
                            &batch,
                            into: &results,
                            workerCap: workerCap,
                            buffers: buffers,
                            readFile: readDisk,
                            cancelled: cancelled,
                            lastDelivery: &lastDelivery,
                            progress: progress
                        )
                    }
                }
            }
        }

        let repo = GitTracker.repositoryRoot(from: root)
        let inherited = repo.flatMap { $0.path == root.resolvingSymlinksInPath().path ? nil : status(for: $0) }
        visit(root, inherited: inherited)
        if !results.truncated {
            flushBatch(
                &batch,
                into: &results,
                workerCap: workerCap,
                buffers: buffers,
                readFile: readDisk,
                cancelled: cancelled,
                lastDelivery: &lastDelivery,
                progress: progress
            )
        }
        return results
    }

    /// Replaces only the reviewed `hits` whose files still match their search-time SHA-256 fingerprint.
    package static func replace(
        _ hits: [Hit],
        with replacement: String,
        protected: Set<String>,
        isSymlink: (URL) -> Bool = { $0.resolvingSymlinksInPath().path != $0.path },
        isWritable: (URL) -> Bool = { FileManager.default.isWritableFile(atPath: $0.path) },
        readFile: (URL) throws -> String = { try readUTF8File($0) },
        writeFile: (String, URL) throws -> Void = { try $0.write(to: $1, atomically: true, encoding: .utf8) }
    ) -> Report {
        var report = Report()
        let grouped = Dictionary(grouping: hits, by: \.url)
        for url in grouped.keys.sorted(by: { $0.path < $1.path }) {
            guard let matches = grouped[url], let first = matches.first else { continue }
            guard !protected.contains(url.path), !isSymlink(url),
                  let current = try? readFile(url), first.matches(current),
                  isWritable(url) else {
                report.skipped.append(url)
                continue
            }
            guard replacement.utf8.count <= TextLimits.preview / matches.count else {
                report.skipped.append(url)
                continue
            }
            let ordered = matches.sorted { $0.range.location > $1.range.location }
            let output = NSMutableString(string: current)
            var validRanges = true
            var previousStart = output.length
            for hit in ordered {
                guard hit.range.location >= 0, NSMaxRange(hit.range) <= previousStart else {
                    validRanges = false
                    break
                }
                previousStart = hit.range.location
            }
            guard validRanges else {
                report.skipped.append(url)
                continue
            }
            for hit in ordered {
                output.replaceCharacters(in: hit.range, with: replacement)
            }
            let updated = output as String
            guard updated.utf8.count <= TextLimits.preview else {
                report.skipped.append(url)
                continue
            }
            do {
                try writeFile(updated, url)
                report.written.append(url)
                report.count += matches.count
            } catch {
                report.skipped.append(url)
            }
        }
        return report
    }
}
