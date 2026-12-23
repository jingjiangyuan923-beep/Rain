import Foundation

enum ProjectFiles {
    static let ignoredNames: Set<String> = [".DS_Store", ".git", ".build"]

    enum Failure: LocalizedError {
        case invalidName, hiddenName, recursiveCopy, unsaved

        var errorDescription: String? {
            switch self {
            case .invalidName: return "请输入有效的名称，不能使用斜杠、点或双点作为路径。"
            case .hiddenName: return "目录树会隐藏这个名称，请换一个名称。"
            case .recursiveCopy: return "不能把文件夹复制到自身或其子目录。"
            case .unsaved: return "有文件尚未保存，请先完成输入或处理保存冲突后再试。"
            }
        }
    }

    static func destination(in parent: URL, name: String, folder: Bool) throws -> URL {
        guard !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              name != ".", name != "..", !name.contains("/"), !name.contains("\0") else {
            throw Failure.invalidName
        }
        guard !ignoredNames.contains(name) else { throw Failure.hiddenName }
        return parent.appendingPathComponent(name, isDirectory: folder)
    }

    static func create(in parent: URL, name: String, folder: Bool) throws -> URL {
        let target = try destination(in: parent, name: name, folder: folder)
        if folder {
            try FileManager.default.createDirectory(at: target, withIntermediateDirectories: false)
        } else {
            try Data().write(to: target, options: .withoutOverwriting)
        }
        return target
    }

    // An exclusive rename also supports changing only the case on default macOS volumes.
    static func rename(_ source: URL, to target: URL) throws {
        guard renamex_np(source.path, target.path, UInt32(RENAME_EXCL)) == 0 else {
            let code = errno
            if code == EEXIST { throw CocoaError(.fileWriteFileExists, userInfo: [NSFilePathErrorKey: target.path]) }
            throw POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO)
        }
    }

    static func copy(_ source: URL, into parent: URL) throws -> URL {
        let fm = FileManager.default
        let attrs = try source.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        let folder = attrs.isDirectory == true && attrs.isSymbolicLink != true
        if folder {
            var relation = FileManager.URLRelationship.other
            try fm.getRelationship(&relation, ofDirectoryAt: source.resolvingSymlinksInPath(),
                                   toItemAt: parent.resolvingSymlinksInPath())
            guard relation == .other else { throw Failure.recursiveCopy }
        }
        let ext = folder ? "" : source.pathExtension
        let stem = ext.isEmpty ? source.lastPathComponent : source.deletingPathExtension().lastPathComponent
        var target = try destination(in: parent, name: source.lastPathComponent, folder: folder)
        var number = 1
        while fm.fileExists(atPath: target.path) || (try? fm.destinationOfSymbolicLink(atPath: target.path)) != nil {
            let suffix = number == 1 ? " 副本" : " 副本 \(number)"
            let name = stem + suffix + (ext.isEmpty ? "" : "." + ext)
            target = try destination(in: parent, name: name, folder: folder)
            number += 1
        }
        try fm.copyItem(at: source, to: target)
        return target
    }
}
