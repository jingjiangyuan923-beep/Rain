import AppCore
import AppKit

final class Gutter: Pane {
    weak var doc: Document?

    override func draw(_ dirtyRect: NSRect) {
        super.draw(dirtyRect)
        guard let doc,
              let layout = doc.text.layoutManager,
              let container = doc.text.textContainer else { return }
        let offset = doc.text.textContainerOrigin.y - doc.scroll.contentView.bounds.minY
        let current = doc.row(doc.text.selectedRange().location)
        let font = NSFont.monospacedDigitSystemFont(ofSize: FontSize.gutter, weight: .regular)

        func drawNumber(_ index: Int, y: CGFloat) {
            let label = "\(index + 1)" as NSString
            let attrs: [NSAttributedString.Key: Any] = [
                .font: font,
                .foregroundColor: index == current ? NSColor.fg : NSColor.dim
            ]
            let x = bounds.width - 7 - label.size(withAttributes: attrs).width
            label.draw(at: NSPoint(x: x, y: y + offset + 2), withAttributes: attrs)
        }

        var box = doc.scroll.contentView.bounds
        box.origin.y -= doc.text.textContainerOrigin.y
        let range = layout.glyphRange(forBoundingRect: box, in: container)
        layout.enumerateLineFragments(forGlyphRange: range) { rect, _, _, glyphs, _ in
            let pos = layout.characterIndexForGlyph(at: glyphs.location)
            let index = doc.row(pos)
            if doc.starts[index] == pos { drawNumber(index, y: rect.minY) }
        }
        if layout.extraLineFragmentTextContainer != nil {
            drawNumber(doc.starts.count - 1, y: layout.extraLineFragmentRect.minY)
        }
    }
}

final class Document: Pane, NSTextViewDelegate, NSTextStorageDelegate {
    let scroll = NSScrollView()
    let text = NSTextView(usingTextLayoutManager: false)
    let gutter = Gutter(.bg)
    private(set) var url: URL
    private(set) var preview: Preview?

    private(set) var base = ""
    private var savedText: NSString = ""
    private var unsavedEdits = TextEdits()
    private var applying = false
    var dirty = false
    var conflict = false
    private(set) var starts = LineIndex()
    var changed: () -> Void = {}
    var selection: () -> Void = {}

    private var isBinary: Bool { preview?.kind.isTextBacked == false }
    private var lastVersion: String?
    private var watcher: Watch?
    private var highlightRevision = 0
    private var pendingHighlight: DispatchWorkItem?
    private var syntaxTree: SyntaxTree?
    private var syntaxEdits = TextEdits()
    private(set) var lastPaintRange: NSRange?
    private var saveTimer: Timer?
    private var pendingSave: BackgroundSave?
    private var editsDuringSave = TextEdits()
    private var diskGeneration = 0
    private var checkAfterSave = false
    private var saveFailure: String?
    private var didAutosave = false
    private var needsPreviewSync = false
    private var wideGutter = false

    var focusView: NSView {
        if let preview, preview.showing { return preview.focusView }
        return text
    }

    var saveNotice: String {
        if let notice = preview?.sessionNotice { return notice }
        if conflict { return dirty ? "磁盘已更改，自动保存暂停" : "磁盘文件已更改" }
        if saveFailure != nil { return "自动保存失败，按 ⌘S 重试" }
        if dirty { return "待保存" }
        return didAutosave ? "已自动保存" : ""
    }

    var warning: Bool {
        conflict || saveFailure != nil || preview?.sessionWarning == true
    }

    var status: String {
        if let preview, preview.showing || preview.editingOffice { return preview.statusLabel }
        let pos = text.selectedRange().location
        let line = row(pos)
        return "行 \(line + 1)，列 \(pos - starts[line] + 1)     UTF-8     \(url.pathExtension.uppercased())"
    }

    init(_ url: URL, content: String, index: LineIndex? = nil) {
        self.url = url
        super.init(.bg)

        configurePreview(size: content.utf8.count)
        if isBinary {
            lastVersion = diskVersion()
        } else {
            configureTextEditor()
            apply(content, index: index)
        }
        observe()
    }

    private func configurePreview(size: Int) {
        guard size <= TextLimits.preview else { return }
        if let kind = PreviewKind(url) {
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
                lastVersion = diskVersion()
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
    }

    // The preview owns URL-specific resources and Office save sessions. Rebind them
    // after a successful rename, keeping the source editor and its undo history.
    func relocate(to target: URL) {
        let wasSource = preview?.showing == false
        preview?.teardown()
        preview?.removeFromSuperview()
        preview = nil
        url = target
        configurePreview(size: text.string.utf8.count)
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

    required init?(coder: NSCoder) { fatalError() }

    deinit { teardown() }

    func teardown() {
        diskGeneration += 1
        saveTimer?.invalidate()
        saveTimer = nil
        pendingHighlight?.cancel()
        highlightRevision += 1
        pendingHighlight = nil
        syntaxTree = nil
        watcher = nil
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
        unsavedEdits.include(range, length: storage.length)
        if pendingSave != nil { editsDuringSave.include(range, length: storage.length) }
        highlightRevision += 1
        syntaxEdits.include(range, length: storage.length)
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
        pendingHighlight?.cancel()
        pendingHighlight = nil
        lastPaintRange = nil
        if !incremental {
            syntaxTree = nil
            syntaxEdits = TextEdits()
        }
        highlightRevision += 1
        let revision = highlightRevision
        guard preview?.showing != true else { return }
        if incremental, syntaxTree == nil, starts.length > Syntax.maximumLength || Grammar(file: url) == nil {
            lastPaintRange = .init(location: 0, length: 0)
            return
        }
        pendingHighlight = Syntax.highlight(text.string, file: url, starts: starts,
                                            previous: syntaxTree, edits: syntaxEdits) { [weak self] result in
            guard let self, highlightRevision == revision, let layout = text.layoutManager else { return }
            Syntax.paint(result, on: layout)
            lastPaintRange = result.range
            syntaxTree = result.tree
            syntaxEdits = TextEdits()
            pendingHighlight = nil
        }
    }

    // MARK: - Disk watching, autosave & conflict handling

    private func diskVersion() -> String? {
        guard let attr = try? FileManager.default.attributesOfItem(atPath: url.path),
              let date = attr[.modificationDate] as? Date else { return nil }
        return "\(date.timeIntervalSinceReferenceDate)-\(attr[.size] ?? 0)-\(attr[.systemFileNumber] ?? 0)"
    }

    private func observe() {
        watcher = Watch(url) { [weak self] in self?.checkDisk(fileEvent: true) }
    }

    func checkDisk(fileEvent: Bool = false) {
        let current = diskVersion()

        if isBinary {
            if fileEvent { observe() }
            if current != lastVersion {
                lastVersion = current
                observe()
                if preview?.editingOffice == true || current == nil || !isHidden {
                    preview?.handleExternalDiskChange(exists: current != nil)
                } else {
                    needsPreviewSync = true
                }
            } else if fileEvent, preview?.editingOffice == true {
                preview?.handleExternalDiskChange(exists: current != nil)
            }
            return
        }

        if !fileEvent && !conflict && current != nil && current == lastVersion { return }

        if pendingSave != nil { checkAfterSave = true; return }
        diskGeneration += 1
        let generation = diskGeneration
        let previous = base
        let file = url
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let disk = try? readUTF8File(file, limit: TextLimits.source)
            let differs = disk?.utf8.elementsEqual(previous.utf8) != true
            let index = differs ? disk.map(LineIndex.init) : nil
            DispatchQueue.main.async { [weak self] in
                guard let self, url == file, generation == diskGeneration else { return }
                let latest = diskVersion()
                if fileEvent || latest != lastVersion || watcher == nil { observe() }
                lastVersion = latest

                let wasConflicted = conflict
                var reloaded = false
                if let disk, !dirty, differs {
                    apply(disk, index: index)
                    reloaded = true
                }
                conflict = differs && !reloaded
                if wasConflicted != conflict { scheduleSave() }
                if reloaded || wasConflicted != conflict { changed() }
            }
        }
    }

    private func apply(_ value: String, index: LineIndex? = nil) {
        let cursor = text.selectedRange().location
        let scrollPoint = scroll.contentView.bounds.origin
        saveTimer?.invalidate()
        saveTimer = nil
        didAutosave = false
        saveFailure = nil
        base = value
        savedText = value as NSString
        unsavedEdits = TextEdits()
        lastVersion = diskVersion()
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
        dirty = false
        conflict = false
    }

    private func scheduleSave() {
        saveTimer?.invalidate()
        saveTimer = nil
        guard dirty, !conflict, !isBinary else { return }
        saveTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: false) { [weak self] _ in
            self?.autosaveWhenIdle()
        }
    }

    private func autosaveWhenIdle() {
        guard dirty, !conflict, pendingSave == nil else { return }
        guard starts.length > 250_000, !text.hasMarkedText(), preview?.composing != true else {
            flushAutosave()
            return
        }
        diskGeneration += 1
        let task = BackgroundSave(url: url, base: base, value: text.string)
        pendingSave = task
        editsDuringSave = TextEdits()
        task.start { [weak self, weak task] in
            guard let self, let task, pendingSave === task else { return }
            finishPendingSave()
        }
    }

    private func finishPendingSave() {
        guard let task = pendingSave else { return }
        let outcome = task.finish()
        pendingSave = nil
        switch outcome {
        case .written:
            base = task.value
            savedText = base as NSString
            unsavedEdits = editsDuringSave
            dirty = unsavedEdits.differs(text.textStorage!.mutableString, from: savedText)
            didAutosave = !dirty
            saveFailure = nil
            lastVersion = diskVersion()
            observe()
            if dirty { scheduleSave() }
        case .conflict: conflict = true
        case .failed(let error): saveFailure = error.localizedDescription
        }
        changed()
        if checkAfterSave {
            checkAfterSave = false
            checkDisk(fileEvent: true)
        }
    }

    private func modified() {
        let previous = saveNotice
        dirty = pendingSave != nil || unsavedEdits.differs(text.textStorage!.mutableString, from: savedText)
        if !dirty { unsavedEdits = TextEdits() }
        didAutosave = false
        saveFailure = nil
        scheduleSave()
        if previous != saveNotice { changed() }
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
        guard dirty || conflict else { return true }
        saveTimer?.invalidate()
        saveTimer = nil

        diskGeneration += 1
        let disk = try? readUTF8File(url, limit: TextLimits.source)
        if disk?.utf8.elementsEqual(base.utf8) != true {
            conflict = true
            changed()
            if automatic { return false }
            guard prompt("磁盘上的文件已更改或被移除", url.path, ["取消", "用编辑器内容覆盖"]) == 1 else {
                return false
            }
        }

        do {
            try text.string.write(to: url, atomically: true, encoding: .utf8)
            base = text.string
            savedText = base as NSString
            unsavedEdits = TextEdits()
            lastVersion = diskVersion()
            dirty = false
            conflict = false
            didAutosave = automatic
            saveFailure = nil
            observe()
            changed()
            return true
        } catch {
            saveFailure = error.localizedDescription
            changed()
            if !automatic { NSApp.presentError(error) }
            return false
        }
    }

    func mayClose() -> Bool {
        if isBinary { return preview?.mayCloseSession() ?? true }
        guard dirty, !flushAutosave() else { return true }
        saveTimer?.invalidate()
        let choice = prompt("保存对 \(url.lastPathComponent) 的修改？", url.path, ["保存", "取消", "不保存"])
        return choice == 2 || (choice == 0 && save())
    }

    static func open(_ url: URL, done: @escaping (Document?) -> Void) {
        let target = url.resolvingSymlinksInPath()
        DispatchQueue.global(qos: .userInitiated).async {
            let binary = PreviewKind(target)?.isTextBacked == false
            let value: String? = binary
                ? (FileManager.default.isReadableFile(atPath: target.path) ? "" : nil)
                : (try? readUTF8File(target, limit: TextLimits.source))
            let index = binary ? nil : value.map(LineIndex.init)
            DispatchQueue.main.async {
                done(value.map { Document(target, content: $0, index: index) })
            }
        }
    }
}
