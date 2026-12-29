import AppCore
import AppKit
import RainKit

final class Workspace: Pane {
    enum ProjectDestination { case currentWindow, newWindow }

    private static let editorBodyTop: CGFloat = Tab.height + PathBar.height
    private static let projectKey = "lastFolder"
    private static let branchIcon = symbol("arrow.triangle.branch", 12)
    private static let folderIcon = symbol("folder", 12)

    let top = Pane(.bar)
    let bottom = Pane(.bar)
    let sidebar = Explorer()
    let search = ProjectSearchView()
    let console = Console()
    let sideRule = Pane(.border)
    let bottomRule = Pane(.border)
    let splitRule = Pane(.border)
    let sideHandle = ResizeDivider(orientation: .horizontal)
    let horizontal = ResizeDivider(orientation: .vertical)
    let sideButton = Action("sidebar.left", "切换侧边栏  ⌘B", 15)
    let panelButton = Action("rectangle.bottomthird.inset.filled", "切换终端  ⌘J", 15)
    let folderButton = FolderButton("folder", "打开文件夹  ⌘O", 13)
    let editor = EditorPane()
    let welcome = Welcome()
    let tabs = Strip()
    let tabBG = Pane(.bar)
    private let pathBar = PathBar()
    let status = label("", FontSize.status, .muted)
    let detail = label("", FontSize.status, .muted)
    private let stocks = StockStrip()
    private let statusIcon = NSImageView()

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

        add(top, sidebar, search, editor, console, bottom, sideRule, bottomRule, splitRule, sideHandle, horizontal)
        search.workspace = self
        top.add(sideButton, panelButton, folderButton)
        bottom.add(statusIcon, status, detail, stocks)
        stocks.countChanged = { [weak self] in self?.needsLayout = true }
        statusIcon.contentTintColor = .muted
        detail.alignment = .right

        folderButton.imagePosition = .imageLeading
        folderButton.imageHugsTitle = true
        folderButton.imageScaling = .scaleNone
        folderButton.lineBreakMode = .byTruncatingMiddle
        editor.clipsToBounds = true
        editor.add(tabBG, tabs, pathBar, welcome)
        editor.openFile = { [weak self] url in self?.openFile(url) }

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
        store.onDocumentsChanged = { [weak self] in
            self?.syncGitRepositories()
        }
        store.onActiveChanged = { [weak self] doc, focusEditor in
            guard let self else { return }
            sidebar.cancelImportPreview()
            if terminalLayout.mode == .expanded { terminalLayout.mode = .split }
            welcome.isHidden = doc != nil
            updateTabs()
            needsLayout = true
            layoutSubtreeIfNeeded()
            if let doc {
                doc.becameVisible()
                if focusEditor { window?.makeFirstResponder(doc.focusView) }
            } else if !console.isHidden {
                window?.makeFirstResponder(console.current)
            }
        }
        store.onTabsChanged = { [weak self] in self?.updateTabs() }
        store.onSelectionChanged = { [weak self] in self?.updateDetail() }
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
            sideLayout = sideStart.dragged(to: x, in: bounds.width - WorkspaceMetrics.minimumMainWidth)
        }
        var termStart = terminalLayout
        for handle in [horizontal, console.leftHandle, console.rightHandle] {
            handle.begin = { [weak self] in
                guard let self else { return }
                termStart = terminalLayout
            }
            handle.dragDeltaY = { [weak self] delta in
                guard let self else { return }
                let next = termStart.dragged(by: delta, in: bounds.height - WorkspaceMetrics.chromeHeight)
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
        let topBar = WorkspaceMetrics.topBarHeight
        let bottomBar = WorkspaceMetrics.bottomBarHeight
        let rule = WorkspaceMetrics.rule
        let x = sideLayout.width(in: w - WorkspaceMetrics.minimumMainWidth)
        let content = h - WorkspaceMetrics.chromeHeight
        let right = w - x
        let term = terminalLayout.height(in: content)
        let edit = content - term

        top.place(0, 0, w, topBar)
        let toolbar = ToolbarLayout(width: w, height: topBar, folderTitleWidth: folderButton.intrinsicContentSize.width)
        sideButton.place(toolbar.sidebarToggle)
        panelButton.place(toolbar.terminalToggle)
        folderButton.place(toolbar.folder)

        if !sidebar.isHidden { sidebar.place(0, topBar, x, content) }
        if !search.isHidden { search.place(0, topBar, x, content) }
        sideRule.isHidden = x == 0
        sideRule.place(x - rule, topBar, rule, content)
        sideHandle.place(max(0, x - 3), topBar, x == 0 ? 9 : 6, content)

        editor.isHidden = terminalLayout.mode == .expanded
        if !editor.isHidden {
            let layoutHeight = max(WorkspaceMetrics.minimumEditorLayoutHeight, edit)
            editor.place(x, topBar, right, edit)
            tabBG.place(0, 0, right, Tab.height)
            tabs.place(0, 0, right, Tab.height)
            pathBar.place(0, Tab.height, right, PathBar.height)
            active?.place(0, Self.editorBodyTop, right, layoutHeight - Self.editorBodyTop)
            welcome.place(0, 0, right, layoutHeight)
        }

        // Keep the bottom edge draggable when the console itself is hidden.
        splitRule.isHidden = terminalLayout.mode != .split
        let inset: CGFloat = editor.isHidden ? 0 : 3
        horizontal.place(x, topBar + edit - inset, right, 4 + inset)
        splitRule.place(x, topBar - rule + edit, right, rule)
        if !console.isHidden { console.place(x, topBar + edit, right, term) }

        bottomRule.place(0, h - bottomBar - rule, w, rule)
        bottom.place(0, h - bottomBar, w, bottomBar)
        statusIcon.place(StatusBarLayout.icon)
        let stocksWidth = stocks.width(available: StatusBarLayout.stocksBudget(width: w))
        let statusBar = StatusBarLayout(width: w, height: bottomBar, stocksWidth: stocksWidth)
        stocks.place(statusBar.stocks)
        status.place(statusBar.summary)
        detail.place(statusBar.detail)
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
            attributes: [.font: NSFont.systemFont(ofSize: FontSize.header, weight: .medium), .foregroundColor: NSColor.secondaryText]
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

    func showSource(_ doc: Document, then: @escaping (Document) -> Void) {
        if terminalLayout.mode == .expanded || active !== doc { store.show(doc) }
        doc.showSource(then: then)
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
        sidebar.cancelImportPreview()
        // A click in another pane while a file is loading takes precedence.
        store.open(url, shouldFocus: { [weak self, weak initial = window?.firstResponder] in
            focusEditor && self?.window?.firstResponder === initial
        }, then: then)
    }

    private func syncGitRepositories() {
        for doc in documents {
            sidebar.git.discover(from: doc.url.deletingLastPathComponent())
        }
        sidebar.git.release(keepingProject: folder, documents: documents.map(\.url))
    }

    func updateTabs() {
        store.syncTabs(into: tabs, git: sidebar.git)
        pathBar.update(file: active?.url, folder: folder, notice: active?.saveNotice ?? "", warning: active?.warning == true)
        updateStatus()
    }

    func updateStatus() {
        var summary = folder?.lastPathComponent ?? "Rain"
        let icon: NSImage?
        let tip: String?
        if let url = active?.url ?? folder, let git = sidebar.git.status(for: url) {
            icon = Self.branchIcon
            summary = git.branch
            if git.count > 0 { summary += "  (\(git.count) 项变更)" }
            tip = "Git · " + summary
        } else {
            icon = Self.folderIcon
            tip = folder?.path
        }
        if statusIcon.image !== icon { statusIcon.image = icon }
        if status.toolTip != tip { status.toolTip = tip }
        let labelText = summary + "     ·     \(console.shells.count) 个终端"
        if status.stringValue != labelText { status.stringValue = labelText }
        updateDetail()
        let edited = store.hasDirtyDocuments
        if window?.isDocumentEdited != edited { window?.isDocumentEdited = edited }
    }

    private func updateDetail() {
        let value = active?.status ?? "\(console.current?.program ?? "")      UTF-8"
        if detail.stringValue != value { detail.stringValue = value }
    }

    func closeTab() {
        if !console.isHidden, let current = console.current, window?.firstResponder === current || active == nil {
            console.close(current)
        } else if let active {
            store.close(active)
        }
    }
}
