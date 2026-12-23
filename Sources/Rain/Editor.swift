import AppKit

private func readUTF8File(_ url: URL) throws -> String {
    let attrs = try url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
    guard attrs.isRegularFile == true, let size = attrs.fileSize, size <= 4_194_304 else {
        throw CocoaError(.fileReadTooLarge)
    }
    let data = try Data(contentsOf: url)
    guard !data.contains(0), let text = String(data: data, encoding: .utf8) else {
        throw CocoaError(.fileReadInapplicableStringEncoding)
    }
    return text
}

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

final class Document: Pane, NSTextViewDelegate {
    private static let tokens = try! NSRegularExpression(
        pattern: ##"(?m)(//[^\n]*|^\s*#[^\n]*)|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|\b(import|from|as|class|struct|actor|protocol|extension|public|final|private|self|let|var|const|func|function|def|async|await|return|if|else|for|while|in|try|catch|throw|guard|case|switch|type|interface|export|default|enum|override|new|true|false|null|nil)\b|\b(\d+(?:\.\d+)?)\b|\b([A-Z]\w*)\b|(\b\w+)(?=\()"##
    )
    private static let tokenColors = [0x808b97, 0xe5a47d, 0x79b8ff, 0xf2c879, 0xa5d6ff, 0xd2e3fc].map(NSColor.init)

    let scroll = NSScrollView()
    let text = NSTextView(usingTextLayoutManager: false)
    let gutter = Gutter(.bg)
    private(set) var url: URL
    private(set) var preview: Preview?

    var base = ""
    var dirty = false
    var conflict = false
    var starts = [0]
    var changed: () -> Void = {}
    var selection: () -> Void = {}

    private var isBinary: Bool { preview?.kind.isTextBacked == false }
    private var lastVersion: String?
    private var watcher: Watch?
    private var pendingHighlight: DispatchWorkItem?
    private var saveTimer: Timer?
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

    init(_ url: URL, content: String) {
        self.url = url
        super.init(.bg)

        configurePreview()
        if isBinary {
            lastVersion = diskVersion()
        } else {
            configureTextEditor()
            apply(content)
        }
        observe()
    }

    private func configurePreview() {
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

    required init?(coder: NSCoder) { fatalError() }

    deinit { teardown() }

    func teardown() {
        saveTimer?.invalidate()
        saveTimer = nil
        pendingHighlight?.cancel()
        pendingHighlight = nil
        watcher = nil
        preview?.teardown()
    }

    private func configureTextEditor() {
        gutter.doc = self
        add(gutter, scroll)

        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.drawsBackground = false

        text.frame = NSRect(x: 0, y: 0, width: 500, height: 300)
        text.isRichText = false
        text.allowsUndo = true
        text.usesFindBar = true
        text.isAutomaticQuoteSubstitutionEnabled = false
        text.isAutomaticDashSubstitutionEnabled = false
        text.isAutomaticSpellingCorrectionEnabled = false
        text.isContinuousSpellCheckingEnabled = false
        text.isAutomaticTextReplacementEnabled = false
        text.isAutomaticTextCompletionEnabled = false
        text.isHorizontallyResizable = true
        text.isVerticallyResizable = true
        text.maxSize = NSSize(width: 1e7, height: 1e7)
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
        text.selectedTextAttributes = [.backgroundColor: NSColor(0x304c61)]

        scroll.documentView = text
        text.delegate = self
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

    func row(_ pos: Int) -> Int {
        var lo = 0, hi = starts.count
        while lo + 1 < hi {
            let mid = (lo + hi) / 2
            if starts[mid] <= pos { lo = mid } else { hi = mid }
        }
        return lo
    }

    @objc private func scrolled() { gutter.needsDisplay = true }

    func textDidChange(_ notification: Notification) {
        rebuild()
        modified()
    }

    func textViewDidChangeSelection(_ notification: Notification) {
        scrolled()
        selection()
    }

    private func rebuild() {
        starts = [0]
        for (i, unit) in text.string.utf16.enumerated() where unit == 10 {
            starts.append(i + 1)
        }
        let needsWide = starts.count >= 10_000
        if needsWide != wideGutter {
            wideGutter = needsWide
            needsLayout = true
        }
        gutter.needsDisplay = true
        pendingHighlight?.cancel()
        let job = DispatchWorkItem { [weak self] in self?.highlight() }
        pendingHighlight = job
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.09, execute: job)
    }

    // Lightweight regex highlighter; skipped for large files to stay responsive.
    private func highlight() {
        guard let layout = text.layoutManager else { return }
        let value = text.string
        let range = NSRange(location: 0, length: value.utf16.count)
        layout.removeTemporaryAttribute(.foregroundColor, forCharacterRange: range)
        guard range.length <= 250_000,
              !["md", "markdown", "txt"].contains(url.pathExtension.lowercased()) else { return }
        Self.tokens.enumerateMatches(in: value, range: range) { match, _, _ in
            guard let match else { return }
            for i in 1..<match.numberOfRanges where match.range(at: i).location != NSNotFound {
                layout.addTemporaryAttribute(.foregroundColor, value: Self.tokenColors[i - 1], forCharacterRange: match.range)
                break
            }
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

        let previous = base
        let file = url
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let disk = try? readUTF8File(file)
            DispatchQueue.main.async { [weak self] in
                guard let self, url == file, base.utf8.elementsEqual(previous.utf8) else { return }
                let latest = diskVersion()
                if fileEvent || latest != lastVersion || watcher == nil { observe() }
                lastVersion = latest

                let wasConflicted = conflict
                var reloaded = false
                if let disk, !dirty, !disk.utf8.elementsEqual(base.utf8) {
                    apply(disk)
                    reloaded = true
                }
                conflict = disk == nil || !(disk?.utf8.elementsEqual(base.utf8) ?? false)
                if wasConflicted != conflict { scheduleSave() }
                if reloaded || wasConflicted != conflict { changed() }
            }
        }
    }

    private func apply(_ value: String) {
        let cursor = text.selectedRange().location
        let scrollPoint = scroll.contentView.bounds.origin
        saveTimer?.invalidate()
        saveTimer = nil
        didAutosave = false
        saveFailure = nil
        base = value
        lastVersion = diskVersion()
        text.string = value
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
            self?.flushAutosave()
        }
    }

    private func modified() {
        let previous = saveNotice
        dirty = !base.utf8.elementsEqual(text.string.utf8)
        didAutosave = false
        saveFailure = nil
        scheduleSave()
        if previous != saveNotice { changed() }
        selection()
    }

    @discardableResult
    func flushAutosave() -> Bool {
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
        if isBinary { return preview?.flushSession(force: !automatic) ?? true }
        guard dirty || conflict else { return true }
        saveTimer?.invalidate()
        saveTimer = nil

        let disk = try? readUTF8File(url)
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
                : (try? readUTF8File(target))
            DispatchQueue.main.async {
                done(value.map { Document(target, content: $0) })
            }
        }
    }
}
