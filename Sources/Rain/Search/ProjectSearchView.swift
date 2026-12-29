import AppCore
import AppKit
import RainKit

private final class SearchRow: NSTableCellView {
    let path = label("", 12, .muted)
    let snippet = label("", 13)
    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        path.lineBreakMode = .byTruncatingMiddle
        addSubview(path)
        addSubview(snippet)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        path.place(7, 3, bounds.width - 14, 17)
        snippet.place(7, 22, bounds.width - 14, 19)
    }
}

final class ProjectSearchView: Pane, NSSearchFieldDelegate, NSTableViewDataSource, NSTableViewDelegate {
    weak var workspace: Workspace?
    let query = SearchField()
    let replacement = EditingField()
    let table = NSTableView()
    private let title = label("", FontSize.header, .fg, .medium)
    private let summary = label("", FontSize.status, .muted)
    private let close = Action("xmark", "关闭项目搜索  Esc", 11)
    private let refresh = Action("arrow.clockwise", "重新搜索")
    private let sensitive = NSButton(checkboxWithTitle: "区分大小写", target: nil, action: nil)
    private let replaceOne = NSButton(title: "替换此项", target: nil, action: nil)
    private let replaceAll = NSButton(title: "全部替换…", target: nil, action: nil)
    private let scroll = NSScrollView()
    private let queue = OperationQueue()
    private var task: BlockOperation?
    private var replacing = false
    private var busy = false
    private(set) var results = ProjectSearch.Results()

    init() {
        super.init(.side)
        isHidden = true
        queue.maxConcurrentOperationCount = 1
        queue.qualityOfService = .userInitiated
        add(title, close, refresh, query, sensitive, replacement, replaceOne, replaceAll, summary, scroll)
        close.run = { [weak self] in self?.dismiss() }
        refresh.run = { [weak self] in self?.run() }
        query.placeholderString = "搜索项目中的文本"
        replacement.placeholderString = "替换为（留空即删除）"
        for field in [query, replacement] {
            field.delegate = self
            field.font = .systemFont(ofSize: 14)
            field.usesSingleLineMode = true
        }
        replacement.bezelStyle = .roundedBezel
        sensitive.target = self
        sensitive.action = #selector(toggleCase)
        for button in [replaceOne, replaceAll] {
            button.target = self
            button.action = #selector(confirmReplacement(_:))
            button.bezelStyle = .rounded
        }
        let column = NSTableColumn(identifier: .init("result"))
        column.minWidth = 0
        column.resizingMask = .autoresizingMask
        table.addTableColumn(column)
        table.headerView = nil
        table.style = .plain
        table.rowHeight = 46
        table.intercellSpacing = .zero
        table.backgroundColor = .side
        table.delegate = self
        table.dataSource = self
        table.target = self
        table.action = #selector(openSelected)
        table.allowsMultipleSelection = false
        table.focusRingType = .none
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.documentView = table
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        let w = bounds.width
        title.place(12, 10, w - 83, 20)
        refresh.place(w - 62, 7, 24, 24)
        close.place(w - 32, 7, 24, 24)
        query.place(12, 42, w - 24, 26)
        replacement.place(12, 76, w - 24, 26)
        replaceOne.place(8, 108, (w - 16) / 2, 28)
        replaceAll.place(w / 2, 108, (w - 16) / 2, 28)
        let y: CGFloat = replacing ? 141 : 76
        sensitive.place(12, y, 120, 20)
        summary.place(12, y + 25, w - 24, 19)
        scroll.place(5, y + 50, w - 10, bounds.height - y - 50)
        table.tableColumns.first?.width = max(0, scroll.contentSize.width)
    }

    func present(replacing: Bool, selection: String?) {
        guard let workspace, !busy else { return }
        workspace.showSearchPanel(true)
        self.replacing = replacing
        title.stringValue = replacing ? "项目替换" : "项目查找"
        for view in [replacement, replaceOne, replaceAll] { view.isHidden = !replacing }
        if let selection { query.stringValue = selection }
        needsLayout = true
        workspace.layoutSubtreeIfNeeded()
        query.selectText(nil)
        run()
    }

    func dismiss(reset: Bool = false) {
        task?.cancel()
        task = nil
        if reset {
            query.stringValue = ""
            replacement.stringValue = ""
        }
        guard let workspace, workspace.showingSearch else { return }
        workspace.showSearchPanel(false)
        results = .init()
        table.reloadData()
        if !reset { window?.makeFirstResponder(workspace.active?.focusView ?? workspace.console.current) }
    }

    func controlTextDidChange(_ notification: Notification) {
        if notification.object as? NSSearchField === query { run(delayed: true) }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        if command == #selector(NSResponder.cancelOperation(_:)) {
            dismiss()
            return true
        }
        if command == #selector(NSResponder.insertNewline(_:)) || command == #selector(NSResponder.insertLineBreak(_:)) {
            if results.hits.isEmpty { run(); return true }
            let backwards = NSApp.currentEvent?.modifierFlags.contains(.shift) == true
            let next = table.selectedRow < 0 ? (backwards ? results.hits.count - 1 : 0)
                : (table.selectedRow + (backwards ? -1 : 1) + results.hits.count) % results.hits.count
            table.selectRowIndexes(IndexSet(integer: next), byExtendingSelection: false)
            table.scrollRowToVisible(next)
            openSelected()
            return true
        }
        return false
    }

    @objc private func toggleCase() { run() }

    func run(delayed: Bool = false, notice: String? = nil) {
        guard !busy, let workspace, let root = workspace.folder else { return }
        task?.cancel()
        task = nil
        results = .init()
        table.reloadData()
        updateButtons()
        let search = ProjectSearch(root: root, query: query.stringValue, caseSensitive: sensitive.state == .on)
        summary.stringValue = search.query.isEmpty ? "输入文本开始搜索" : "正在搜索…"
        guard !search.query.isEmpty else { return }
        var buffers = [String: String]()
        for doc in workspace.documents where (doc.dirty || doc.conflict) && doc.preview?.kind.isTextBacked != false {
            buffers[doc.url.path] = doc.text.string
        }
        let snapshot = buffers
        let gitStatuses = workspace.sidebar.git.snapshot
        let job = BlockOperation()
        job.addExecutionBlock { [weak self, weak job] in
            guard let job, !job.isCancelled else { return }
            let found = search.scan(buffers: snapshot, gitStatuses: gitStatuses, cancelled: { job.isCancelled }) { [weak self] partial in
                DispatchQueue.main.async { [weak self] in
                    guard let self, task === job, !job.isCancelled else { return }
                    results = partial
                    table.noteNumberOfRowsChanged()
                    summary.stringValue = "搜索中 · 已找到 \(partial.hits.count) 处匹配"
                }
            }
            DispatchQueue.main.async { [weak self] in
                guard let self, task === job, !job.isCancelled else { return }
                task = nil
                results = found
                table.noteNumberOfRowsChanged()
                if table.selectedRow < 0 { table.scrollToBeginningOfDocument(nil) }
                var message = found.hits.isEmpty ? "没有匹配项" : "\(found.files) 个文件，\(found.hits.count) 处匹配"
                if found.truncated { message = "仅显示前 5,000 项，请缩小搜索范围" }
                if found.unreadable > 0 { message += " · \(found.unreadable) 项不可读" }
                summary.stringValue = [notice, message].compactMap { $0 }.joined(separator: " · ")
                summary.toolTip = summary.stringValue
                updateButtons()
            }
        }
        task = job
        DispatchQueue.main.asyncAfter(deadline: .now() + (delayed ? 0.09 : 0)) { [weak self] in
            if !job.isCancelled { self?.queue.addOperation(job) }
        }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { results.hits.count }

    func tableView(_ tableView: NSTableView, viewFor column: NSTableColumn?, row: Int) -> NSView? {
        guard let root = workspace?.folder else { return nil }
        let hit = results.hits[row]
        let id = NSUserInterfaceItemIdentifier("search-hit")
        let cell = tableView.makeView(withIdentifier: id, owner: self) as? SearchRow ?? SearchRow(frame: .zero)
        cell.identifier = id
        let path = hit.url.pathComponents.dropFirst(root.pathComponents.count).joined(separator: "/")
        cell.path.stringValue = "\(path)  ·  第 \(hit.line) 行"
        cell.toolTip = cell.path.stringValue + "\n" + hit.snippet
        let string = NSMutableAttributedString(string: hit.snippet, attributes: [
            .font: NSFont.monospacedSystemFont(ofSize: 13, weight: .regular), .foregroundColor: NSColor.fg
        ])
        string.addAttributes([.foregroundColor: NSColor.accent, .backgroundColor: NSColor.selected], range: hit.highlight)
        cell.snippet.attributedStringValue = string
        return cell
    }

    func tableViewSelectionDidChange(_ notification: Notification) { updateButtons() }

    private func updateButtons() {
        replaceOne.isEnabled = !busy && task == nil && results.hits.indices.contains(table.selectedRow)
        replaceAll.isEnabled = !busy && task == nil && !results.hits.isEmpty && !results.truncated
    }

    @objc func openSelected() {
        guard let workspace, results.hits.indices.contains(table.selectedRow) else { return }
        let hit = results.hits[table.selectedRow]
        workspace.openFile(hit.url) { [weak self, weak workspace] doc in
            guard let self, !isHidden, let workspace else { return }
            workspace.showSource(doc) { [weak self] doc in
                guard let self, !isHidden else { return }
                guard hit.matches(doc.text.string) else { run(notice: "文件已变更，已重新搜索"); return }
                doc.text.setSelectedRange(hit.range)
                doc.text.scrollRangeToVisible(hit.range)
                doc.text.showFindIndicator(for: hit.range)
            }
        }
    }

    @objc private func confirmReplacement(_ sender: NSButton) {
        guard !busy, replacing, sender.isEnabled, let workspace else { return }
        let hits = sender === replaceOne ? [results.hits[table.selectedRow]] : results.hits
        let paths = Set(hits.map { $0.url.path })
        let value = replacement.stringValue
        let change = value.isEmpty ? "删除匹配文本" : "替换为「\(value)」"
        guard Alerts.confirm(
            "确认修改 \(paths.count) 个文件中的 \(hits.count) 处匹配？",
            detail: "将「\(query.stringValue)」\(change)。直接写入磁盘，无法统一撤销。已变更或未保存的文件会跳过。",
            action: "确认替换"
        ) else { return }
        let documents = NSApp.windows.compactMap { ($0 as? RainWindow)?.space }.flatMap(\.documents)
        let protected = Set(documents.filter { $0.dirty || $0.conflict || $0.text.hasMarkedText() || $0.preview?.composing == true }
            .map { $0.url.path })
        busy = true
        updateButtons()
        summary.stringValue = "正在替换…"
        let progress = NSAlert()
        progress.messageText = "正在替换项目中的匹配项…"
        progress.addButton(withTitle: "请稍候").isEnabled = false
        let host = workspace.window
        if let host { host.beginSheet(progress.window) }
        queue.addOperation { [weak self] in
            let report = ProjectSearch.replace(hits, with: value, protected: protected)
            DispatchQueue.main.async { [weak self] in
                host?.endSheet(progress.window)
                guard let self else { return }
                busy = false
                let written = Set(report.written.map(\.path))
                for doc in documents where written.contains(doc.url.path) { doc.checkDisk(fileEvent: true) }
                run(notice: "已替换 \(report.count) 处")
                if !report.skipped.isEmpty {
                    _ = Alerts.choose(
                        "已跳过 \(report.skipped.count) 个文件",
                        detail: report.skipped.prefix(8).map(\.path).joined(separator: "\n"),
                        choices: ["好"]
                    )
                }
            }
        }
    }
}
