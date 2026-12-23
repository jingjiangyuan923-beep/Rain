import AppKit
import CryptoKit

// Debounced kqueue watcher for a single file or directory descriptor.
final class Watch {
    private let source: DispatchSourceFileSystemObject
    private var pending: DispatchWorkItem?

    init?(_ url: URL, changed: @escaping () -> Void) {
        let fd = open(url.path, O_EVTONLY)
        guard fd >= 0 else { return nil }
        source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: fd,
            eventMask: [.write, .delete, .rename, .extend, .attrib],
            queue: .main
        )
        source.setCancelHandler { close(fd) }
        source.setEventHandler { [weak self] in
            self?.pending?.cancel()
            let job = DispatchWorkItem(block: changed)
            self?.pending = job
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.16, execute: job)
        }
        source.resume()
    }

    deinit {
        pending?.cancel()
        source.cancel()
    }
}

// Unified offline resource and backup path lookup for both .app bundles and test runs.
enum AppResources {
    private static var scriptCache = [String: String]()

    static func script(in folder: String, named file: String) -> String? {
        let key = "\(folder)/\(file)"
        if let cached = scriptCache[key] { return cached }
        let base: URL?
        #if RAIN_TESTS
        base = URL(fileURLWithPath: "Resources", isDirectory: true)
        #else
        base = Bundle.main.resourceURL
        #endif
        guard let url = base?.appendingPathComponent(folder).appendingPathComponent(file),
              let content = try? String(contentsOf: url, encoding: .utf8) else { return nil }
        scriptCache[key] = content
        return content
    }

    static func backupRoot(for file: URL) throws -> URL {
        #if RAIN_TESTS
        return file.deletingLastPathComponent().appendingPathComponent(".rain-backups", isDirectory: true)
        #else
        return try FileManager.default
            .url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
            .appendingPathComponent("Rain/Backups", isDirectory: true)
        #endif
    }
}

struct FileFingerprint: Equatable {
    let size: Int
    let digest: Data

    static func of(_ data: Data) -> FileFingerprint {
        FileFingerprint(size: data.count, digest: Data(SHA256.hash(data: data)))
    }

    // Stream file contents in chunks to verify large Office files without holding another 80 MB copy in RAM.
    static func of(url: URL) -> FileFingerprint? {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return nil }
        defer { try? handle.close() }
        var hasher = SHA256()
        var total = 0
        do {
            while let chunk = try handle.read(upToCount: 1_048_576), !chunk.isEmpty {
                total += chunk.count
                hasher.update(data: chunk)
            }
        } catch {
            return nil
        }
        return FileFingerprint(size: total, digest: Data(hasher.finalize()))
    }
}
