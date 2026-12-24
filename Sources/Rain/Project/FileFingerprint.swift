import Foundation
import CryptoKit

struct FileFingerprint: Equatable {
    let size: Int
    let digest: Data

    static func of(_ data: Data) -> FileFingerprint {
        FileFingerprint(size: data.count, digest: Data(SHA256.hash(data: data)))
    }

    // Stream large Office files to avoid holding another full copy in memory.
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
