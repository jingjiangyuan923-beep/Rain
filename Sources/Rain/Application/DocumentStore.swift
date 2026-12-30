import AppCore
import AppKit
import RainKit

/// Owns the open documents, asynchronous selection and path relocation.
@MainActor
final class DocumentStore {
    private struct OpenRequest {
        let url: URL
        let shouldFocus: () -> Bool
        let then: ((Document) -> Void)?
    }

    private(set) var documents = [Document]()
    private(set) var active: Document?
    private var loading: Task<Void, Never>?
    private var opening: OpenRequest? {
        didSet {
            if opening?.url != oldValue?.url {
                loading?.cancel()
                loading = nil
            }
        }
    }

    var onDocumentAdded: (Document) -> Void = { _ in }
    var onDocumentsChanged: () -> Void = {}
    var onActiveChanged: (_ doc: Document?, _ focusEditor: Bool) -> Void = { _, _ in }
    var onTabsChanged: () -> Void = {}
    var onSelectionChanged: () -> Void = {}

    var hasDirtyDocuments: Bool { documents.contains { $0.dirty } }

    func mayCloseAll() -> Bool { documents.allSatisfy { $0.mayClose() } }
    // Switching windows does not need to wait for disk writes. Close and rename still flush.
    func autosaveAll() { documents.forEach { $0.autosave() } }
    func checkAllDisk() { documents.forEach { $0.checkDisk() } }

    func flushMatching(prefix: [String]) -> Bool {
        documents
            .filter { $0.url.pathComponents.starts(with: prefix) }
            .allSatisfy { $0.flushAutosave() }
    }

    func teardownAll() {
        opening = nil
        documents.forEach { $0.teardown() }
    }

    func removeAll() {
        documents.forEach { $0.removeFromSuperview() }
        documents.removeAll()
        onDocumentsChanged()
        show(nil)
    }

    func open(_ url: URL, shouldFocus: @escaping () -> Bool = { true }, then: ((Document) -> Void)? = nil) {
        let resolved = url.resolvingSymlinksInPath()
        if let doc = documents.first(where: { $0.url == resolved }) {
            opening = nil
            show(doc, focusEditor: shouldFocus())
            then?(doc)
            return
        }
        // A double click can change the focus request while the first click is still loading.
        opening = OpenRequest(url: resolved, shouldFocus: shouldFocus, then: then)
        guard loading == nil else { return }
        loading = Task { [weak self] in
            let content = await DocumentContent.load(resolved)
            guard !Task.isCancelled, let self, let request = self.opening else { return }
            self.loading = nil
            self.opening = nil
            guard let content else {
                let detail = PreviewKind(resolved)?.usesFilePreview == true
                    ? "请检查文件是否存在并且有读取权限。"
                    : "请确认文件存在、有读取权限，且内容为不含空字节的 UTF-8 文本。"
                _ = Alerts.choose("无法打开 \(url.lastPathComponent)", detail: detail, choices: ["好"])
                return
            }
            let doc = Document(resolved, content: content)
            self.documents.append(doc)
            doc.changed = { [weak self] in self?.onTabsChanged() }
            doc.selection = { [weak self] in self?.onSelectionChanged() }
            self.onDocumentAdded(doc)
            self.show(doc, focusEditor: request.shouldFocus())
            request.then?(doc)
        }
    }

    func show(_ doc: Document?, focusEditor: Bool = true) {
        if let active, active !== doc, documents.contains(where: { $0 === active }) {
            active.autosave()
            active.isHidden = true
        }
        active = doc
        doc?.isHidden = false
        onActiveChanged(doc, focusEditor)
    }

    func close(_ doc: Document) {
        guard let index = documents.firstIndex(of: doc), doc.mayClose() else { return }
        documents.remove(at: index)
        doc.teardown()
        doc.removeFromSuperview()
        onDocumentsChanged()
        if active === doc {
            show(documents.isEmpty ? nil : documents[min(index, documents.count - 1)])
        } else {
            onTabsChanged()
        }
    }

    func relocateItems(at path: [String], target: URL?) {
        let destination = target?.resolvingSymlinksInPath()
        func relocated(_ url: URL) -> URL? {
            guard let destination else { return nil }
            return url.pathComponents.dropFirst(path.count).reduce(destination) {
                $0.appendingPathComponent($1)
            }
        }
        if let opening, opening.url.pathComponents.starts(with: path) {
            self.opening = nil
            if let next = relocated(opening.url) { open(next, shouldFocus: opening.shouldFocus) }
        }
        let affected = documents.filter { $0.url.pathComponents.starts(with: path) }
        guard !affected.isEmpty else { return }
        let previousIndex = documents.firstIndex { $0 === active } ?? 0
        for doc in affected {
            if let next = relocated(doc.url), doc.canRelocate(to: next) {
                doc.relocate(to: next)
            } else {
                // Changing the document's backing type requires a fresh open.
                documents.removeAll { $0 === doc }
                doc.teardown()
                doc.removeFromSuperview()
            }
        }
        onDocumentsChanged()
        if affected.contains(where: { $0 === active }) {
            if documents.contains(where: { $0 === active }) { show(active) }
            else { show(documents.isEmpty ? nil : documents[min(previousIndex, documents.count - 1)]) }
        } else {
            onTabsChanged()
        }
    }

    func syncTabs(into strip: Strip, git: GitTracker) {
        let states = documents.map { doc in
            let change = git.change(for: doc.url)
            return TabState(
                id: ObjectIdentifier(doc), title: doc.url.lastPathComponent,
                active: doc === active, dirty: doc.dirty, titleColor: change?.color,
                toolTip: doc.url.path + (change.map { "\nGit · " + $0.detail } ?? "")
            )
        }
        strip.sync(states) { index in
            let doc = documents[index]
            let tab = Tab(states[index].title, icon: fileStyle(doc.url))
            tab.choose.run = { [weak self, weak doc] in
                guard let self, let doc else { return }
                // A slow file open must not override a newer, explicit tab selection.
                self.opening = nil
                self.show(doc)
            }
            tab.close.run = { [weak self, weak doc] in if let doc { self?.close(doc) } }
            return tab
        }
    }
}
