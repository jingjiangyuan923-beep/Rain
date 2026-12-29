import Foundation

/// One entry of `git status --porcelain=v1`: the two-letter index/worktree code.
package struct GitChange: Hashable, Sendable {
    package let code: String

    package init(code: String) {
        self.code = code
    }

    package static let ignored = GitChange(code: "!!")
    private static let conflictCodes: Set<String> = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"]

    package var isIgnored: Bool { code == "!!" }

    /// The single-character badge shown in the tree: "?" untracked, "!" conflict, otherwise
    /// the worktree status letter, falling back to the index letter. Ignored files have none.
    package var badge: String {
        switch code {
        case "!!": return ""
        case "??": return "?"
        case _ where Self.conflictCodes.contains(code): return "!"
        default:
            let mark = code.last == " " ? code.first : code.last
            return mark.map(String.init) ?? ""
        }
    }

    /// A localized description for tooltips, separating staged and unstaged changes.
    package var detail: String {
        if isIgnored { return "已忽略" }
        if badge == "?" { return "未跟踪" }
        if badge == "!" { return "合并冲突" }
        let labels: [Character: String] = ["A": "新增", "M": "修改", "D": "删除", "R": "重命名", "C": "复制", "T": "类型变更"]
        let staged = code.first.flatMap { labels[$0] }.map { "已暂存 · " + $0 }
        let unstaged = code.last.flatMap { labels[$0] }.map { "未暂存 · " + $0 }
        return [staged, unstaged].compactMap { $0 }.joined(separator: "，")
    }

    /// Renames and copies involve a second path, so an incremental refresh cannot update them.
    var involvesTwoPaths: Bool { code.contains("R") || code.contains("C") }
}
