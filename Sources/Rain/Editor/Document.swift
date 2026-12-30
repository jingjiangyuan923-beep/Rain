import AppCore
import AppKit
import RainKit
import RainSyntax

final class Document: Pane, NSTextViewDelegate, @MainActor NSTextStorageDelegate, DocumentPersistenceDelegate {
    private(set) lazy var scroll = NSScrollView()
    private(set) lazy var text = NSTextView(usingTextLayoutManager: false)
    private lazy var gutter = Gutter(.bg)
    private(set) var preview: Preview?

    private let persistence: DocumentPersistence
    private let syntax = SyntaxCoordinator()
    private var applying = false
    private(set) var starts = LineIndex()
    private var needsPreviewSync = false
    private var gutterWidth = GutterMetrics.minimumWidth
    /// Characters inserted by the edit being processed; recolored once layout has caught up.
    private var pendingInsertion: NSRange?
    private var loadingSource: Task<Void, Never>?
    private var statusSuffix: String

    var changed: () -> Void = {}
    var selection: () -> Void = {}

    var url: URL { persistence.url }
    var base: String { persistence.base }
    var dirty: Bool {
        get { persistence.dirty }
        set { persistence.dirty = newValue }
    }
    var conflict: Bool {
        get { persistence.conflict }
        set { persistence.conflict = newValue }
    }
    var lastPaintRange: NSRange? { syntax.lastPaintRange }
    var persistenceText: NSString? { text.textStorage?.mutableString }

    private var filePreview = true

    var focusView: NSView {
        if let preview, preview.showing { return preview.focusView }
        return text
    }

    var saveNotice: String {
        preview?.sessionNotice ?? persistence.saveNotice
    }

    var warning: Bool {
        persistence.hasWarning || preview?.sessionWarning == true
    }

    var status: String {
        if let preview, preview.showing || preview.editingOffice { return preview.statusLabel }
        let pos = text.selectedRange().location
        let line = row(pos)
        return "行 \(line + 1)，列 \(pos - starts[line] + 1)" + statusSuffix
    }

    init(_ url: URL, content: DocumentContent) {
        persistence = DocumentPersistence(url: url)
        statusSuffix = "     UTF-8     \(url.pathExtension.uppercased())"
        super.init(.bg)
        persistence.delegate = self

        configurePreview()
        switch content {
        case .filePreview:
            persistence.recordFileBaseline()
        case let .text(value, index):
            configureTextEditor()
            apply(value, index: index)
        }
        persistence.startWatching()
    }

    required init?(coder: NSCoder) { fatalError() }

    private func configurePreview() {
        guard let kind = PreviewKind(url) else { return }
        let pane = Preview(kind, url: url)
        preview = pane
        pane.sessionChanged = { [weak self, weak pane] in
            guard let self, let pane else { return }
            dirty = pane.sessionDirty
            conflict = pane.sessionConflict
            changed()
        }
        pane.sessionSaved = { [weak self] in
            guard let self else { return }
            persistence.recordFileBaseline()
            persistence.startWatching()
        }
        pane.edited = { [weak self] value in
            guard let self else { return }
            text.string = value
            if persistence.textDidChange() { changed() }
            selection()
        }
        pane.sourceRequested = { [weak self] in self?.showSource() }
        pane.modeChanged = { [weak self] in
            guard let self else { return }
            needsLayout = true
            layoutSubtreeIfNeeded()
            if preview?.showing == false {
                rebuild()
                text.undoManager?.removeAllActions(withTarget: text)
            }
            if preview?.showing == true { preview?.update(text.string, force: true) }
            window?.makeFirstResponder(focusView)
            selection()
        }
        add(pane)
    }

    func canRelocate(to target: URL) -> Bool {
        let kind = PreviewKind(target)
        // An unopened HTML source has no text buffer to hand to a plain-text editor.
        if filePreview && preview?.kind == .html { return kind == .html }
        return (preview?.kind.isTextBacked == false) == (kind?.isTextBacked == false)
    }

    // The preview owns URL-specific resources and Office save sessions. Rebind them
    // after a successful rename, keeping the source editor and its undo history.
    func relocate(to target: URL) {
        cancelSourceLoad()
        let wasSource = preview?.showing == false
        preview?.teardown()
        preview?.removeFromSuperview()
        preview = nil
        statusSuffix = "     UTF-8     \(target.pathExtension.uppercased())"
        persistence.relocate(to: target)
        configurePreview()
        if !filePreview {
            gutter.isHidden = false
            scroll.isHidden = false
            if wasSource { preview?.toggle() }
            rebuild()
        }
        persistence.startWatching()
        checkDisk(fileEvent: true)
        needsLayout = true
    }

    func teardown() {
        cancelSourceLoad()
        persistence.teardown()
        syntax.cancel()
        preview?.teardown()
    }

    private func configureTextEditor() {
        filePreview = false
        gutter.doc = self
        add(gutter, scroll)

        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.findBarPosition = .belowContent
        scroll.drawsBackground = false

        text.frame = NSRect(x: 0, y: 0, width: 500, height: 300)
        text.isRichText = false
        text.allowsUndo = true
        text.usesFindBar = true
        text.useEditingMenu()
        text.isAutomaticQuoteSubstitutionEnabled = false
        text.isAutomaticDashSubstitutionEnabled = false
        text.isAutomaticSpellingCorrectionEnabled = false
        text.isContinuousSpellCheckingEnabled = false
        text.isAutomaticTextReplacementEnabled = false
        text.isAutomaticTextCompletionEnabled = false
        text.isHorizontallyResizable = true
        text.isVerticallyResizable = true
        text.maxSize = NSSize(width: 1e9, height: 1e9)
        text.textContainer?.widthTracksTextView = false
        text.textContainer?.containerSize = text.maxSize
        text.textContainerInset = NSSize(width: 5, height: 12)
        text.backgroundColor = .bg
        text.textColor = .fg
        text.insertionPointColor = .accent
        text.font = .monospacedSystemFont(ofSize: FontSize.code, weight: .regular)

        let paragraph = NSMutableParagraphStyle()
        paragraph.lineSpacing = 5
        paragraph.tabStops = []
        paragraph.defaultTabInterval = 38
        text.defaultParagraphStyle = paragraph
        text.selectedTextAttributes = [.backgroundColor: NSColor.textSelection]

        scroll.documentView = text
        text.delegate = self
        EditorPane.deferFileDrops(in: text)
        text.textStorage?.delegate = self
        // Only the viewport is laid out, so opening and scrolling large files stays cheap.
        text.layoutManager?.allowsNonContiguousLayout = true
        syntax.visibleRange = { [weak self] in self?.paintableRange() ?? NSRange(location: 0, length: 0) }
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(scrolled),
            name: NSView.boundsDidChangeNotification,
            object: scroll.contentView
        )
    }

    override func layout() {
        super.layout()
        let top: CGFloat = preview == nil ? 0 : Preview.barHeight
        if let preview {
            preview.place(0, 0, bounds.width, preview.showing ? bounds.height : top)
            if filePreview { return }
            gutter.isHidden = preview.showing
            scroll.isHidden = preview.showing
            if preview.showing { return }
        }
        gutter.place(0, top, gutterWidth, bounds.height - top)
        scroll.place(gutterWidth, top, bounds.width - gutterWidth, bounds.height - top)
        text.minSize = scroll.contentSize
        text.setFrameSize(
            NSSize(
                width: max(text.bounds.width, scroll.contentSize.width),
                height: max(text.bounds.height, scroll.contentSize.height)
            )
        )
        syntax.paintVisible(on: text.layoutManager)
    }

    func becameVisible() {
        guard let preview else { return }
        let force = needsPreviewSync
        needsPreviewSync = false
        preview.update(filePreview ? nil : text.string, force: force)
    }

    override func viewDidHide() {
        super.viewDidHide()
        cancelSourceLoad()
        preview?.pause()
    }

    private func cancelSourceLoad() {
        guard let loadingSource else { return }
        loadingSource.cancel()
        self.loadingSource = nil
        preview?.setLoadingSource(false)
    }

    /// Source mode and both find commands share the same deferred HTML load.
    func showSource(then: @escaping (Document) -> Void = { _ in }) {
        guard preview?.kind.isTextBacked != false else { return }
        guard filePreview else { activateSource(then: then); return }
        guard loadingSource == nil else { return }
        preview?.setLoadingSource(true)
        loadingSource = Task { [weak self, url] in
            let result = await DocumentContent.load(url, forEditing: true)
            guard let self, !Task.isCancelled else { return }
            self.loadingSource = nil
            self.preview?.setLoadingSource(false)
            guard case let .text(value, index) = result else {
                _ = Alerts.choose("无法编辑源码", detail: "请确认文件可读取，且内容为不含空字节的 UTF-8 文本。", choices: ["好"])
                return
            }
            self.configureTextEditor()
            self.apply(value, index: index, syncPreview: false)
            self.activateSource(then: then)
        }
    }

    private func activateSource(then: (Document) -> Void) {
        if preview?.showing == true { preview?.displaySource() }
        else { window?.makeFirstResponder(text) }
        then(self)
    }

    // MARK: - Line index & syntax highlighting

    func row(_ pos: Int) -> Int { starts.row(at: pos) }

    @objc private func scrolled() {
        gutter.needsDisplay = true
        syntax.paintVisible(on: text.layoutManager)
    }

    /// The viewport plus one screen above and below, in character offsets.
    private func paintableRange() -> NSRange {
        guard let layout = text.layoutManager, let container = text.textContainer else {
            return NSRange(location: 0, length: 0)
        }
        var box = scroll.contentView.bounds
        box.origin.y -= text.textContainerOrigin.y + box.height
        box.size.height *= 3
        return layout.characterRange(forGlyphRange: layout.glyphRange(forBoundingRect: box, in: container), actualGlyphRange: nil)
    }

    func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }

    func textStorage(_ storage: NSTextStorage, didProcessEditing mask: NSTextStorageEditActions,
                     range: NSRange, changeInLength delta: Int) {
        guard !applying, mask.contains(.editedCharacters) else { return }
        starts.update(storage.mutableString, range: range, delta: delta)
        persistence.recordEdit(range, length: storage.length)
        syntax.recordEdit(range, delta: delta, length: storage.length)
        pendingInsertion = range.length > 0 ? range : nil
    }

    func textDidChange(_ notification: Notification) {
        if let inserted = pendingInsertion, let storage = text.textStorage {
            syntax.inheritColor(into: inserted, text: storage.mutableString, layoutManager: text.layoutManager)
        }
        pendingInsertion = nil
        rebuild(incremental: true)
        if persistence.textDidChange() {
            changed()
        }
    }

    func textViewDidChangeSelection(_ notification: Notification) {
        gutter.setCurrentRow(row(text.selectedRange().location))
        selection()
    }

    private func snapshotNSString() -> NSString {
        (text.textStorage?.string.copy() as? NSString) ?? (text.string as NSString)
    }

    private func rebuild(incremental: Bool = false) {
        let width = GutterMetrics.width(lineCount: starts.count, digitWidth: Gutter.digitWidth)
        if width != gutterWidth {
            gutterWidth = width
            needsLayout = true
        }
        gutter.updateState(currentRow: row(text.selectedRange().location), lineCount: starts.count, force: !incremental)
        syntax.rebuild(
            snapshot: snapshotNSString(),
            file: url,
            starts: starts,
            layoutManager: text.layoutManager,
            incremental: incremental,
            suppressed: preview?.showing == true
        )
    }

    // MARK: - DocumentPersistenceDelegate & saving

    func persistenceFileDidChange(_ persistence: DocumentPersistence) {
        checkDisk(fileEvent: true)
    }

    func persistence(_ persistence: DocumentPersistence, reload text: String, index: LineIndex?) {
        apply(text, index: index)
    }

    func persistenceAutosaveIsDue(_ persistence: DocumentPersistence) {
        autosave()
    }

    func persistenceStateDidChange(_ persistence: DocumentPersistence) {
        changed()
    }

    func persistence(_ persistence: DocumentPersistence, userSaveDidFail outcome: SaveOutcome) {
        handleUserSaveFailure(outcome)
    }

    func checkDisk(fileEvent: Bool = false) {
        if filePreview {
            guard let change = persistence.checkPreviewDisk(fileEvent: fileEvent) else { return }
            if change.versionChanged {
                cancelSourceLoad()
                if preview?.editingOffice == true || !change.exists || !isHidden {
                    preview?.handleExternalDiskChange(exists: change.exists)
                } else {
                    needsPreviewSync = true
                }
            } else if preview?.editingOffice == true {
                preview?.handleExternalDiskChange(exists: change.exists)
            }
            return
        }
        persistence.checkTextDisk(fileEvent: fileEvent)
    }

    private func apply(_ value: String, index: LineIndex? = nil, syncPreview: Bool = true) {
        let cursor = text.selectedRange().location
        let scrollPoint = scroll.contentView.bounds.origin
        persistence.resetBaseline(value)
        applying = true
        starts = index ?? LineIndex(value)
        text.string = value
        applying = false
        text.undoManager?.removeAllActions()
        if syncPreview, window != nil {
            if isHidden { needsPreviewSync = true }
            else { preview?.update(value, force: true) }
        }
        rebuild()
        text.setSelectedRange(NSRange(location: min(cursor, starts.length), length: 0))
        scroll.contentView.scroll(to: scrollPoint)
    }

    // Idle saves and tab switches return immediately while writing off the main thread.
    func autosave() {
        if filePreview {
            _ = preview?.flushSession(force: false)
            return
        }
        guard dirty, !conflict, !persistence.hasPendingSave else { return }
        if text.hasMarkedText() || preview?.composing == true {
            persistence.scheduleAutosave()
            return
        }
        persistence.startBackgroundSave(userInitiated: false)
    }

    /// Manual save (⌘S). Writes in the background unless an external conflict requires confirmation.
    func save() {
        if filePreview {
            _ = preview?.flushSession(force: true)
            return
        }
        if conflict {
            handleUserSaveFailure(.conflict)
            return
        }
        persistence.startBackgroundSave(userInitiated: true)
    }

    @discardableResult
    private func handleUserSaveFailure(_ outcome: SaveOutcome) -> Bool {
        switch outcome {
        case .written:
            return true
        case .conflict:
            guard Alerts.confirm("磁盘上的文件已更改或被移除", detail: url.path, action: "用编辑器内容覆盖") else {
                return false
            }
            let retry = persistence.writeNow(text: text.string, automatic: false, overwritingConflict: true)
            if case .failed(let message) = retry {
                _ = Alerts.choose("无法保存 \(url.lastPathComponent)", detail: message, choices: ["好"])
                return false
            }
            return retry == .written
        case .failed(let message):
            _ = Alerts.choose("无法保存 \(url.lastPathComponent)", detail: message, choices: ["好"])
            return false
        }
    }

    private func saveBlockingForClose() -> Bool {
        persistence.finishPendingSave()
        if filePreview { return preview?.flushSession(force: true) ?? true }
        let outcome = persistence.writeNow(text: text.string, automatic: false)
        return handleUserSaveFailure(outcome)
    }

    @discardableResult
    func flushAutosave() -> Bool {
        persistence.finishPendingSave()
        if filePreview { return preview?.flushSession(force: false) ?? true }
        guard dirty else { return true }
        guard !conflict else { return false }
        if text.hasMarkedText() || preview?.composing == true {
            persistence.scheduleAutosave()
            return false
        }
        return persistence.writeNow(text: text.string, automatic: true) == .written
    }

    func mayClose() -> Bool {
        if filePreview { return preview?.mayCloseSession() ?? true }
        guard dirty, !flushAutosave() else { return true }
        persistence.cancelAutosave()
        let choice = Alerts.choose("保存对 \(url.lastPathComponent) 的修改？", detail: url.path, choices: ["保存", "取消", "不保存"])
        return choice == 2 || (choice == 0 && saveBlockingForClose())
    }
}
