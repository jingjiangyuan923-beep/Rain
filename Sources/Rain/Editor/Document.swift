import AppCore
import AppKit
import RainSyntax

final class Document: Pane, NSTextViewDelegate, NSTextStorageDelegate {
    let scroll = NSScrollView()
    let text = NSTextView(usingTextLayoutManager: false)
    let gutter = Gutter(.bg)
    private(set) var preview: Preview?

    private let persistence: DocumentPersistence
    private let syntax = SyntaxCoordinator()
    private var applying = false
    private(set) var starts = LineIndex()
    private var needsPreviewSync = false
    private var wideGutter = false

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

    private var isBinary: Bool { preview?.kind.isTextBacked == false }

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
        return "行 \(line + 1)，列 \(pos - starts[line] + 1)     UTF-8     \(url.pathExtension.uppercased())"
    }

    init(_ url: URL, content: String, index: LineIndex? = nil) {
        persistence = DocumentPersistence(url: url)
        super.init(.bg)

        configurePreview()
        if isBinary {
            persistence.recordBinaryBaseline()
        } else {
            configureTextEditor()
            apply(content, index: index)
        }
        observe()
    }

    required init?(coder: NSCoder) { fatalError() }

    deinit { teardown() }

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
            persistence.recordBinaryBaseline()
            observe()
        }
        pane.edited = { [weak self] value in
            guard let self else { return }
            text.string = value
            modified()
        }
        pane.modeChanged = { [weak self] in
            guard let self else { return }
            needsLayout = true
            layoutSubtreeIfNeeded()
            if preview?.showing == false {
                rebuild()
                text.undoManager?.removeAllActions(withTarget: text)
            }
            preview?.update(text.string)
            window?.makeFirstResponder(focusView)
            selection()
        }
        add(pane)
    }

    // The preview owns URL-specific resources and Office save sessions. Rebind them
    // after a successful rename, keeping the source editor and its undo history.
    func relocate(to target: URL) {
        let wasSource = preview?.showing == false
        preview?.teardown()
        preview?.removeFromSuperview()
        preview = nil
        persistence.relocate(to: target)
        configurePreview()
        if !isBinary {
            gutter.isHidden = false
            scroll.isHidden = false
            if wasSource { preview?.toggle() }
            rebuild()
        }
        observe()
        checkDisk(fileEvent: true)
        needsLayout = true
    }

    func teardown() {
        persistence.teardown()
        syntax.cancel()
        preview?.teardown()
    }

    private func configureTextEditor() {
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
        text.selectedTextAttributes = [.backgroundColor: NSColor(0x395770)]

        scroll.documentView = text
        text.delegate = self
        text.textStorage?.delegate = self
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
            gutter.isHidden = preview.showing
            scroll.isHidden = preview.showing
            if preview.showing { return }
        }
        let gutterWidth: CGFloat = wideGutter ? 72 : 56
        gutter.place(0, top, gutterWidth, bounds.height - top)
        scroll.place(gutterWidth, top, bounds.width - gutterWidth, bounds.height - top)
        text.minSize = scroll.contentSize
        text.setFrameSize(
            NSSize(
                width: max(text.bounds.width, scroll.contentSize.width),
                height: max(text.bounds.height, scroll.contentSize.height)
            )
        )
    }

    func becameVisible() {
        guard let preview else { return }
        let force = needsPreviewSync
        needsPreviewSync = false
        preview.update(text.string, force: force)
    }

    // MARK: - Line index & syntax highlighting

    func row(_ pos: Int) -> Int { starts.row(at: pos) }

    @objc private func scrolled() { gutter.needsDisplay = true }

    func textView(_ view: NSTextView, menu: NSMenu, for event: NSEvent, at index: Int) -> NSMenu? {
        view.menu
    }

    func textStorage(_ storage: NSTextStorage, didProcessEditing mask: NSTextStorageEditActions,
                     range: NSRange, changeInLength delta: Int) {
        guard !applying, mask.contains(.editedCharacters) else { return }
        starts.update(storage.mutableString, range: range, delta: delta)
        persistence.recordEdit(range, length: storage.length)
        syntax.recordEdit(range, length: storage.length)
    }

    func textDidChange(_ notification: Notification) {
        rebuild(incremental: true)
        modified()
    }

    func textViewDidChangeSelection(_ notification: Notification) {
        scrolled()
        selection()
    }

    private func rebuild(incremental: Bool = false) {
        let needsWide = starts.count >= 10_000
        if needsWide != wideGutter {
            wideGutter = needsWide
            needsLayout = true
        }
        gutter.needsDisplay = true
        syntax.rebuild(
            text: text.string,
            file: url,
            starts: starts,
            layoutManager: text.layoutManager,
            incremental: incremental,
            suppressed: preview?.showing == true
        )
    }

    // MARK: - Disk watching, autosave & conflict handling

    private func observe() {
        persistence.observe { [weak self] in self?.checkDisk(fileEvent: true) }
    }

    func checkDisk(fileEvent: Bool = false) {
        if isBinary {
            persistence.checkBinaryDisk(fileEvent: fileEvent, observeAgain: { [weak self] in
                self?.checkDisk(fileEvent: true)
            }) { versionChanged, exists in
                if versionChanged {
                    if preview?.editingOffice == true || !exists || !isHidden {
                        preview?.handleExternalDiskChange(exists: exists)
                    } else {
                        needsPreviewSync = true
                    }
                } else if preview?.editingOffice == true {
                    preview?.handleExternalDiskChange(exists: exists)
                }
            }
            return
        }

        persistence.checkTextDisk(
            fileEvent: fileEvent,
            observeAgain: { [weak self] in self?.checkDisk(fileEvent: true) },
            onReload: { [weak self] disk, index in self?.apply(disk, index: index) },
            onStateChange: { [weak self] conflictChanged in
                guard let self else { return }
                if conflictChanged { self.scheduleSave() }
                self.changed()
            }
        )
    }

    private func apply(_ value: String, index: LineIndex? = nil) {
        let cursor = text.selectedRange().location
        let scrollPoint = scroll.contentView.bounds.origin
        persistence.resetBaseline(value)
        applying = true
        starts = index ?? LineIndex(value)
        text.layoutManager?.allowsNonContiguousLayout = starts.length > 250_000
        text.string = value
        applying = false
        text.undoManager?.removeAllActions()
        if window != nil {
            if isHidden { needsPreviewSync = true }
            else { preview?.update(value) }
        }
        rebuild()
        text.setSelectedRange(NSRange(location: min(cursor, value.utf16.count), length: 0))
        scroll.contentView.scroll(to: scrollPoint)
    }

    private func scheduleSave() {
        persistence.scheduleSave(isBinary: isBinary) { [weak self] in
            self?.autosaveWhenIdle()
        }
    }

    private func autosaveWhenIdle() {
        guard dirty, !conflict, !persistence.hasPendingSave else { return }
        guard starts.length > 250_000, !text.hasMarkedText(), preview?.composing != true else {
            flushAutosave()
            return
        }
        persistence.startBackgroundSave(text: text.string) { [weak self] in
            self?.finishPendingSave()
        }
    }

    private func finishPendingSave() {
        guard let storage = text.textStorage?.mutableString else { return }
        persistence.finishPendingSave(
            storage: storage,
            observeAgain: { [weak self] in self?.checkDisk(fileEvent: true) },
            reschedule: { [weak self] in self?.scheduleSave() },
            onChanged: { [weak self] in self?.changed() },
            onRecheckDisk: { [weak self] in self?.checkDisk(fileEvent: true) }
        )
    }

    private func modified() {
        guard let storage = text.textStorage?.mutableString else { return }
        if persistence.markModified(storage: storage, schedule: { scheduleSave() }) {
            changed()
        }
        selection()
    }

    @discardableResult
    func flushAutosave() -> Bool {
        finishPendingSave()
        if isBinary { return preview?.flushSession(force: false) ?? true }
        guard dirty else { return true }
        guard !conflict else { return false }
        if text.hasMarkedText() || preview?.composing == true {
            scheduleSave()
            return false
        }
        return save(automatic: true)
    }

    @discardableResult
    func save(automatic: Bool = false) -> Bool {
        finishPendingSave()
        if isBinary { return preview?.flushSession(force: !automatic) ?? true }
        return persistence.writeSynchronously(
            text: text.string,
            automatic: automatic,
            observeAgain: { [weak self] in self?.checkDisk(fileEvent: true) },
            onChanged: { [weak self] in self?.changed() }
        )
    }

    func mayClose() -> Bool {
        if isBinary { return preview?.mayCloseSession() ?? true }
        guard dirty, !flushAutosave() else { return true }
        persistence.cancelTimer()
        let choice = Alerts.choose("保存对 \(url.lastPathComponent) 的修改？", detail: url.path, choices: ["保存", "取消", "不保存"])
        return choice == 2 || (choice == 0 && save())
    }

    static func open(_ url: URL, done: @escaping (Document?) -> Void) {
        let target = url.resolvingSymlinksInPath()
        DispatchQueue.global(qos: .userInitiated).async {
            let binary = PreviewKind(target)?.isTextBacked == false
            let value: String? = binary
                ? (FileManager.default.isReadableFile(atPath: target.path) ? "" : nil)
                : (try? readUTF8File(target, limit: nil))
            let index = binary ? nil : value.map(LineIndex.init)
            DispatchQueue.main.async {
                done(value.map { Document(target, content: $0, index: index) })
            }
        }
    }
}
