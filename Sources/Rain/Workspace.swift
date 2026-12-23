import AppKit

final class Welcome: Pane {
    let word = label("Rain", 36, .fg, .semibold)
    let mark = NSImageView()
    let project = Action("macwindow.badge.plus", "打开新项目", 11)
    let open = Action("folder", "打开文件夹")
    let terminal = Action("terminal", "新建终端")
    private var rows = [(button: Action, key: NSTextField)]()

    init() {
        super.init(.bg)
        mark.image = symbol("cloud.rain.fill", 36)
        mark.contentTintColor = .accent
        add(mark, word)
        for (button, title, shortcut) in [(project, "打开新项目", "⌘ N"), (open, "打开文件夹", "⌘ O"),
                                          (terminal, "新建终端", "⌘ T")] {
            button.attributedTitle = NSAttributedString(
                string: "   " + title,
                attributes: [.foregroundColor: NSColor.fg, .font: NSFont.systemFont(ofSize: FontSize.ui)]
            )
            button.imagePosition = .imageLeading
            button.alignment = .left
            button.contentTintColor = .accent
            let keyLabel = label(shortcut, FontSize.tab, .muted, .medium)
            keyLabel.alignment = .right
            rows.append((button, keyLabel))
            add(button, keyLabel)
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        let x = bounds.midX
        let rowsHeight = CGFloat(rows.count) * 38 - 6
        let header: CGFloat = bounds.height >= rowsHeight + 68 ? 68 : 0
        mark.isHidden = header == 0
        word.isHidden = header == 0
        let y = max(0, (bounds.height - header - rowsHeight) / 2)
        mark.place(x - 64, y + 5, 40, 40)
        word.place(x - 16, y, 100, 46)
        for (i, row) in rows.enumerated() {
            let top = y + header + CGFloat(i) * 38
            row.button.place(x - 116, top, 160, 32)
            row.key.place(x + 48, top + 6, 68, 20)
        }
    }
}

final class FolderButton: Action {
    override func draw(_ dirtyRect: NSRect) {
        cell?.draw(withFrame: bounds.insetBy(dx: 10, dy: 0), in: self)
    }
}

final class Workspace: Pane {
    enum ProjectDestination { case currentWindow, newWindow }

    private enum Metrics {
        static let topBar: CGFloat = 44
        static let bottomBar: CGFloat = 26
        static let rule: CGFloat = 1
        static let chromeHeight: CGFloat = topBar + rule + rule + bottomBar
        static let contentTop: CGFloat = topBar + rule
        static let bottomTotal: CGFloat = bottomBar + rule
        static let editorBodyTop: CGFloat = Tab.height + 28
        static let minSidebar: CGFloat = 155
        static let minRightPane: CGFloat = 530
        static let minEditor: CGFloat = 125
        static let minTerminal: CGFloat = 145
    }

    private struct TabKey: Equatable {
        let id: ObjectIdentifier
        let title: String
        let dirty: Bool
        let active: Bool
        let git: GitChange?
    }

    private static let projectKey = "lastFolder"

    let top = Pane(.bar)
    let bottom = Pane(.bar)
    let sidebar = Explorer()
    let console = Console()
    let topRule = Pane(.border)
    let sideRule = Pane(.border)
    let bottomRule = Pane(.border)
    let splitRule = Pane(.border)
    let sideHandle = Divider()
    let horizontal = Divider()
    let sideButton = Action("sidebar.left", "切换侧边栏  ⌘B", 15)
    let panelButton = Action("rectangle.bottomthird.inset.filled", "切换终端  ⌘J", 15)
    let folderButton = FolderButton("folder", "打开文件夹  ⌘O", 13, .fg)
    let editor = Pane(.bg)
    let welcome = Welcome()
    let tabs = Strip()
    let tabBG = Pane(.bar)
    let path = label("", FontSize.status, .muted)
    let status = label("", FontSize.status, .muted)
    let detail = label("", FontSize.status, .muted)
    let dot = NSImageView()

    var documents = [Document]()
    var active: Document?
    var folder: URL? { sidebar.root?.url }
    var sideWidth: CGFloat = 228
    var ratio: CGFloat = 0.45
    var expanded = false
    var openPanel: (ProjectDestination) -> Void = { _ in }

    private let preferences: UserDefaults
    private var ticket = 0
    private var opening: URL?
    private var lastTabKeys = [TabKey]()

    init(preferences: UserDefaults = .standard) {
        self.preferences = preferences
        super.init(.bg)

        add(top, sidebar, editor, console, bottom, topRule, sideRule, bottomRule, splitRule, sideHandle, horizontal)
        top.add(sideButton, panelButton, folderButton)
        bottom.add(dot, status, detail)
        dot.image = symbol("circle.fill", 7)
        dot.contentTintColor = .accent
        detail.alignment = .right

        folderButton.imagePosition = .imageLeading
        folderButton.imageHugsTitle = true
        folderButton.imageScaling = .scaleNone
        folderButton.lineBreakMode = .byTruncatingMiddle
        folderButton.resting = NSColor(0x323844)
        editor.add(tabBG, tabs, path, welcome)

        sidebar.prepareCopy = { [weak self] entry in
            guard let self else { return false }
            let target = entry.url.resolvingSymlinksInPath().pathComponents
            return documents
                .filter { $0.url.pathComponents.starts(with: target) }
                .allSatisfy { $0.flushAutosave() }
        }
        sidebar.prepareChange = { [weak self] entry in
            guard let self else { return false }
            let path = self.itemPath(entry)
            return documents.filter { $0.url.pathComponents.starts(with: path) }
                .allSatisfy { $0.flushAutosave() }
        }
        sidebar.didChange = { [weak self] entry, target in self?.itemChanged(entry, target: target) }
        sidebar.picked = { [weak self] url in self?.openFile(url) }
        sidebar.gitChanged = { [weak self] in self?.updateTabs() }

        for button in [folderButton, welcome.open] {
            button.run = { [weak self] in self?.openPanel(.currentWindow) }
        }
        welcome.project.run = { [weak self] in self?.openPanel(.newWindow) }
        for button in [panelButton, console.hide] {
            button.run = { [weak self] in self?.toggleTerminal() }
        }
        sideButton.run = { [weak self] in self?.toggleSidebar() }
        welcome.terminal.run = { [weak self] in self?.newShell() }
        console.zoom.run = { [weak self] in self?.maximize() }
        console.update = { [weak self] in self?.updateStatus() }

        sideHandle.drag = { [weak self] x in
            self?.sideWidth = max(Metrics.minSidebar, x)
            self?.needsLayout = true
        }
        horizontal.vertical = false
        horizontal.drag = { [weak self] y in
            guard let self else { return }
            let span = max(1, bounds.height - Metrics.chromeHeight)
            ratio = min(0.86, max(0.14, (bounds.height - Metrics.bottomTotal - y) / span))
            needsLayout = true
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = bounds.height
        let x = sidebar.isHidden ? 0 : min(sideWidth, w - Metrics.minRightPane)
        let content = h - Metrics.chromeHeight
        let right = w - x
        let term = console.isHidden ? 0 : (expanded ? content : min(content - Metrics.minEditor, max(Metrics.minTerminal, round(content * ratio))))
        let edit = content - term

        top.place(0, 0, w, Metrics.topBar)
        sideButton.place(w - 45, 7, 31, 30)
        panelButton.place(w - 82, 7, 31, 30)
        let box = min(w * 0.4, max(195, folderButton.intrinsicContentSize.width + 44))
        folderButton.place((w - box) / 2, 7, box, 30)
        topRule.place(0, Metrics.topBar, w, Metrics.rule)

        sidebar.place(0, Metrics.contentTop, x, content)
        sideRule.place(x - 1, Metrics.contentTop, 1, content)
        sideHandle.place(x - 3, Metrics.contentTop, 6, content)
        sideHandle.isHidden = sidebar.isHidden

        editor.isHidden = expanded
        if !expanded {
            editor.place(x, Metrics.contentTop, right, edit)
            tabBG.place(0, 0, right, Tab.height)
            tabs.place(0, 0, right, Tab.height)
            path.place(15, Tab.height + 5, right - 32, 19)
            active?.place(0, Metrics.editorBodyTop, right, edit - Metrics.editorBodyTop)
            welcome.place(0, 0, right, edit)
        }

        horizontal.isHidden = expanded || console.isHidden
        splitRule.isHidden = horizontal.isHidden
        horizontal.place(x, Metrics.contentTop - 3 + edit, right, 7)
        splitRule.place(x, Metrics.contentTop - 1 + edit, right, 1)
        if !console.isHidden { console.place(x, Metrics.contentTop + edit, right, term) }

        bottomRule.place(0, h - Metrics.bottomTotal, w, Metrics.rule)
        bottom.place(0, h - Metrics.bottomBar, w, Metrics.bottomBar)
        dot.place(14, 8, 9, 9)
        status.place(29, 4, w - 352, 18)
        detail.place(w - 320, 4, 306, 18)
    }

    // MARK: - Project & shell lifecycle

    static func accessibleDirectory(_ url: URL) -> Bool {
        guard url.isFileURL else { return false }
        let fm = FileManager.default
        var isDirectory: ObjCBool = false
        return fm.fileExists(atPath: url.path, isDirectory: &isDirectory)
            && isDirectory.boolValue
            && fm.isReadableFile(atPath: url.path)
            && fm.isExecutableFile(atPath: url.path)
    }

    func restoreLastProject() {
        let saved = preferences.string(forKey: Self.projectKey)
        let url = saved.flatMap { path -> URL? in
            guard path.hasPrefix("/") else { return nil }
            let candidate = URL(fileURLWithPath: path, isDirectory: true)
            return Self.accessibleDirectory(candidate) ? candidate : nil
        }
        // An unmounted drive may become available again. Never fall back to another project.
        begin(url)
    }

    private func begin(_ url: URL?) {
        if let url {
            sidebar.show(url)
            preferences.set(url.path, forKey: Self.projectKey)
        }
        console.folder = url
        folderButton.attributedTitle = NSAttributedString(
            string: "  " + (url?.lastPathComponent ?? "打开文件夹"),
            attributes: [.font: NSFont.systemFont(ofSize: FontSize.ui, weight: .medium), .foregroundColor: NSColor.fg]
        )
        folderButton.toolTip = ["打开文件夹  ⌘O", url?.path].compactMap { $0 }.joined(separator: "\n")
        window?.title = url?.lastPathComponent ?? "Rain"
        needsLayout = true
        layoutSubtreeIfNeeded()
        newShell()
    }

    func changeProject(_ url: URL) {
        guard Self.accessibleDirectory(url),
              url.resolvingSymlinksInPath().path != folder?.resolvingSymlinksInPath().path else { return }
        if console.hasRunningTasks,
           prompt("切换文件夹？", "当前窗口的终端和运行中的任务都会停止。其他项目窗口不受影响。",
                  ["切换并停止", "取消"]) != 0 { return }
        guard mayClose() else { return }
        shutdown()
        documents.forEach { $0.removeFromSuperview() }
        documents.removeAll()
        show(nil)
        sidebar.isHidden = false
        begin(url)
    }

    func shutdown() {
        ticket += 1
        opening = nil
        documents.forEach { $0.teardown() }
        sidebar.root?.clearWatchesRecursively()
        sidebar.git.reset()
        console.stopAll(quitting: true)
    }

    func mayClose() -> Bool { documents.allSatisfy { $0.mayClose() } }

    func newShell() {
        console.isHidden = false
        needsLayout = true
        layoutSubtreeIfNeeded()
        console.start()
    }

    func toggleSidebar() {
        sidebar.isHidden.toggle()
        needsLayout = true
    }

    func toggleTerminal() {
        console.isHidden.toggle()
        expanded = false
        adjust(focusTerminal: !console.isHidden)
        layoutSubtreeIfNeeded()
    }

    func maximize() {
        console.isHidden = false
        expanded.toggle()
        adjust(focusTerminal: true)
    }

    func adjust(focusTerminal: Bool = true) {
        needsLayout = true
        console.zoom.image = symbol(expanded ? "chevron.down" : "chevron.up")
        if console.isHidden || !focusTerminal {
            window?.makeFirstResponder(active?.focusView)
        } else {
            window?.makeFirstResponder(console.current)
        }
    }

    // MARK: - Documents & tabs

    // Resolve the parent only. Renaming or trashing a symlink leaves its target intact.
    private func itemPath(_ entry: Entry) -> [String] {
        entry.url.deletingLastPathComponent().resolvingSymlinksInPath().pathComponents + [entry.url.lastPathComponent]
    }

    private func itemChanged(_ entry: Entry, target: URL?) {
        let path = itemPath(entry)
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
            if let next = relocated(opening) { openFile(next) }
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
            updateTabs()
        }
    }

    func openFile(_ url: URL) {
        ticket += 1
        let id = ticket
        let resolved = url.resolvingSymlinksInPath()
        opening = nil
        if let doc = documents.first(where: { $0.url == resolved }) {
            show(doc)
            return
        }
        opening = resolved
        Document.open(url) { [weak self] doc in
            guard let self, id == ticket else { return }
            opening = nil
            guard let doc else {
                let detail = PreviewKind(resolved)?.isTextBacked == false
                    ? "请检查文件是否存在并且有读取权限。"
                    : "请检查文件类型和读取权限。源码编辑支持不超过 4 MB 的 UTF-8 文本。"
                _ = prompt("无法打开 \(url.lastPathComponent)", detail, ["好"])
                return
            }
            documents.append(doc)
            sidebar.git.discover(from: doc.url.deletingLastPathComponent())
            editor.add(doc)
            doc.changed = { [weak self] in self?.updateTabs() }
            doc.selection = { [weak self] in self?.updateStatus() }
            show(doc)
        }
    }

    func show(_ doc: Document?) {
        if let active, active !== doc, documents.contains(where: { $0 === active }) {
            active.flushAutosave()
        }
        active = doc
        expanded = false
        adjust(focusTerminal: doc == nil)
        documents.forEach { $0.isHidden = $0 !== doc }
        welcome.isHidden = doc != nil
        updateTabs()
        needsLayout = true
        layoutSubtreeIfNeeded()
        if let doc {
            doc.becameVisible()
            window?.makeFirstResponder(doc.focusView)
        }
    }

    func updateTabs() {
        let keys = documents.map {
            TabKey(id: ObjectIdentifier($0), title: $0.url.lastPathComponent, dirty: $0.dirty,
                   active: $0 === active, git: sidebar.git.change(for: $0.url))
        }
        if keys != lastTabKeys {
            lastTabKeys = keys
            let list = zip(documents, keys).map { doc, key -> Tab in
                let tab = Tab(key.title, icon: fileStyle(doc.url), active: key.active, titleColor: key.git?.color)
                tab.choose.toolTip = [doc.url.path, key.git.map { "Git · " + $0.detail }].compactMap { $0 }.joined(separator: "\n")
                if doc.dirty {
                    tab.close.image = symbol("circle.fill", 7)
                    tab.close.contentTintColor = .accent
                }
                tab.choose.run = { [weak self, weak doc] in self?.show(doc) }
                tab.close.run = { [weak self, weak doc] in if let doc { self?.close(doc) } }
                return tab
            }
            tabs.show(list, active: documents.firstIndex { $0 === active } ?? 0)
        }

        if let active {
            var parts = active.url.pathComponents
            if let folder {
                let rootParts = folder.resolvingSymlinksInPath().pathComponents
                if parts.starts(with: rootParts) {
                    parts.removeFirst(max(0, rootParts.count - 1))
                }
            }
            let notice = active.saveNotice
            path.stringValue = (notice.isEmpty ? "" : notice + "   ·   ") + parts.joined(separator: "   ›   ")
            path.textColor = active.warning ? NSColor(0xefb986) : .muted
        } else {
            path.stringValue = ""
        }
        updateStatus()
    }

    func updateStatus() {
        var summary = "Rain     /     \(folder?.lastPathComponent ?? "~")"
        if let url = active?.url ?? folder, let git = sidebar.git.status(for: url) {
            summary += "     ·     Git  " + git.branch
            if git.count > 0 { summary += "  (\(git.count) 项变更)" }
            dot.contentTintColor = git.count > 0 ? NSColor(0xe9bd78) : NSColor(0x87ce91)
            status.toolTip = summary
        } else {
            dot.contentTintColor = .accent
            status.toolTip = nil
        }
        status.stringValue = summary + "     ·     \(console.shells.count) 个终端"
        detail.stringValue = active?.status ?? "\(console.current?.program ?? "")      UTF-8"
        window?.isDocumentEdited = documents.contains { $0.dirty }
    }

    func close(_ doc: Document) {
        guard let index = documents.firstIndex(of: doc), doc.mayClose() else { return }
        documents.remove(at: index)
        doc.teardown()
        doc.removeFromSuperview()
        let next = active === doc ? (documents.isEmpty ? nil : documents[min(index, documents.count - 1)]) : active
        show(next)
    }

    func closeTab() {
        if !console.isHidden, let current = console.current, window?.firstResponder === current || active == nil {
            console.close(current)
        } else if let active {
            close(active)
        }
    }
}
