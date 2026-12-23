import AppKit
import UniformTypeIdentifiers

// Offer a new file at the drop location, never the original URL as a movable item.
final class ExportCopy: NSObject, NSFilePromiseProviderDelegate {
    private let queue: OperationQueue = {
        let q = OperationQueue()
        q.name = "Rain file copies"
        q.qualityOfService = .userInitiated
        q.maxConcurrentOperationCount = 2
        return q
    }()

    func provider(_ item: Entry) -> NSFilePromiseProvider {
        let type = item.folder ? UTType.folder : UTType(filenameExtension: item.url.pathExtension) ?? .data
        let validType = type.conforms(to: .data) || type.conforms(to: .directory) ? type : .data
        let promise = NSFilePromiseProvider(fileType: validType.identifier, delegate: self)
        promise.userInfo = item.url
        return promise
    }

    func filePromiseProvider(_ provider: NSFilePromiseProvider, fileNameForType type: String) -> String {
        (provider.userInfo as? URL)?.lastPathComponent ?? "untitled"
    }

    func operationQueue(for provider: NSFilePromiseProvider) -> OperationQueue { queue }

    nonisolated func filePromiseProvider(
        _ provider: NSFilePromiseProvider,
        writePromiseTo url: URL,
        completionHandler finish: @escaping (Error?) -> Void
    ) {
        guard let source = provider.userInfo as? URL else {
            finish(CocoaError(.fileNoSuchFile))
            return
        }
        let parent = url.deletingLastPathComponent().resolvingSymlinksInPath()
        guard !parent.pathComponents.starts(with: source.resolvingSymlinksInPath().pathComponents) else {
            finish(CocoaError(.fileWriteInvalidFileName))
            return
        }
        do {
            try FileManager.default.copyItem(at: source, to: url)
            finish(nil)
        } catch {
            finish(error)
        }
    }
}

private func configureWrappedLabel(_ field: NSTextField) {
    field.usesSingleLineMode = false
    field.maximumNumberOfLines = 0
    field.cell?.isScrollable = false
    field.cell?.wraps = true
    field.cell?.truncatesLastVisibleLine = false
    field.lineBreakMode = .byCharWrapping
}

private func measuredHeight(_ field: NSTextField, width: CGFloat) -> CGFloat {
    let size = field.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: max(24, width), height: 10000))
    return max(17, ceil(size?.height ?? 17))
}

final class Entry: NSObject {
    let url: URL
    let folder: Bool
    let depth: Int
    var children: [Entry] = []
    var watch: Watch?
    var generation = 0
    var pendingReveal: (name: String, expand: Bool)?
    var cachedWidth: CGFloat = 0
    var cachedHeight: CGFloat = 28

    init(_ url: URL, _ folder: Bool, depth: Int = -1) {
        self.url = url
        self.folder = folder
        self.depth = depth
    }

    func clearWatchesRecursively() {
        generation += 1
        watch = nil
        for child in children { child.clearWatchesRecursively() }
    }
}

final class FileCell: NSTableCellView {
    override var isFlipped: Bool { true }
    static let badgeWidth: CGFloat = 21
    let badge = label("", 12, .muted, .semibold)

    func decorate(_ entry: Entry, change: GitChange?) {
        textField?.textColor = change?.color ?? .fg
        imageView?.alphaValue = change?.isIgnored == true ? 0.55 : 1
        badge.isHidden = change == nil || change?.isIgnored == true
        badge.textColor = change?.color
        badge.stringValue = badge.isHidden ? "" : (entry.folder ? "●" : change?.badge ?? "")
        let detail = change.map { entry.folder && !$0.isIgnored ? "包含 Git 变更" : "Git · " + $0.detail }
        toolTip = [entry.url.path, detail].compactMap { $0 }.joined(separator: "\n")
        needsLayout = true
    }

    private static let openFolderIcon = NSImage(size: NSSize(width: 16, height: 16), flipped: true) { _ in
        NSColor(0x4e7aa8).setFill()
        let back = NSBezierPath(roundedRect: NSRect(x: 0.5, y: 4, width: 13, height: 10), xRadius: 1.4, yRadius: 1.4)
        back.appendRoundedRect(NSRect(x: 0.5, y: 2, width: 6, height: 5), xRadius: 1.2, yRadius: 1.2)
        back.fill()

        NSColor.accent.setFill()
        let front = NSBezierPath()
        front.move(to: NSPoint(x: 1.5, y: 14))
        front.line(to: NSPoint(x: 3.5, y: 7.8))
        front.curve(to: NSPoint(x: 5, y: 6.9), controlPoint1: NSPoint(x: 3.7, y: 7), controlPoint2: NSPoint(x: 4.2, y: 6.9))
        front.line(to: NSPoint(x: 15, y: 6.9))
        front.curve(to: NSPoint(x: 15.7, y: 8), controlPoint1: NSPoint(x: 15.9, y: 6.9), controlPoint2: NSPoint(x: 16, y: 7.3))
        front.line(to: NSPoint(x: 14, y: 13))
        front.curve(to: NSPoint(x: 12.7, y: 14), controlPoint1: NSPoint(x: 13.8, y: 13.7), controlPoint2: NSPoint(x: 13.4, y: 14))
        front.close()
        front.fill()
        return true
    }

    func setIcon(for item: Entry, expanded: Bool) {
        if item.folder && expanded {
            imageView?.contentTintColor = nil
            imageView?.image = Self.openFolderIcon
        } else {
            let style = item.folder ? ("folder.fill", NSColor(0x8c9eb6)) : fileStyle(item.url)
            imageView?.image = symbol(style.0)
            imageView?.contentTintColor = style.1
        }
    }

    override func layout() {
        super.layout()
        imageView?.place(1, 6, 16, 16)
        let reserve = badge.isHidden ? 0 : Self.badgeWidth
        textField?.place(23, 4, bounds.width - 26 - reserve, bounds.height - 7)
        badge.place(bounds.width - Self.badgeWidth, 6, 18, 17)
    }
}

final class Row: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        NSColor.selected.setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 5, dy: 1), xRadius: 5, yRadius: 5).fill()
    }
}

final class Explorer: Pane, NSOutlineViewDataSource, NSOutlineViewDelegate, NSMenuDelegate {
    private static let resourceKeys: [URLResourceKey] = [.isDirectoryKey, .isSymbolicLinkKey]
    private static let resourceKeySet: Set<URLResourceKey> = Set(resourceKeys)
    private static let cellID = NSUserInterfaceItemIdentifier("file")
    private static let headerHeight: CGFloat = 39

    let title = label("资源管理器", FontSize.header, .muted, .medium)
    let create = Action("plus", "在项目根目录新建文件或文件夹", 14)
    let refresh = Action("arrow.clockwise", "刷新目录")
    let tree = NSOutlineView(frame: NSRect(x: 0, y: 0, width: 218, height: 400))
    let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 218, height: 400))

    var root: Entry?
    let git = GitTracker()
    var gitChanged: () -> Void = {}
    var prepareCopy: (Entry) -> Bool = { _ in true }
    var prepareChange: (Entry) -> Bool = { _ in true }
    var didChange: (Entry, URL?) -> Void = { _, _ in }
    var picked: (URL) -> Void = { _ in }

    private let imports = DispatchQueue(label: "rain.import", qos: .userInitiated)
    private let exports = ExportCopy()
    private let measure = label("", FontSize.tree)
    private let reader = DispatchQueue(label: "rain.explorer", qos: .userInitiated)
    private var deepest = 0
    private var pendingImports = 0
    private var rootUnreadable = false

    init() {
        super.init(.side)
        add(title, create, refresh, scroll)
        create.isHidden = true
        create.run = { [weak self] in
            guard let self, let root else { return }
            let menu = NSMenu()
            populate(menu, for: root)
            menu.popUp(positioning: nil, at: NSPoint(x: 0, y: create.bounds.maxY), in: create)
        }
        configureWrappedLabel(measure)

        tree.setDraggingSourceOperationMask(.copy, forLocal: false)
        tree.setDraggingSourceOperationMask([], forLocal: true)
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

        let menu = NSMenu()
        menu.delegate = self
        tree.menu = menu

        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = tree

        refresh.run = { [weak self] in self?.reloadExpanded() }
        git.changed = { [weak self] in
            guard let self else { return }
            let rows = IndexSet(integersIn: 0..<tree.numberOfRows)
            tree.reloadData(forRowIndexes: rows, columnIndexes: IndexSet(integer: 0))
            tree.noteHeightOfRows(withIndexesChanged: rows)
            gitChanged()
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    private func reloadExpanded() {
        guard let root else { return }
        git.refresh()
        git.discover(from: root.url)
        load(root)
        for row in 0..<tree.numberOfRows {
            if let entry = tree.item(atRow: row) as? Entry, tree.isItemExpanded(entry) {
                load(entry)
            }
        }
    }

    private func updateTitle() {
        let compact = bounds.width < 178 && root != nil
        let value: String
        if pendingImports > 0 { value = compact ? "复制中" : "正在复制…" }
        else if rootUnreadable { value = compact ? "不可读" : "无法读取目录" }
        else if let root { value = root.url.lastPathComponent }
        else { value = "资源管理器" }
        if title.stringValue != value { title.stringValue = value }
        title.textColor = (root != nil && pendingImports == 0 && !rootUnreadable) ? .fg : .muted
        title.toolTip = root?.url.path
    }

    override func layout() {
        super.layout()
        let w = bounds.width
        updateTitle()
        create.place(w - 61, 7, 24, 24)
        refresh.place(w - 33, 7, 24, 24)
        let firstButton = create.isHidden ? refresh : create
        title.place(12, 10, firstButton.frame.minX - 14, 19)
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
        if resized && tree.numberOfRows > 0 {
            tree.tile()
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0
                tree.noteHeightOfRows(withIndexesChanged: IndexSet(integersIn: 0..<tree.numberOfRows))
            }
        }
    }

    func show(_ url: URL) {
        root?.clearWatchesRecursively()
        git.reset()
        let entry = Entry(url.resolvingSymlinksInPath(), true)
        git.discover(from: entry.url)
        pendingImports = 0
        rootUnreadable = false
        deepest = 0
        needsLayout = true
        root = entry
        create.isHidden = false
        tree.reloadData()
        load(entry)
    }

    private func load(_ entry: Entry) {
        if entry.watch == nil {
            entry.watch = Watch(entry.url) { [weak self, weak entry] in
                if let entry { self?.load(entry) }
            }
        }
        entry.generation += 1
        let ticket = entry.generation
        let dirURL = entry.url
        reader.async { [weak self, weak entry] in
            let files = try? FileManager.default.contentsOfDirectory(at: dirURL, includingPropertiesForKeys: Self.resourceKeys)
            let hasGit = files?.contains { $0.lastPathComponent == ".git" } == true
            let items = (files ?? []).compactMap { file -> (URL, Bool)? in
                if ProjectFiles.ignoredNames.contains(file.lastPathComponent) { return nil }
                let attrs = try? file.resourceValues(forKeys: Self.resourceKeySet)
                let folder = attrs?.isDirectory == true && attrs?.isSymbolicLink != true
                // Preserve the root's path spelling (FileManager may expand /var to /private/var).
                return (dirURL.appendingPathComponent(file.lastPathComponent, isDirectory: folder), folder)
            }.sorted {
                if $0.1 != $1.1 { return $0.1 }
                return $0.0.lastPathComponent.localizedStandardCompare($1.0.lastPathComponent) == .orderedAscending
            }
            DispatchQueue.main.async { [weak self, weak entry] in
                guard let self, let entry, ticket == entry.generation else { return }
                if hasGit { git.discover(from: entry.url) }
                if entry === root {
                    rootUnreadable = files == nil
                    updateTitle()
                }
                let unchanged = items.count == entry.children.count
                    && zip(items, entry.children).allSatisfy { next, old in next.0 == old.url && next.1 == old.folder }
                defer { revealPendingItem(in: entry) }
                guard !unchanged else { return }

                var existing = Dictionary(uniqueKeysWithValues: entry.children.map { ($0.url, $0) })
                entry.children = items.map { url, isFolder in
                    if let cached = existing[url], cached.folder == isFolder {
                        existing.removeValue(forKey: url)
                        return cached
                    }
                    return Entry(url, isFolder, depth: entry.depth + 1)
                }
                for removed in existing.values { removed.clearWatchesRecursively() }
                let selected = tree.item(atRow: tree.selectedRow)
                tree.reloadItem(entry === root ? nil : entry, reloadChildren: true)
                if let selected, tree.row(forItem: selected) >= 0 {
                    tree.selectRowIndexes(IndexSet(integer: tree.row(forItem: selected)), byExtendingSelection: false)
                }
            }
        }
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

    func outlineView(_ outlineView: NSOutlineView, heightOfRowByItem item: Any) -> CGFloat {
        guard let entry = item as? Entry else { return 28 }
        let columnWidth = outlineView.tableColumns.first?.width ?? 218
        let reserve = git.change(for: entry.url)?.isIgnored == false ? FileCell.badgeWidth : 0
        let width = max(24, columnWidth - 46 - reserve - CGFloat(entry.depth) * outlineView.indentationPerLevel)
        if entry.cachedWidth != width {
            entry.cachedWidth = width
            measure.stringValue = entry.url.lastPathComponent
            entry.cachedHeight = max(28, measuredHeight(measure, width: width) + 8)
        }
        return entry.cachedHeight
    }

    func outlineView(_ outlineView: NSOutlineView, pasteboardWriterForItem item: Any) -> NSPasteboardWriting? {
        guard let entry = item as? Entry, prepareCopy(entry) else { return nil }
        return exports.provider(entry)
    }

    func outlineViewItemDidExpand(_ notification: Notification) {
        guard let entry = notification.userInfo?["NSObject"] as? Entry else { return }
        updateIcon(entry, expanded: true)
        if entry.depth + 1 > deepest {
            deepest = entry.depth + 1
            needsLayout = true
        }
        if entry.watch == nil { load(entry) }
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
            configureWrappedLabel(name)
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
        if !entry.folder {
            picked(entry.url)
            return
        }
        if tree.isItemExpanded(entry) { tree.collapseItem(entry) }
        else { tree.expandItem(entry) }
    }

    // MARK: - Import from Finder and other apps

    private func parent(of entry: Entry) -> Entry? {
        guard entry !== root, tree.row(forItem: entry) >= 0 else { return nil }
        return (tree.parent(forItem: entry) as? Entry) ?? root
    }

    private func container(for entry: Entry?) -> Entry? {
        guard let entry else { return root }
        return entry.folder ? entry : parent(of: entry)
    }

    private func refresh(_ directory: Entry, revealing url: URL?, expand: Bool = false) {
        guard directory === root || tree.row(forItem: directory) >= 0 else { return }
        directory.pendingReveal = url.map { ($0.lastPathComponent, expand) }
        if directory !== root && !tree.isItemExpanded(directory) {
            tree.expandItem(directory) // outlineViewItemDidExpand loads its children.
        } else {
            load(directory)
        }
    }

    private static let fileOptions: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]

    func outlineView(_ outlineView: NSOutlineView, validateDrop info: NSDraggingInfo,
                     proposedItem item: Any?, proposedChildIndex index: Int) -> NSDragOperation {
        guard info.draggingSource as? NSOutlineView !== tree,
              info.draggingSourceOperationMask.contains(.copy),
              info.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: Self.fileOptions),
              let directory = container(for: item as? Entry) else { return [] }
        tree.setDropItem(directory === root ? nil : directory, dropChildIndex: NSOutlineViewDropOnItemIndex)
        return .copy
    }

    func outlineView(_ outlineView: NSOutlineView, acceptDrop info: NSDraggingInfo,
                     item: Any?, childIndex index: Int) -> Bool {
        guard info.draggingSource as? NSOutlineView !== tree,
              info.draggingSourceOperationMask.contains(.copy),
              let directory = container(for: item as? Entry) else { return false }
        return importFiles(from: info.draggingPasteboard, into: directory)
    }

    private func importFiles(from board: NSPasteboard, into directory: Entry) -> Bool {
        guard let sources = board.readObjects(forClasses: [NSURL.self], options: Self.fileOptions) as? [URL],
              !sources.isEmpty, let root, directory.folder else { return false }
        let destination = directory.url
        pendingImports += 1
        updateTitle()
        imports.async { [weak self, weak root, weak directory] in
            var last: URL?
            var errors = [String]()
            for source in sources {
                do {
                    last = try ProjectFiles.copy(source, into: destination)
                } catch {
                    errors.append("\(source.lastPathComponent) · \(error.localizedDescription)")
                }
            }
            DispatchQueue.main.async { [weak self, weak root, weak directory, last, errors] in
                guard let self else { return }
                if let root, self.root === root {
                    pendingImports -= 1
                    updateTitle()
                    if let directory, let last { refresh(directory, revealing: last) }
                }
                if !errors.isEmpty {
                    _ = prompt("有 \(errors.count) 项未能复制到「\(destination.lastPathComponent)」",
                               errors.prefix(5).joined(separator: "\n"), ["好"])
                }
            }
        }
        return true
    }

    // MARK: - Context menu

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        guard let entry = (tree.item(atRow: tree.clickedRow) as? Entry) ?? root else { return }
        populate(menu, for: entry)
    }

    private func populate(_ menu: NSMenu, for entry: Entry) {
        func add(_ title: String, _ action: Selector) {
            let item = menu.addItem(withTitle: title, action: action, keyEquivalent: "")
            item.target = self
            item.representedObject = entry
        }
        add("新建文件…", #selector(newFile(_:)))
        add("新建文件夹…", #selector(newFolder(_:)))
        if entry !== root {
            menu.addItem(.separator())
            add("重命名…", #selector(askRename(_:)))
            add("移到废纸篓…", #selector(askTrash(_:)))
            menu.addItem(.separator())
            add("复制路径", #selector(copyPath(_:)))
            add("在访达中显示", #selector(revealInFinder(_:)))
        }
    }

    @objc private func newFile(_ item: NSMenuItem) { askCreate(item, folder: false) }
    @objc private func newFolder(_ item: NSMenuItem) { askCreate(item, folder: true) }

    private func askCreate(_ item: NSMenuItem, folder: Bool) {
        guard let entry = item.representedObject as? Entry, let directory = container(for: entry),
              let name = askName(folder ? "新建文件夹" : "新建文件", detail: "位置  \(directory.url.path)",
                                 initial: folder ? "未命名文件夹" : "未命名.txt", confirm: "创建") else { return }
        do {
            let url = try ProjectFiles.create(in: directory.url, name: name, folder: folder)
            refresh(directory, revealing: url)
            if !folder && PreviewKind(url)?.isTextBacked != false { picked(url) }
        } catch { NSApp.presentError(error) }
    }

    @objc private func askRename(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry,
              let name = askName(entry.folder ? "重命名文件夹" : "重命名文件", detail: "",
                                 initial: entry.url.lastPathComponent, confirm: "重命名") else { return }
        do { try rename(entry, to: name) } catch { NSApp.presentError(error) }
    }

    func rename(_ entry: Entry, to name: String) throws {
        guard let directory = parent(of: entry), name != entry.url.lastPathComponent else { return }
        let target = try ProjectFiles.destination(in: directory.url, name: name, folder: entry.folder)
        guard prepareChange(entry) else { throw ProjectFiles.Failure.unsaved }
        try ProjectFiles.rename(entry.url, to: target)
        didChange(entry, target)
        refresh(directory, revealing: target, expand: entry.folder && tree.isItemExpanded(entry))
    }

    @objc private func askTrash(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry,
              prompt("将「\(entry.url.lastPathComponent)」移到废纸篓？",
                     entry.folder ? "文件夹内的所有内容也会移到废纸篓。" : entry.url.path,
                     ["取消", "移到废纸篓"]) == 1 else { return }
        do { try trash(entry) } catch { NSApp.presentError(error) }
    }

    func trash(_ entry: Entry, moveToTrash: (URL) throws -> Void = {
        try FileManager.default.trashItem(at: $0, resultingItemURL: nil)
    }) throws {
        guard let directory = parent(of: entry) else { return }
        guard prepareChange(entry) else { throw ProjectFiles.Failure.unsaved }
        try moveToTrash(entry.url)
        didChange(entry, nil)
        refresh(directory, revealing: nil)
    }

    @objc private func copyPath(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(entry.url.path, forType: .string)
    }

    @objc private func revealInFinder(_ item: NSMenuItem) {
        guard let entry = item.representedObject as? Entry else { return }
        NSWorkspace.shared.activateFileViewerSelecting([entry.url])
    }
}
