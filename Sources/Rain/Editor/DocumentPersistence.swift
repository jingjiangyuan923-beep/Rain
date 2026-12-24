import AppCore
import AppKit
import RainSyntax

/// Manages text document disk synchronization, debounced autosave, background writes, and external conflict detection.
@MainActor
final class DocumentPersistence {
    private(set) var url: URL
    private(set) var base = ""
    private var savedText: NSString = ""
    private var unsavedEdits = TextEdits()
    private var editsDuringSave = TextEdits()

    var dirty = false
    var conflict = false
    private(set) var saveFailure: String?
    private(set) var didAutosave = false

    private var lastVersion: String?
    private var watcher: FileWatch?
    private var saveTimer: Timer?
    private var pendingSave: BackgroundSave?
    private var diskGeneration = 0
    private var checkAfterSave = false

    init(url: URL) {
        self.url = url
    }

    var saveNotice: String {
        if conflict { return dirty ? "磁盘已更改，自动保存暂停" : "磁盘文件已更改" }
        if saveFailure != nil { return "自动保存失败，按 ⌘S 重试" }
        if dirty { return "待保存" }
        return didAutosave ? "已自动保存" : ""
    }

    var hasWarning: Bool { conflict || saveFailure != nil }

    func diskVersion() -> String? {
        guard let attr = try? FileManager.default.attributesOfItem(atPath: url.path),
              let date = attr[.modificationDate] as? Date else { return nil }
        return "\(date.timeIntervalSinceReferenceDate)-\(attr[.size] ?? 0)-\(attr[.systemFileNumber] ?? 0)"
    }

    func resetBaseline(_ value: String) {
        saveTimer?.invalidate()
        saveTimer = nil
        didAutosave = false
        saveFailure = nil
        base = value
        savedText = value as NSString
        unsavedEdits = TextEdits()
        lastVersion = diskVersion()
        dirty = false
        conflict = false
    }

    func recordFileBaseline() {
        lastVersion = diskVersion()
    }

    func relocate(to target: URL) {
        url = target
    }

    func teardown() {
        diskGeneration += 1
        saveTimer?.invalidate()
        saveTimer = nil
        watcher = nil
    }

    func observe(onEvent: @escaping () -> Void) {
        watcher = FileWatch(url, changed: onEvent)
    }

    func recordEdit(_ range: NSRange, length: Int) {
        unsavedEdits.include(range, length: length)
        if pendingSave != nil { editsDuringSave.include(range, length: length) }
    }

    func checkPreviewDisk(
        fileEvent: Bool,
        observeAgain: @escaping () -> Void,
        notify: (_ versionChanged: Bool, _ exists: Bool) -> Void
    ) {
        let current = diskVersion()
        if fileEvent { observe(onEvent: observeAgain) }
        if current != lastVersion {
            lastVersion = current
            observe(onEvent: observeAgain)
            notify(true, current != nil)
        } else if fileEvent {
            notify(false, current != nil)
        }
    }

    func checkTextDisk(
        fileEvent: Bool,
        observeAgain: @escaping () -> Void,
        onReload: @escaping (String, LineIndex?) -> Void,
        onStateChange: @escaping (_ shouldScheduleSave: Bool) -> Void
    ) {
        let current = diskVersion()
        if !fileEvent && !conflict && current != nil && current == lastVersion { return }
        if pendingSave != nil {
            checkAfterSave = true
            return
        }
        diskGeneration += 1
        let generation = diskGeneration
        let previous = base
        let file = url
        DispatchQueue.global(qos: .utility).async { [weak self] in
            let disk = try? readUTF8File(file, limit: nil)
            let differs = disk?.utf8.elementsEqual(previous.utf8) != true
            let index = differs ? disk.map(LineIndex.init) : nil
            DispatchQueue.main.async { [weak self] in
                guard let self, self.url == file, generation == self.diskGeneration else { return }
                let latest = self.diskVersion()
                if fileEvent || latest != self.lastVersion || self.watcher == nil {
                    self.observe(onEvent: observeAgain)
                }
                self.lastVersion = latest

                let wasConflicted = self.conflict
                var reloaded = false
                if let disk, !self.dirty, differs {
                    onReload(disk, index)
                    reloaded = true
                }
                self.conflict = differs && !reloaded
                let conflictChanged = wasConflicted != self.conflict
                if reloaded || conflictChanged {
                    onStateChange(conflictChanged)
                }
            }
        }
    }

    func markModified(
        storage: NSMutableString,
        schedule: () -> Void
    ) -> Bool {
        let previous = saveNotice
        dirty = pendingSave != nil || unsavedEdits.differs(storage, from: savedText)
        if !dirty { unsavedEdits = TextEdits() }
        didAutosave = false
        saveFailure = nil
        schedule()
        return previous != saveNotice
    }

    func scheduleSave(filePreview: Bool, fire: @escaping () -> Void) {
        saveTimer?.invalidate()
        saveTimer = nil
        guard dirty, !conflict, !filePreview else { return }
        saveTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: false) { _ in
            MainActor.assumeIsolated(fire)
        }
    }

    func cancelTimer() {
        saveTimer?.invalidate()
        saveTimer = nil
    }

    func startBackgroundSave(
        text: String,
        onComplete: @escaping () -> Void
    ) {
        cancelTimer()
        diskGeneration += 1
        let task = BackgroundSave(url: url, base: base, value: text)
        pendingSave = task
        editsDuringSave = TextEdits()
        task.start { [weak self, weak task] in
            guard let self, let task, self.pendingSave === task else { return }
            onComplete()
        }
    }

    var hasPendingSave: Bool { pendingSave != nil }

    func finishPendingSave(
        storage: NSMutableString,
        observeAgain: @escaping () -> Void,
        reschedule: () -> Void,
        onChanged: () -> Void,
        onRecheckDisk: () -> Void
    ) {
        guard let task = pendingSave else { return }
        let outcome = task.finish()
        pendingSave = nil
        switch outcome {
        case .written:
            base = task.value
            savedText = base as NSString
            unsavedEdits = editsDuringSave
            dirty = unsavedEdits.differs(storage, from: savedText)
            didAutosave = !dirty
            saveFailure = nil
            lastVersion = diskVersion()
            observe(onEvent: observeAgain)
            if dirty { reschedule() }
        case .conflict:
            conflict = true
        case .failed(let message):
            saveFailure = message
        }
        onChanged()
        if checkAfterSave {
            checkAfterSave = false
            onRecheckDisk()
        }
    }

    @discardableResult
    func writeSynchronously(
        text: String,
        automatic: Bool,
        observeAgain: @escaping () -> Void,
        onChanged: () -> Void
    ) -> Bool {
        guard dirty || conflict else { return true }
        cancelTimer()
        diskGeneration += 1
        let disk = try? readUTF8File(url, limit: nil)
        if disk?.utf8.elementsEqual(base.utf8) != true {
            conflict = true
            onChanged()
            if automatic { return false }
            guard Alerts.confirm("磁盘上的文件已更改或被移除", detail: url.path, action: "用编辑器内容覆盖") else {
                return false
            }
        }
        do {
            try text.write(to: url, atomically: true, encoding: .utf8)
            base = text
            savedText = base as NSString
            unsavedEdits = TextEdits()
            lastVersion = diskVersion()
            dirty = false
            conflict = false
            didAutosave = automatic
            saveFailure = nil
            observe(onEvent: observeAgain)
            onChanged()
            return true
        } catch {
            saveFailure = error.localizedDescription
            onChanged()
            if !automatic { NSApp.presentError(error) }
            return false
        }
    }
}
