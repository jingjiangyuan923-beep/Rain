import Foundation

/// Tracks queued drag-and-drop file copies so only the latest single-file import opens automatically.
package struct PendingImports: Sendable {
    private var count = 0
    private var previewLatest = false

    package init() {}

    package var isCopying: Bool { count > 0 }

    package mutating func begin(itemCount: Int) {
        count += 1
        previewLatest = itemCount == 1
    }

    package mutating func cancelPreview() {
        previewLatest = false
    }

    package mutating func finish(lastCopy: URL?) -> URL? {
        count = max(0, count - 1)
        guard !isCopying, previewLatest, let lastCopy, !lastCopy.hasDirectoryPath else { return nil }
        return lastCopy
    }
}

/// File naming rules and atomic creation, exclusive rename, and non-recursive copy helpers for project trees.
package enum ProjectFiles {
    /// Names hidden from Rain's directory tree and excluded from project search.
    package static let ignoredNames: Set<String> = [".DS_Store", ".git", ".build"]

    package enum Failure: LocalizedError, Equatable, Sendable {
        case invalidName, hiddenName, recursiveCopy, unsaved

        package var errorDescription: String? {
            switch self {
            case .invalidName: return "请输入有效的名称，不能使用斜杠、点或双点作为路径。"
            case .hiddenName: return "目录树会隐藏这个名称，请换一个名称。"
            case .recursiveCopy: return "不能把文件夹复制到自身或其子目录。"
            case .unsaved: return "有文件尚未保存，请先完成输入或处理保存冲突后再试。"
            }
        }
    }

    /// Validates a single path component and returns its child URL inside `parent`.
    package static func destination(in parent: URL, name: String, folder: Bool) throws -> URL {
        guard !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              name != ".", name != "..", !name.contains("/"), !name.contains("\0") else {
            throw Failure.invalidName
        }
        guard !ignoredNames.contains(name) else { throw Failure.hiddenName }
        return parent.appendingPathComponent(name, isDirectory: folder)
    }

    /// Picks a non-colliding copy target inside `parent` (`"name 副本.ext"`, `"name 副本 2.ext"`, ...).
    package static func copyDestination(
        for source: URL,
        folder: Bool,
        in parent: URL,
        exists: (URL) -> Bool
    ) throws -> URL {
        let ext = folder ? "" : source.pathExtension
        let stem = ext.isEmpty ? source.lastPathComponent : source.deletingPathExtension().lastPathComponent
        var target = try destination(in: parent, name: source.lastPathComponent, folder: folder)
        var number = 1
        while exists(target) {
            let suffix = number == 1 ? " 副本" : " 副本 \(number)"
            let name = stem + suffix + (ext.isEmpty ? "" : "." + ext)
            target = try destination(in: parent, name: name, folder: folder)
            number += 1
        }
        return target
    }

    /// Creates a new empty file or directory inside `parent` without overwriting existing items.
    package static func create(in parent: URL, name: String, folder: Bool) throws -> URL {
        let target = try destination(in: parent, name: name, folder: folder)
        if folder {
            try FileManager.default.createDirectory(at: target, withIntermediateDirectories: false)
        } else {
            try Data().write(to: target, options: .withoutOverwriting)
        }
        return target
    }

    /// Exclusively renames `source` to `target`, supporting case-only renames on case-insensitive volumes.
    package static func rename(_ source: URL, to target: URL) throws {
        guard renamex_np(source.path, target.path, UInt32(RENAME_EXCL)) == 0 else {
            let code = errno
            if code == EEXIST { throw CocoaError(.fileWriteFileExists, userInfo: [NSFilePathErrorKey: target.path]) }
            throw POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO)
        }
    }

    /// Copies `source` into `parent` under a non-colliding name, rejecting recursive folder copies.
    package static func copy(_ source: URL, into parent: URL) throws -> URL {
        let fm = FileManager.default
        let attrs = try source.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        let folder = attrs.isDirectory == true && attrs.isSymbolicLink != true
        if folder {
            var relation = FileManager.URLRelationship.other
            try fm.getRelationship(&relation, ofDirectoryAt: source.resolvingSymlinksInPath(),
                                   toItemAt: parent.resolvingSymlinksInPath())
            guard relation == .other else { throw Failure.recursiveCopy }
        }
        let target = try copyDestination(for: source, folder: folder, in: parent) { candidate in
            fm.fileExists(atPath: candidate.path) || (try? fm.destinationOfSymbolicLink(atPath: candidate.path)) != nil
        }
        try fm.copyItem(at: source, to: target)
        return target
    }
}
