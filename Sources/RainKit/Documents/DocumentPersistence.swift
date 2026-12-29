import AppCore
import Foundation
import RainSyntax

/// Receives the events of a `DocumentPersistence`. Rain's `Document` is the main conformer.
@MainActor
package protocol DocumentPersistenceDelegate: AnyObject {
    /// The live editor buffer. Persistence compares it with the last saved text to decide
    /// whether the document is dirty, and snapshots it for background writes.
    var persistenceText: NSString? { get }

    /// The watched file changed, or a disk check was postponed during a write. Call
    /// `checkTextDisk(fileEvent: true)` or `checkPreviewDisk(fileEvent: true)`.
    func persistenceFileDidChange(_ persistence: DocumentPersistence)

    /// The file changed on disk while the buffer was clean. Replace the buffer with `text`
    /// and call `resetBaseline(_:)`.
    func persistence(_ persistence: DocumentPersistence, reload text: String, index: LineIndex?)

    /// The idle autosave delay elapsed. Start a background save unless input is still composing.
    func persistenceAutosaveIsDue(_ persistence: DocumentPersistence)

    /// `dirty`, `conflict` or `saveNotice` may have changed.
    func persistenceStateDidChange(_ persistence: DocumentPersistence)

    /// A save the user asked for (⌘S) could not be written in the background.
    func persistence(_ persistence: DocumentPersistence, userSaveDidFail outcome: SaveOutcome)
}

/// Keeps a text document in sync with its file: change tracking against the last saved
/// text, debounced autosave, background writes and external-change detection.
///
/// Data-safety rules:
/// - A write only replaces the file when the disk still holds the last loaded or saved
///   text. Anything else is reported as a conflict and autosave pauses until the user
///   chooses to overwrite or the disk returns to the expected text.
/// - Edits made while a background write is running stay dirty and are saved next.
/// - Closing, renaming and quitting join any running write before continuing.
@MainActor
package final class DocumentPersistence {
    /// Idle time after the last edit before an autosave starts.
    package static let autosaveDelay: TimeInterval = 1.0

    package weak var delegate: DocumentPersistenceDelegate?

    private let disk: DocumentDisk
    package private(set) var url: URL
    /// The text last loaded from or written to disk.
    package private(set) var base = ""
    private var savedText: NSString = ""
    private var unsavedEdits = TextEdits()
    private var editsDuringSave = TextEdits()

    package var dirty = false
    package var conflict = false
    package private(set) var saveFailure: String?
    private var didAutosave = false

    private var lastVersion: String?
    private var watcher: AnyObject?
    private var autosaveTimer: Timer?
    private var pendingSave: BackgroundSave?
    private var pendingIsUserSave = false
    private var userSaveQueued = false
    // Invalidates disk reads that started before a newer write, reload or teardown.
    private var diskGeneration = 0
    private var checkAfterSave = false

    package init(url: URL, disk: DocumentDisk = .live) {
        self.url = url
        self.disk = disk
    }

    /// Short status for the path bar.
    package var saveNotice: String {
        if conflict { return dirty ? "磁盘已更改，自动保存暂停" : "磁盘文件已更改" }
        if saveFailure != nil { return "自动保存失败，按 ⌘S 重试" }
        if dirty { return "待保存" }
        return didAutosave ? "已自动保存" : ""
    }

    package var hasWarning: Bool { conflict || saveFailure != nil }
    package var hasPendingSave: Bool { pendingSave != nil }

    // MARK: - Baseline and watching

    private func diskVersion() -> String? {
        disk.version(url)
    }

    /// Adopts `value` as the text on disk, for example after loading or reloading.
    package func resetBaseline(_ value: String) {
        cancelAutosave()
        didAutosave = false
        saveFailure = nil
        base = value
        savedText = value as NSString
        unsavedEdits = TextEdits()
        lastVersion = diskVersion()
        dirty = false
        conflict = false
    }

    /// Records the current disk version for previews that read the file themselves.
    package func recordFileBaseline() {
        lastVersion = diskVersion()
    }

    package func relocate(to target: URL) {
        url = target
    }

    package func teardown() {
        diskGeneration += 1
        cancelAutosave()
        watcher = nil
    }

    /// (Re)opens the file watch. An atomic save replaces the inode, so every write and
    /// file event re-arms it.
    package func startWatching() {
        watcher = disk.watch(url) { [weak self] in
            guard let self else { return }
            delegate?.persistenceFileDidChange(self)
        }
    }

    // MARK: - Edits

    /// Call from `NSTextStorageDelegate` with the edited range in the new text.
    package func recordEdit(_ range: NSRange, length: Int) {
        unsavedEdits.include(range, length: length)
        if pendingSave != nil { editsDuringSave.include(range, length: length) }
    }

    /// Recomputes `dirty` after an edit and restarts the autosave delay.
    /// Returns true when any visible persistence state (`dirty`, `hasWarning`, `saveNotice`) changed.
    package func textDidChange() -> Bool {
        let previousDirty = dirty
        let previousWarning = hasWarning
        let previousNotice = saveNotice
        if pendingSave != nil {
            dirty = true
        } else if let text = delegate?.persistenceText {
            dirty = unsavedEdits.differs(text, from: savedText)
        }
        if !dirty { unsavedEdits = TextEdits() }
        didAutosave = false
        saveFailure = nil
        scheduleAutosave()
        return dirty != previousDirty || hasWarning != previousWarning || saveNotice != previousNotice
    }

    // MARK: - Disk checks

    /// The outcome of a disk check for a document that renders the file directly.
    package struct PreviewDiskChange: Equatable, Sendable {
        package let versionChanged: Bool
        package let exists: Bool

        package init(versionChanged: Bool, exists: Bool) {
            self.versionChanged = versionChanged
            self.exists = exists
        }
    }

    /// Checks a file-backed preview. Returns nil when nothing needs handling.
    package func checkPreviewDisk(fileEvent: Bool) -> PreviewDiskChange? {
        let current = diskVersion()
        let changed = current != lastVersion
        if fileEvent || changed { startWatching() }
        if changed {
            lastVersion = current
            return PreviewDiskChange(versionChanged: true, exists: current != nil)
        }
        return fileEvent ? PreviewDiskChange(versionChanged: false, exists: current != nil) : nil
    }

    /// Compares the file with the last saved text off the main actor. A clean buffer reloads
    /// external changes; a dirty one enters the conflict state and autosave pauses.
    @discardableResult
    package func checkTextDisk(fileEvent: Bool) -> Task<Void, Never>? {
        let current = diskVersion()
        if !fileEvent && !conflict && current != nil && current == lastVersion { return nil }
        if pendingSave != nil {
            checkAfterSave = true
            return nil
        }
        diskGeneration += 1
        let generation = diskGeneration
        let previous = base
        let file = url
        let io = disk
        return Task { [weak self] in
            let snapshot = await Self.readDisk(file, comparingTo: previous, disk: io)
            guard let self, url == file, generation == diskGeneration else { return }
            applyDiskSnapshot(snapshot, fileEvent: fileEvent)
        }
    }

    private struct DiskSnapshot: Sendable {
        let text: String?
        let differs: Bool
        let index: LineIndex?
    }

    @concurrent
    private static func readDisk(_ file: URL, comparingTo previous: String, disk: DocumentDisk) async -> DiskSnapshot {
        let current = try? disk.readText(file)
        let differs = current?.utf8.elementsEqual(previous.utf8) != true
        return DiskSnapshot(text: current, differs: differs, index: differs ? current.map(LineIndex.init) : nil)
    }

    private func applyDiskSnapshot(_ snapshot: DiskSnapshot, fileEvent: Bool) {
        let latest = diskVersion()
        if fileEvent || latest != lastVersion || watcher == nil { startWatching() }
        lastVersion = latest

        let wasConflicted = conflict
        var reloaded = false
        if let diskText = snapshot.text, !dirty, snapshot.differs {
            delegate?.persistence(self, reload: diskText, index: snapshot.index)
            reloaded = true
        }
        conflict = snapshot.differs && !reloaded
        let conflictChanged = wasConflicted != conflict
        // Leaving the conflict state resumes autosave for edits made meanwhile.
        if conflictChanged { scheduleAutosave() }
        if reloaded || conflictChanged { delegate?.persistenceStateDidChange(self) }
    }

    // MARK: - Saving

    /// Restarts the idle delay. Does nothing while clean or in conflict.
    package func scheduleAutosave() {
        cancelAutosave()
        guard dirty, !conflict else { return }
        autosaveTimer = Timer.scheduledTimer(withTimeInterval: Self.autosaveDelay, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.delegate?.persistenceAutosaveIsDue(self)
            }
        }
    }

    package func cancelAutosave() {
        autosaveTimer?.invalidate()
        autosaveTimer = nil
    }

    /// Writes a snapshot of the buffer on a background queue without blocking the UI.
    ///
    /// `userInitiated` saves report conflicts and failures to the delegate, and a user save
    /// requested while another write is running is queued behind it instead of joining it.
    package func startBackgroundSave(userInitiated: Bool) {
        guard pendingSave == nil else {
            if userInitiated { userSaveQueued = true }
            return
        }
        guard dirty, !conflict, let text = delegate?.persistenceText else { return }
        cancelAutosave()
        diskGeneration += 1
        let snapshot = (text.copy() as? String) ?? (text as String)
        let task = BackgroundSave(url: url, base: base, value: snapshot, disk: disk)
        pendingSave = task
        pendingIsUserSave = userInitiated
        editsDuringSave = TextEdits()
        task.start { [weak self, weak task] in
            guard let self, let task, pendingSave === task else { return }
            let report = pendingIsUserSave || userSaveQueued
            guard let outcome = completePendingSave(userRequested: report), report else { return }
            switch outcome {
            case .written:
                if dirty { startBackgroundSave(userInitiated: true) }
            case .conflict, .failed:
                delegate?.persistence(self, userSaveDidFail: outcome)
            }
        }
    }

    /// Joins a running background write. Closing, renaming and quitting call this before
    /// touching the file, so a write never races with the operation that follows.
    @discardableResult
    package func finishPendingSave() -> SaveOutcome? {
        userSaveQueued = false
        return completePendingSave(userRequested: false)
    }

    private func completePendingSave(userRequested: Bool) -> SaveOutcome? {
        guard let task = pendingSave else { return nil }
        let outcome = task.finish()
        let userInitiated = pendingIsUserSave || userRequested
        pendingSave = nil
        pendingIsUserSave = false
        userSaveQueued = false
        switch outcome {
        case .written:
            base = task.value
            savedText = base as NSString
            unsavedEdits = editsDuringSave
            dirty = delegate?.persistenceText.map { unsavedEdits.differs($0, from: savedText) } ?? true
            didAutosave = !dirty && !userInitiated
            saveFailure = nil
            lastVersion = diskVersion()
            startWatching()
            if dirty { scheduleAutosave() }
        case .conflict:
            conflict = true
        case .failed(let message):
            saveFailure = message
        }
        delegate?.persistenceStateDidChange(self)
        if checkAfterSave {
            checkAfterSave = false
            delegate?.persistenceFileDidChange(self)
        }
        return outcome
    }

    /// Writes `text` on the calling (main) thread. Used where the caller must know the
    /// result before continuing: closing, renaming, quitting and confirmed overwrites.
    ///
    /// Without `overwritingConflict`, a file that no longer holds the last saved text is
    /// left untouched and `.conflict` is returned.
    package func writeNow(text: String, automatic: Bool, overwritingConflict: Bool = false) -> SaveOutcome {
        guard dirty || conflict else { return .written }
        cancelAutosave()
        diskGeneration += 1
        if !overwritingConflict {
            let current = try? disk.readText(url)
            if current?.utf8.elementsEqual(base.utf8) != true {
                conflict = true
                delegate?.persistenceStateDidChange(self)
                return .conflict
            }
        }
        do {
            try disk.writeText(text, url)
        } catch {
            saveFailure = error.localizedDescription
            delegate?.persistenceStateDidChange(self)
            return .failed(error.localizedDescription)
        }
        base = text
        savedText = base as NSString
        unsavedEdits = TextEdits()
        lastVersion = diskVersion()
        dirty = false
        conflict = false
        didAutosave = automatic
        saveFailure = nil
        startWatching()
        delegate?.persistenceStateDidChange(self)
        return .written
    }
}
