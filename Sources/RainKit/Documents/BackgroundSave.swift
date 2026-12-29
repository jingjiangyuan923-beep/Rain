import AppCore
import Foundation
import os

/// The result of writing an editor buffer to disk.
package enum SaveOutcome: Equatable, Sendable {
    /// The text is on disk (or there was nothing to write).
    case written
    /// The file no longer matches the last loaded or saved text, so it was left untouched.
    case conflict
    /// The write failed; the message is suitable for display.
    case failed(String)
}

/// Injectable file-system interface for `DocumentPersistence`, allowing deterministic in-memory tests.
package struct DocumentDisk: Sendable {
    package var version: @Sendable (URL) -> String?
    package var readText: @Sendable (URL) throws -> String
    package var writeText: @Sendable (String, URL) throws -> Void
    package var watch: @MainActor @Sendable (URL, @escaping @MainActor () -> Void) -> AnyObject?

    package init(
        version: @escaping @Sendable (URL) -> String?,
        readText: @escaping @Sendable (URL) throws -> String,
        writeText: @escaping @Sendable (String, URL) throws -> Void,
        watch: @escaping @MainActor @Sendable (URL, @escaping @MainActor () -> Void) -> AnyObject?
    ) {
        self.version = version
        self.readText = readText
        self.writeText = writeText
        self.watch = watch
    }

    /// Production file-system implementation backed by `FileManager`, atomic UTF-8 writes, and `FileWatch`.
    package static let live = DocumentDisk(
        version: { url in
            guard let attr = try? FileManager.default.attributesOfItem(atPath: url.path),
                  let date = attr[.modificationDate] as? Date else { return nil }
            return "\(date.timeIntervalSinceReferenceDate)-\(attr[.size] ?? 0)-\(attr[.systemFileNumber] ?? 0)"
        },
        readText: { url in
            try readUTF8File(url, limit: nil)
        },
        writeText: { text, url in
            try text.write(to: url, atomically: true, encoding: .utf8)
        },
        watch: { url, changed in
            FileWatch(url) { MainActor.assumeIsolated(changed) }
        }
    )
}

/// One write of a text snapshot on a utility queue.
///
/// The worker re-reads the file first and only overwrites it when the disk still holds
/// the last saved text. Callers that must not continue before the write lands (closing,
/// renaming or quitting) can join it synchronously with `finish()`; everyone else gets a
/// main-queue completion. A `DispatchWorkItem` is used instead of a `Task` precisely
/// because of that synchronous join.
final class BackgroundSave {
    let value: String
    private let operation: DispatchWorkItem
    // Only the worker writes the outcome, and it does so before wait() returns.
    private let result = OSAllocatedUnfairLock(initialState: SaveOutcome.conflict)

    init(url: URL, base: String, value: String, disk: DocumentDisk = .live) {
        self.value = value
        let box = result
        operation = DispatchWorkItem {
            box.withLock { $0 = BackgroundSave.write(value, to: url, expecting: base, disk: disk) }
        }
    }

    /// Compares the file with `base` and writes `value` atomically when they match.
    static func write(_ value: String, to url: URL, expecting base: String, disk: DocumentDisk = .live) -> SaveOutcome {
        guard let current = try? disk.readText(url), current.utf8.elementsEqual(base.utf8) else {
            return .conflict
        }
        do {
            try disk.writeText(value, url)
            return .written
        } catch {
            return .failed(error.localizedDescription)
        }
    }

    func start(completion: @escaping @MainActor () -> Void) {
        operation.notify(queue: .main) { MainActor.assumeIsolated(completion) }
        DispatchQueue.global(qos: .utility).async(execute: operation)
    }

    /// Blocks until the write has finished. Returns immediately once it has.
    func finish() -> SaveOutcome {
        operation.wait()
        return result.withLock { $0 }
    }
}
