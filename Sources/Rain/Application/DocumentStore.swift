import AppCore
import AppKit

/// Owns the open documents collection, tab diffing, async open serialization, and path relocation.
@MainActor
final class DocumentStore {
    struct TabKey: Equatable {
        let id: ObjectIdentifier
        let title: String
        let dirty: Bool
        let active: Bool
        let git: GitChange?
    }

    private(set) var documents = [Document]()
    private(set) var active: Document?
    private var ticket = 0
    private var opening: URL?
    private var lastTabKeys = [TabKey]()

    var onDocumentAdded: (Document) -> Void = { _ in }
    var onActiveChanged: (_ doc: Document?, _ focusEditor: Bool) -> Void = { _, _ in }
    var onTabsChanged: () -> Void = {}
    var onSelectionChanged: () -> Void = {}

    var hasDirtyDocuments: Bool { documents.contains { $0.dirty } }

    func mayCloseAll() -> Bool { documents.allSatisfy { $0.mayClose() } }
    func flushAllAutosaves() { documents.forEach { $0.flushAutosave() } }
    func checkAllDisk() { documents.forEach { $0.checkDisk() } }

    func flushMatching(prefix: [String]) -> Bool {
        documents
            .filter { $0.url.pathComponents.starts(with: prefix) }
            .allSatisfy { $0.flushAutosave() }
    }

    func teardownAll() {
        ticket += 1
        opening = nil
        documents.forEach { $0.teardown() }
    }

    func removeAll() {
        documents.forEach { $0.removeFromSuperview() }
        documents.removeAll()
        lastTabKeys.removeAll()
        show(nil)
    }

    func open(_ url: URL, focusEditor: Bool = true, then: ((Document) -> Void)? = nil) {
        ticket += 1
        let id = ticket
        let resolved = url.resolvingSymlinksInPath()
        opening = nil
        if let doc = documents.first(where: { $0.url == resolved }) {
            show(doc, focusEditor: focusEditor)
            then?(doc)
            return
        }
        opening = resolved
        Document.open(url) { [weak self] doc in
            guard let self, id == self.ticket else { return }
            self.opening = nil
            guard let doc else {
                let detail = PreviewKind(resolved)?.isTextBacked == false
                    ? "请检查文件是否存在并且有读取权限。"
                    : "请确认文件存在、有读取权限，且内容为不含空字节的 UTF-8 文本。"
                _ = Alerts.choose("无法打开 \(url.lastPathComponent)", detail: detail, choices: ["好"])
                return
            }
            self.documents.append(doc)
            doc.changed = { [weak self] in self?.onTabsChanged() }
            doc.selection = { [weak self] in self?.onSelectionChanged() }
            self.onDocumentAdded(doc)
            self.show(doc, focusEditor: focusEditor)
            then?(doc)
        }
    }

    func show(_ doc: Document?, focusEditor: Bool = true) {
        if let active, active !== doc, documents.contains(where: { $0 === active }) {
            active.flushAutosave()
        }
        active = doc
        documents.forEach { $0.isHidden = $0 !== doc }
        onActiveChanged(doc, focusEditor)
    }

    func close(_ doc: Document) {
        guard let index = documents.firstIndex(of: doc), doc.mayClose() else { return }
        documents.remove(at: index)
        doc.teardown()
        doc.removeFromSuperview()
        let next = active === doc ? (documents.isEmpty ? nil : documents[min(index, documents.count - 1)]) : active
        show(next)
    }

    func relocateItems(at path: [String], target: URL?) {
        let destination = target?.resolvingSymlinksInPath()
        func relocated(_ url: URL) -> URL? {
            guard let destination else { return nil }
            return url.pathComponents.dropFirst(path.count).reduce(destination) {
                $0.appendingPathComponent($1)
            }
        }
        if let opening, opening.pathComponents.starts(with: path) {
            ticket += 1
            self.opening = nil
            if let next = relocated(opening) { open(next) }
        }
        let affected = documents.filter { $0.url.pathComponents.starts(with: path) }
        guard !affected.isEmpty else { return }
        let previousIndex = documents.firstIndex { $0 === active } ?? 0
        for doc in affected {
            if let next = relocated(doc.url),
               (doc.preview?.kind.isTextBacked == false) == (PreviewKind(next)?.isTextBacked == false) {
                doc.relocate(to: next)
            } else {
                // A change between binary and text formats requires a fresh open.
                documents.removeAll { $0 === doc }
                doc.teardown()
                doc.removeFromSuperview()
            }
        }
        lastTabKeys.removeAll() // Parent-only renames also change tab tooltips.
        if affected.contains(where: { $0 === active }) {
            if documents.contains(where: { $0 === active }) { show(active) }
            else { show(documents.isEmpty ? nil : documents[min(previousIndex, documents.count - 1)]) }
        } else {
            onTabsChanged()
        }
    }

    func syncTabs(into strip: Strip, git: GitTracker) {
        let keys = documents.map {
            TabKey(
                id: ObjectIdentifier($0),
                title: $0.url.lastPathComponent,
                dirty: $0.dirty,
                active: $0 === active,
                git: git.change(for: $0.url)
            )
        }
        guard keys != lastTabKeys else { return }
        lastTabKeys = keys
        let list = zip(documents, keys).map { doc, key -> Tab in
            let tab = Tab(key.title, icon: fileStyle(doc.url), active: key.active, titleColor: key.git?.color)
            tab.choose.toolTip = [doc.url.path, key.git.map { "Git · " + $0.detail }]
                .compactMap { $0 }.joined(separator: "\n")
            if doc.dirty {
                tab.close.image = symbol("circle.fill", 7)
                tab.close.contentTintColor = .accent
            }
            tab.choose.run = { [weak self, weak doc] in self?.show(doc) }
            tab.close.run = { [weak self, weak doc] in if let doc { self?.close(doc) } }
            return tab
        }
        strip.show(list, active: documents.firstIndex { $0 === active } ?? 0)
    }
}
