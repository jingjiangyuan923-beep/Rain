import CryptoKit
import Foundation

/// Size and SHA-256 digest of a file or byte buffer, used to detect external edits.
package struct FileFingerprint: Equatable, Sendable {
    package let size: Int
    package let digest: Data

    /// Computes the fingerprint of an in-memory buffer.
    package static func of(_ data: Data) -> FileFingerprint {
        FileFingerprint(size: data.count, digest: Data(SHA256.hash(data: data)))
    }

    /// Streams `url` in 1 MB chunks so large files do not require a second full copy in memory.
    package static func of(url: URL) -> FileFingerprint? {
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
