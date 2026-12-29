import AppCore
import AppKit
import RainKit

final class ProjectTree: NSOutlineView {
    static let pathType = NSPasteboard.PasteboardType("com.rainide.project-path")

    // Only local drags need the source path. Finder still receives a file promise.
    var draggedText: String?

    @objc func copy(_ sender: Any?) {
        guard selectedRow >= 0, let entry = item(atRow: selectedRow) as? Entry else { return }
        copyPath(of: entry)
    }

    func copyPath(of entry: Entry) {
        let item = NSPasteboardItem()
        item.setString(entry.url.path, forType: .string)
        item.setData(Data(), forType: Self.pathType)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([item])
    }
}

final class Explorer: Pane, NSOutlineViewDataSource, NSOutlineViewDelegate, NSMenuDelegate {
    private static let cellID = NSUserInterfaceItemIdentifier("file")
    private static let headerHeight: CGFloat = Tab.height
    static let fileOptions: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]

    let title = label("资源管理器", FontSize.header, .muted, .medium)
    let create = Action("plus", "在项目根目录新建文件或文件夹", 14)
    let refresh = Action("arrow.clockwise", "刷新目录")
    let tree = ProjectTree(frame: NSRect(x: 0, y: 0, width: 218, height: 400))
    let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 218, height: 400))

    let model = DirectoryTreeModel()
    var root: Entry? { model.root }
    let git = GitTracker()
    var gitChanged: () -> Void = {}
    var prepareCopy: (Entry) -> Bool = { _ in true }
    var prepareChange: (Entry) -> Bool = { _ in true }
    var didChange: (Entry, URL?) -> Void = { _, _ in }
    var picked: (URL, _ focusEditor: Bool) -> Void = { _, _ in }

    let imports = DispatchQueue(label: "rain.import", qos: .userInitiated)
    private let exports = ExportCopy()
    private var deepest = 0
    var pendingImports = PendingImports()

    init() {
        super.init(.side)
        add(title, create, refresh, scroll)
        create.isHidden = true
        create.run = { [weak self] in
            guard let self, let root else { return }
            let menu = NSMenu.toolContext()
            populate(menu, for: root)
            menu.popUp(positioning: nil, at: NSPoint(x: 0, y: create.bounds.maxY), in: create)
        }

        configureTree()
        wireModel()
        refresh.run = { [weak self] in self?.reloadExpanded() }
        git.changed = { [weak self] in self?.updateVisibleGitBadges() }
    }

    required init?(coder: NSCoder) { fatalError() }

    private func configureTree() {
        tree.setDraggingSourceOperationMask(.copy, forLocal: false)
        tree.setDraggingSourceOperationMask(.copy, forLocal: true)
        tree.verticalMotionCanBeginDrag = true
        tree.registerForDraggedTypes([.fileURL])

        let column = NSTableColumn(identifier: .init("name"))
        column.minWidth = 218
        column.maxWidth = 10000
        column.width = 218
        column.resizingMask = []
        tree.addTableColumn(column)
        tree.outlineTableColumn = column
        tree.headerView = nil
        tree.columnAutoresizingStyle = .noColumnAutoresizing
        tree.indentationPerLevel = 14
        tree.style = .plain
        tree.rowHeight = 28
        tree.intercellSpacing = NSSize(width: 0, height: 1)
        tree.backgroundColor = .side
        tree.focusRingType = .none
        tree.delegate = self
        tree.dataSource = self
        tree.target = self
        tree.action = #selector(click)
        tree.doubleAction = #selector(editFile)

        let menu = NSMenu.toolContext()
        menu.delegate = self
        tree.menu = menu

        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = tree
    }

    private func wireModel() {
        model.onGitFolderDetected = { [weak self] url in self?.git.discover(from: url) }
        model.onRootStateChanged = { [weak self] in self?.updateTitle() }
        model.onEntryLoaded = { [weak self] entry, changed in
            guard let self else { return }
            defer { revealPendingItem(in: entry) }
            guard changed else { return }
            let selected = tree.item(atRow: tree.selectedRow)
            tree.reloadItem(entry === root ? nil : entry, reloadChildren: true)
            if let selected, tree.row(forItem: selected) >= 0 {
                tree.selectRowIndexes(IndexSet(integer: tree.row(forItem: selected)), byExtendingSelection: false)
            }
        }
    }

    private func updateVisibleGitBadges() {
        // Newly visible rows get the latest status when AppKit supplies their cells.
        let rows = tree.rows(in: tree.visibleRect)
        if rows.length > 0 {
            for row in rows.location..<NSMaxRange(rows) {
                guard let entry = tree.item(atRow: row) as? Entry,
                      let cell = tree.view(atColumn: 0, row: row, makeIfNecessary: false) as? FileCell else { continue }
                cell.decorate(entry, change: git.change(for: entry.url))
            }
        }
        gitChanged()
    }

    func teardown() {
        cancelImportPreview()
        model.clearAllWatches()
        git.reset()
    }

    private func reloadExpanded() {
        guard let root else { return }
        git.refresh()
        git.discover(from: root.url)
        model.load(root)
        for row in 0..<tree.numberOfRows {
            if let entry = tree.item(atRow: row) as? Entry, tree.isItemExpanded(entry) {
                model.load(entry)
            }
        }
    }

    func updateTitle() {
        let compact = bounds.width < 178 && root != nil
        let value: String
        if pendingImports.isCopying { value = compact ? "复制中" : "正在复制…" }
        else if model.rootUnreadable { value = compact ? "不可读" : "无法读取目录" }
        else if let root { value = root.url.lastPathComponent }
        else { value = "资源管理器" }
        if title.stringValue != value { title.stringValue = value }
        title.textColor = model.rootUnreadable ? .warning : .muted
        title.toolTip = root?.url.path
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        updateTitle()
        let center = Self.headerHeight / 2
        create.place(w - 61, center - 12, 24, 24)
        refresh.place(w - 33, center - 12, 24, 24)
        let firstButton = create.isHidden ? refresh : create
        title.place(12, center - 9.5, firstButton.frame.minX - 14, 19)
        scroll.place(5, Self.headerHeight, w - 10, bounds.height - Self.headerHeight)

        let width = max(100, scroll.contentSize.width)
        let indent = min(14, max(1, floor((width - 112) / CGFloat(max(1, deepest)))))
        let resized = tree.indentationPerLevel != indent || tree.tableColumns.first?.width != width
        if tree.indentationPerLevel != indent { tree.indentationPerLevel = indent }
        if let column = tree.tableColumns.first, column.minWidth != width || column.width != width {
            column.minWidth = min(column.minWidth, width)
            column.width = width
            column.minWidth = width
        }
        if tree.frame.width != width { tree.setFrameSize(NSSize(width: width, height: tree.frame.height)) }
        if resized { tree.tile() }
    }

    func show(_ url: URL) {
        git.reset()
        pendingImports = PendingImports()
        deepest = 0
        needsLayout = true
        create.isHidden = false
        model.reset(to: url)
        if let root { git.discover(from: root.url) }
        tree.reloadData()
    }

    private func revealPendingItem(in directory: Entry) {
        guard let pending = directory.pendingReveal else { return }
        directory.pendingReveal = nil
        guard let target = directory.children.first(where: { $0.url.lastPathComponent == pending.name }) else { return }
        let row = tree.row(forItem: target)
        guard row >= 0 else { return }
        tree.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
        tree.scrollRowToVisible(row)
        if pending.expand { tree.expandItem(target) }
    }

    // MARK: - NSOutlineViewDataSource & Delegate

    func outlineView(_ outlineView: NSOutlineView, numberOfChildrenOfItem item: Any?) -> Int {
        ((item as? Entry) ?? root)?.children.count ?? 0
    }

    func outlineView(_ outlineView: NSOutlineView, child index: Int, ofItem item: Any?) -> Any {
        let parent = (item as? Entry) ?? root
        return parent?.children[index] as Any
    }

    func outlineView(_ outlineView: NSOutlineView, isItemExpandable item: Any) -> Bool {
        (item as? Entry)?.folder ?? false
    }

    func outlineView(_ outlineView: NSOutlineView, rowViewForItem item: Any) -> NSTableRowView? {
        Row()
    }

    func outlineView(_ outlineView: NSOutlineView, pasteboardWriterForItem item: Any) -> NSPasteboardWriting? {
        guard let entry = item as? Entry, prepareCopy(entry) else { return nil }
        return exports.provider(entry)
    }

    func outlineView(_ outlineView: NSOutlineView, draggingSession session: NSDraggingSession,
                     willBeginAt screenPoint: NSPoint, forItems draggedItems: [Any]) {
        let paths = draggedItems.compactMap { ($0 as? Entry)?.url.path }
        tree.draggedText = FileDrop.shellText(paths: paths)
    }

    func outlineView(_ outlineView: NSOutlineView, draggingSession session: NSDraggingSession,
                     endedAt screenPoint: NSPoint, operation: NSDragOperation) {
        tree.draggedText = nil
    }

    func outlineViewItemDidExpand(_ notification: Notification) {
        guard let entry = notification.userInfo?["NSObject"] as? Entry else { return }
        updateIcon(entry, expanded: true)
        if entry.depth + 1 > deepest {
            deepest = entry.depth + 1
            needsLayout = true
        }
        if entry.watch == nil { model.load(entry) }
    }

    func outlineViewItemDidCollapse(_ notification: Notification) {
        guard let entry = notification.userInfo?["NSObject"] as? Entry else { return }
        entry.clearWatchesRecursively()
        updateIcon(entry, expanded: false)
        if entry.depth < deepest {
            deepest = (0..<tree.numberOfRows).map { tree.level(forRow: $0) }.max() ?? 0
            needsLayout = true
        }
    }

    private func updateIcon(_ entry: Entry, expanded: Bool) {
        let row = tree.row(forItem: entry)
        guard row >= 0 else { return }
        (tree.view(atColumn: 0, row: row, makeIfNecessary: false) as? FileCell)?.setIcon(for: entry, expanded: expanded)
    }

    func outlineView(_ outlineView: NSOutlineView, viewFor column: NSTableColumn?, item: Any) -> NSView? {
        guard let entry = item as? Entry else { return nil }
        let cell = (outlineView.makeView(withIdentifier: Self.cellID, owner: self) as? FileCell)
            ?? FileCell(frame: NSRect(x: 0, y: 0, width: 130, height: 28))
        if cell.textField == nil {
            cell.identifier = Self.cellID
            let icon = NSImageView()
            let name = label("", FontSize.tree)
            name.usesSingleLineMode = true
            name.maximumNumberOfLines = 1
            name.lineBreakMode = .byTruncatingMiddle
            cell.addSubview(icon)
            cell.addSubview(name)
            cell.badge.alignment = .center
            cell.addSubview(cell.badge)
            icon.place(1, 6, 16, 16)
            name.place(23, 4, cell.bounds.width - 26, 20)
            cell.imageView = icon
            cell.textField = name
        }
        cell.setIcon(for: entry, expanded: outlineView.isItemExpanded(entry))
        cell.textField?.stringValue = entry.url.lastPathComponent
        cell.decorate(entry, change: git.change(for: entry.url))
        return cell
    }

    @objc func click() {
        guard let entry = tree.item(atRow: tree.clickedRow) as? Entry else { return }
        window?.makeFirstResponder(tree)
        if !entry.folder {
            picked(entry.url, false)
            return
        }
        if tree.isItemExpanded(entry) { tree.collapseItem(entry) }
        else { tree.expandItem(entry) }
    }

    @objc private func editFile() {
        guard let entry = tree.item(atRow: tree.clickedRow) as? Entry, !entry.folder else { return }
        picked(entry.url, true)
    }
}
