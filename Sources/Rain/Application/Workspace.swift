import AppCore
import AppKit

final class Workspace: Pane {
    enum ProjectDestination { case currentWindow, newWindow }

    private enum Metrics {
        static let topBar: CGFloat = 32
        static let bottomBar: CGFloat = 26
        static let rule: CGFloat = 1
        static let chromeHeight: CGFloat = topBar + rule + rule + bottomBar
        static let contentTop: CGFloat = topBar + rule
        static let bottomTotal: CGFloat = bottomBar + rule
        static let editorBodyTop: CGFloat = Tab.height + 28
        static let minRightPane: CGFloat = 530
        static let minEditorLayout: CGFloat = 125
    }

    private static let projectKey = "lastFolder"

    let top = Pane(.bar)
    let bottom = Pane(.bar)
    let sidebar = Explorer()
    let search = ProjectSearchView()
    let console = Console()
    let topRule = Pane(.border)
    let sideRule = Pane(.border)
    let bottomRule = Pane(.border)
    let splitRule = Pane(.border)
    let sideHandle = ResizeDivider(orientation: .horizontal)
    let horizontal = ResizeDivider(orientation: .vertical)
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
    private let stocks = StockStrip()
    let dot = NSImageView()

    let store = DocumentStore()
    var documents: [Document] { store.documents }
    var active: Document? { store.active }
    var folder: URL? { sidebar.root?.url }

    private var filesLayout = SidebarLayout(minimumWidth: 155, preferredWidth: 228)
    private var searchLayout = SidebarLayout(minimumWidth: 260, preferredWidth: 350)
    private(set) var showingSearch = false
    private var sideLayout: SidebarLayout {
        get { showingSearch ? searchLayout : filesLayout }
        set {
            if showingSearch { searchLayout = newValue }
            else { filesLayout = newValue }
            updateSidebar()
        }
    }
    private var terminalLayout = TerminalLayout() {
        didSet {
            needsLayout = true
            guard oldValue.mode != terminalLayout.mode else { return }
            console.isHidden = terminalLayout.mode == .hidden
            console.needsLayout = true
            console.zoom.image = symbol(terminalLayout.mode == .expanded ? "chevron.down" : "chevron.up")
        }
    }
    var openPanel: (ProjectDestination) -> Void = { _ in }
    private let preferences: UserDefaults

    init(preferences: UserDefaults = .standard) {
        self.preferences = preferences
        super.init(.bg)

        add(top, sidebar, search, editor, console, bottom, topRule, sideRule, bottomRule, splitRule, sideHandle, horizontal)
        search.workspace = self
        top.add(sideButton, panelButton, folderButton)
        bottom.add(dot, status, detail, stocks)
        stocks.countChanged = { [weak self] in self?.needsLayout = true }
        dot.image = symbol("circle.fill", 7)
        dot.contentTintColor = .accent
        detail.alignment = .right

        folderButton.imagePosition = .imageLeading
        folderButton.imageHugsTitle = true
        folderButton.imageScaling = .scaleNone
        folderButton.lineBreakMode = .byTruncatingMiddle
        folderButton.resting = NSColor(0x323844)
        editor.clipsToBounds = true
        editor.add(tabBG, tabs, path, welcome)

        wireStore()
        wireSidebar()
        wireControls()
        wireDividers()
    }

    required init?(coder: NSCoder) { fatalError() }

    private func wireStore() {
        store.onDocumentAdded = { [weak self] doc in
            guard let self else { return }
            sidebar.git.discover(from: doc.url.deletingLastPathComponent())
            editor.add(doc)
        }
        store.onActiveChanged = { [weak self] doc, focusEditor in
            guard let self else { return }
            if terminalLayout.mode == .expanded { terminalLayout.mode = .split }
            welcome.isHidden = doc != nil
            updateTabs()
            needsLayout = true
            layoutSubtreeIfNeeded()
            if let doc {
                doc.becameVisible()
                // A tree click keeps ⌘C on the row, even if loading finishes after a terminal click.
                if focusEditor { window?.makeFirstResponder(doc.focusView) }
            } else if !console.isHidden {
                window?.makeFirstResponder(console.current)
            }
        }
        store.onTabsChanged = { [weak self] in self?.updateTabs() }
        store.onSelectionChanged = { [weak self] in self?.updateStatus() }
    }

    private func wireSidebar() {
        sidebar.prepareCopy = { [weak self] entry in
            self?.store.flushMatching(prefix: entry.url.resolvingSymlinksInPath().pathComponents) ?? false
        }
        sidebar.prepareChange = { [weak self] entry in
            guard let self else { return false }
            return store.flushMatching(prefix: itemPath(entry))
        }
        sidebar.didChange = { [weak self] entry, target in
            guard let self else { return }
            store.relocateItems(at: itemPath(entry), target: target)
        }
        sidebar.picked = { [weak self] url, focusEditor in
            self?.openFile(url, focusEditor: focusEditor)
        }
        sidebar.gitChanged = { [weak self] in self?.updateTabs() }
    }

    private func wireControls() {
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
    }

    private func wireDividers() {
        var sideStart = sideLayout
        sideHandle.begin = { [weak self] in
            guard let self else { return }
            sideStart = sideLayout
        }
        sideHandle.dragX = { [weak self] x in
            guard let self else { return }
            sideLayout = sideStart.dragged(to: x, in: bounds.width - Metrics.minRightPane)
        }
        var termStart = terminalLayout
        for handle in [horizontal, console.leftHandle, console.rightHandle] {
            handle.begin = { [weak self] in
                guard let self else { return }
                termStart = terminalLayout
            }
            handle.dragDeltaY = { [weak self] delta in
                guard let self else { return }
                let next = termStart.dragged(by: delta, in: bounds.height - Metrics.chromeHeight)
                let previous = terminalLayout.mode
                terminalLayout = next
                guard previous != next.mode else { return }
                if next.mode == .hidden {
                    window?.makeFirstResponder(active?.focusView)
                } else if previous == .hidden || next.mode == .expanded {
                    window?.makeFirstResponder(console.current)
                }
            }
        }
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = bounds.height
        let x = sideLayout.width(in: w - Metrics.minRightPane)
        let content = h - Metrics.chromeHeight
        let right = w - x
        let term = terminalLayout.height(in: content)
        let edit = content - term

        top.place(0, 0, w, Metrics.topBar)
        let buttonY = (Metrics.topBar - 24) / 2
        sideButton.place(w - 45, buttonY, 31, 24)
        panelButton.place(w - 82, buttonY, 31, 24)
        let box = min(w * 0.4, max(195, folderButton.intrinsicContentSize.width + 44))
        folderButton.place((w - box) / 2, buttonY, box, 24)
        topRule.place(0, Metrics.topBar, w, Metrics.rule)

        if !sidebar.isHidden { sidebar.place(0, Metrics.contentTop, x, content) }
        if !search.isHidden { search.place(0, Metrics.contentTop, x, content) }
        sideRule.isHidden = x == 0
        sideRule.place(x - 1, Metrics.contentTop, 1, content)
        sideHandle.place(max(0, x - 3), Metrics.contentTop, x == 0 ? 9 : 6, content)

        editor.isHidden = terminalLayout.mode == .expanded
        if !editor.isHidden {
            let layoutHeight = max(Metrics.minEditorLayout, edit)
            editor.place(x, Metrics.contentTop, right, edit)
            tabBG.place(0, 0, right, Tab.height)
            tabs.place(0, 0, right, Tab.height)
            path.place(15, Tab.height + 5, right - 32, 19)
            active?.place(0, Metrics.editorBodyTop, right, layoutHeight - Metrics.editorBodyTop)
            welcome.place(0, 0, right, layoutHeight)
        }

        // Keep the bottom edge draggable when the console itself is hidden.
        splitRule.isHidden = terminalLayout.mode != .split
        let inset: CGFloat = editor.isHidden ? 0 : 3
        horizontal.place(x, Metrics.contentTop + edit - inset, right, 4 + inset)
        splitRule.place(x, Metrics.contentTop - 1 + edit, right, 1)
        if !console.isHidden { console.place(x, Metrics.contentTop + edit, right, term) }

        bottomRule.place(0, h - Metrics.bottomTotal, w, Metrics.rule)
        bottom.place(0, h - Metrics.bottomBar, w, Metrics.bottomBar)
        dot.place(14, 8, 9, 9)
        let width = stocks.width(available: w - 640)
        stocks.place(w - 330 - width, 0, width, Metrics.bottomBar)
        status.place(29, 4, w - 352 - width - (width > 0 ? 20 : 0), 18)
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
           !Alerts.confirm(
               "切换文件夹？",
               detail: "当前窗口的终端和运行中的任务都会停止。其他项目窗口不受影响。",
               action: "切换并停止"
           ) { return }
        guard mayClose() else { return }
        shutdown()
        store.removeAll()
        sideLayout.collapsed = false
        begin(url)
    }

    func shutdown() {
        search.dismiss(reset: true)
        store.teardownAll()
        sidebar.teardown()
        console.stopAll(quitting: true)
    }

    func mayClose() -> Bool { store.mayCloseAll() }

    func newShell() {
        if terminalLayout.mode == .hidden { terminalLayout.mode = .split }
        needsLayout = true
        layoutSubtreeIfNeeded()
        console.start()
    }

    func toggleSidebar() {
        if !search.isHidden { search.dismiss(); return }
        sideLayout.collapsed.toggle()
    }

    func showSearchPanel(_ visible: Bool) {
        showingSearch = visible
        if visible { searchLayout.collapsed = false }
        updateSidebar()
    }

    private func updateSidebar() {
        let collapsed = sideLayout.collapsed
        if collapsed, let focus = window?.firstResponder as? NSView,
           focus.isDescendant(of: sidebar) || focus.isDescendant(of: search) {
            let target = editor.isHidden ? nil : active?.focusView
            window?.makeFirstResponder(target ?? (console.isHidden ? nil : console.current))
        }
        sidebar.isHidden = showingSearch || collapsed
        search.isHidden = !showingSearch || collapsed
        needsLayout = true
    }

    func toggleTerminal() {
        terminalLayout.mode = terminalLayout.mode == .hidden ? .split : .hidden
        window?.makeFirstResponder(console.isHidden ? active?.focusView : console.current)
        layoutSubtreeIfNeeded()
    }

    func maximize() {
        terminalLayout.mode = terminalLayout.mode == .expanded ? .split : .expanded
        window?.makeFirstResponder(console.current)
    }

    // MARK: - Documents, search & status

    // Resolve the parent only. Renaming or trashing a symlink leaves its target intact.
    private func itemPath(_ entry: Entry) -> [String] {
        entry.url.deletingLastPathComponent().resolvingSymlinksInPath().pathComponents + [entry.url.lastPathComponent]
    }

    func showSource(_ doc: Document) {
        if terminalLayout.mode == .expanded || active !== doc { store.show(doc) }
        if doc.preview?.showing == true { doc.preview?.toggle() }
        window?.makeFirstResponder(doc.text)
    }

    func showProjectSearch(replacing: Bool) {
        guard folder != nil else { return }
        var selection: String?
        if let doc = active, window?.firstResponder === doc.text {
            let range = doc.text.selectedRange()
            if range.length > 0 && range.length <= 512 {
                let selected = (doc.text.string as NSString).substring(with: range)
                if !selected.contains(where: \.isNewline) { selection = selected }
            }
        }
        search.present(replacing: replacing, selection: selection)
    }

    func openFile(_ url: URL, focusEditor: Bool = true, then: ((Document) -> Void)? = nil) {
        store.open(url, focusEditor: focusEditor, then: then)
    }

    func updateTabs() {
        store.syncTabs(into: tabs, git: sidebar.git)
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
        window?.isDocumentEdited = store.hasDirtyDocuments
    }

    func closeTab() {
        if !console.isHidden, let current = console.current, window?.firstResponder === current || active == nil {
            console.close(current)
        } else if let active {
            store.close(active)
        }
    }
}
