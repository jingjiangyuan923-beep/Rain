import AppCore
import Foundation
import os
import RainKit
import RainSyntax
import Testing

@MainActor
private final class TestPersistenceHost: DocumentPersistenceDelegate {
    let buffer = NSMutableString()
    var reloads: [(text: String, lineCount: Int?)] = []
    var fileChanges = 0
    var autosaveDue = 0
    var stateChanges = 0
    var failures: [SaveOutcome] = []

    var persistenceText: NSString? { buffer }

    func set(_ text: String) {
        buffer.setString(text)
    }

    func replace(in range: NSRange, with replacement: String, notifying persistence: DocumentPersistence) -> Bool {
        buffer.replaceCharacters(in: range, with: replacement)
        let editedRange = NSRange(location: range.location, length: replacement.utf16.count)
        persistence.recordEdit(editedRange, length: buffer.length)
        return persistence.textDidChange()
    }

    func persistenceFileDidChange(_ persistence: DocumentPersistence) {
        fileChanges += 1
    }

    func persistence(_ persistence: DocumentPersistence, reload text: String, index: LineIndex?) {
        reloads.append((text, index?.count))
        buffer.setString(text)
        persistence.resetBaseline(text)
    }

    func persistenceAutosaveIsDue(_ persistence: DocumentPersistence) {
        autosaveDue += 1
    }

    func persistenceStateDidChange(_ persistence: DocumentPersistence) {
        stateChanges += 1
    }

    func persistence(_ persistence: DocumentPersistence, userSaveDidFail outcome: SaveOutcome) {
        failures.append(outcome)
    }
}

private final class MemoryDisk: Sendable {
    private struct Entry {
        var revision: Int
        var text: String
    }

    private struct State {
        var files: [String: Entry] = [:]
        var nextRevision = 1
        var failWrites = false
    }

    private final class WatchToken {}

    private let state = OSAllocatedUnfairLock(initialState: State())

    func put(_ text: String, at url: URL) {
        state.withLock { current in
            let rev = current.nextRevision
            current.nextRevision += 1
            current.files[url.path] = Entry(revision: rev, text: text)
        }
    }

    func remove(_ url: URL) {
        state.withLock { current in
            _ = current.files.removeValue(forKey: url.path)
        }
    }

    func text(at url: URL) -> String? {
        state.withLock { $0.files[url.path]?.text }
    }

    func setFailWrites(_ fail: Bool) {
        state.withLock { $0.failWrites = fail }
    }

    var interface: DocumentDisk {
        DocumentDisk(
            version: { [state] url in
                state.withLock { current in
                    guard let entry = current.files[url.path] else { return nil }
                    return "v\(entry.revision)-\(entry.text.utf8.count)"
                }
            },
            readText: { [state] url in
                try state.withLock { current in
                    guard let entry = current.files[url.path] else {
                        throw CocoaError(.fileReadNoSuchFile)
                    }
                    return entry.text
                }
            },
            writeText: { [state] value, url in
                try state.withLock { current in
                    if current.failWrites {
                        throw CocoaError(.fileWriteNoPermission)
                    }
                    let rev = current.nextRevision
                    current.nextRevision += 1
                    current.files[url.path] = Entry(revision: rev, text: value)
                }
            },
            watch: { _, _ in WatchToken() }
        )
    }
}

@Suite struct DocumentPersistenceTests {
    private static let virtualURL = URL(fileURLWithPath: "/virtual/project/main.swift", isDirectory: false)

    @MainActor
    @Test func resetBaselineClearsDirtyConflictAndWarnings() {
        let memory = MemoryDisk()
        memory.put("let x = 1\n", at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        persistence.dirty = true
        persistence.conflict = true
        host.set("let x = 1\n")
        persistence.resetBaseline("let x = 1\n")

        #expect(persistence.base == "let x = 1\n")
        #expect(!persistence.dirty)
        #expect(!persistence.conflict)
        #expect(!persistence.hasWarning)
        #expect(persistence.saveNotice.isEmpty)
    }

    @MainActor
    @Test func editsMarkDirtyAndRevertingToBaselineClearsDirty() {
        let memory = MemoryDisk()
        let initial = "hello\nworld\n"
        memory.put(initial, at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        host.set(initial)
        persistence.resetBaseline(initial)

        let changedOnEdit = host.replace(in: NSRange(location: 6, length: 5), with: "swift", notifying: persistence)
        #expect(changedOnEdit)
        #expect(persistence.dirty)
        #expect(persistence.saveNotice == "待保存")

        // A second edit while already dirty keeps the same save notice without redundant tab refreshes.
        let changedOnSecondEdit = host.replace(in: NSRange(location: 11, length: 0), with: "!", notifying: persistence)
        #expect(!changedOnSecondEdit)
        #expect(persistence.dirty)

        // Undoing back to the saved text returns the document to the clean state.
        let changedOnRevert = host.replace(in: NSRange(location: 6, length: 6), with: "world", notifying: persistence)
        #expect(changedOnRevert)
        #expect(!persistence.dirty)
        #expect(persistence.saveNotice.isEmpty)
    }

    @MainActor
    @Test func externalDiskChangeReloadsCleanBuffer() async {
        let memory = MemoryDisk()
        memory.put("v1\n", at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        host.set("v1\n")
        persistence.resetBaseline("v1\n")

        memory.put("v2\nline2\n", at: Self.virtualURL)
        await persistence.checkTextDisk(fileEvent: true)?.value

        #expect(host.reloads.count == 1)
        #expect(host.reloads.first?.text == "v2\nline2\n")
        #expect(host.reloads.first?.lineCount == 3)
        #expect(host.buffer as String == "v2\nline2\n")
        #expect(persistence.base == "v2\nline2\n")
        #expect(!persistence.dirty)
        #expect(!persistence.conflict)
    }

    @MainActor
    @Test func externalDiskChangeEntersConflictOnDirtyBufferUntilResolved() async {
        let memory = MemoryDisk()
        memory.put("original\n", at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        host.set("original\n")
        persistence.resetBaseline("original\n")
        _ = host.replace(in: NSRange(location: 0, length: 8), with: "local edit", notifying: persistence)

        memory.put("external edit\n", at: Self.virtualURL)
        await persistence.checkTextDisk(fileEvent: true)?.value

        #expect(host.reloads.isEmpty)
        #expect(persistence.dirty)
        #expect(persistence.conflict)
        #expect(persistence.hasWarning)
        #expect(persistence.saveNotice == "磁盘已更改，自动保存暂停")

        // Background autosave refuses to overwrite an active conflict.
        persistence.startBackgroundSave(userInitiated: false)
        #expect(!persistence.hasPendingSave)
        #expect(memory.text(at: Self.virtualURL) == "external edit\n")

        // If the external change reverts back to the baseline, conflict clears while preserving local edits.
        memory.put("original\n", at: Self.virtualURL)
        await persistence.checkTextDisk(fileEvent: true)?.value

        #expect(!persistence.conflict)
        #expect(persistence.dirty)
        #expect(host.buffer as String == "local edit\n")
        #expect(persistence.saveNotice == "待保存")
    }

    @MainActor
    @Test func editsDuringBackgroundSaveRemainDirtyForFollowUpWrite() {
        let memory = MemoryDisk()
        memory.put("first\n", at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        host.set("first\n")
        persistence.resetBaseline("first\n")
        _ = host.replace(in: NSRange(location: 0, length: 5), with: "second", notifying: persistence)

        persistence.startBackgroundSave(userInitiated: false)
        #expect(persistence.hasPendingSave)

        // Continue typing before the in-flight save is joined on the main actor.
        _ = host.replace(in: NSRange(location: 6, length: 0), with: " + third", notifying: persistence)

        let firstOutcome = persistence.finishPendingSave()
        #expect(firstOutcome == .written)
        #expect(memory.text(at: Self.virtualURL) == "second\n")
        #expect(persistence.base == "second\n")
        #expect(persistence.dirty)
        #expect(persistence.saveNotice == "待保存")

        // Flushing the follow-up edit lands the final text and marks the document autosaved.
        persistence.startBackgroundSave(userInitiated: false)
        let secondOutcome = persistence.finishPendingSave()
        #expect(secondOutcome == .written)
        #expect(memory.text(at: Self.virtualURL) == "second + third\n")
        #expect(!persistence.dirty)
        #expect(persistence.saveNotice == "已自动保存")
    }

    @MainActor
    @Test func synchronousWriteProtectsConflictsUntilOverwriteConfirmed() {
        let memory = MemoryDisk()
        memory.put("base\n", at: Self.virtualURL)
        let host = TestPersistenceHost()
        let persistence = DocumentPersistence(url: Self.virtualURL, disk: memory.interface)
        persistence.delegate = host
        defer { persistence.teardown() }

        host.set("base\n")
        persistence.resetBaseline("base\n")
        _ = host.replace(in: NSRange(location: 0, length: 4), with: "mine", notifying: persistence)

        // External modification occurs before writeNow runs.
        memory.put("theirs\n", at: Self.virtualURL)
        let blocked = persistence.writeNow(text: host.buffer as String, automatic: true)
        #expect(blocked == .conflict)
        #expect(persistence.conflict)
        #expect(memory.text(at: Self.virtualURL) == "theirs\n")

        // Write failure preserves dirty state and records warning notice.
        memory.setFailWrites(true)
        let failed = persistence.writeNow(text: host.buffer as String, automatic: false, overwritingConflict: true)
        if case .failed = failed {
            #expect(persistence.hasWarning)
        } else {
            Issue.record("Expected writeNow to fail when writes are rejected")
        }

        // Confirmed overwrite replaces the file and clears both dirty and conflict flags.
        memory.setFailWrites(false)
        let overwritten = persistence.writeNow(text: host.buffer as String, automatic: false, overwritingConflict: true)
        #expect(overwritten == .written)
        #expect(memory.text(at: Self.virtualURL) == "mine\n")
        #expect(!persistence.dirty)
        #expect(!persistence.conflict)
        #expect(persistence.saveNotice.isEmpty)
    }

    @MainActor
    @Test func previewDiskCheckReportsVersionChangesAndRemoval() {
        let memory = MemoryDisk()
        let pdfURL = URL(fileURLWithPath: "/virtual/project/manual.pdf", isDirectory: false)
        memory.put("pdf-v1", at: pdfURL)
        let persistence = DocumentPersistence(url: pdfURL, disk: memory.interface)
        defer { persistence.teardown() }

        persistence.recordFileBaseline()
        #expect(persistence.checkPreviewDisk(fileEvent: false) == nil)
        #expect(persistence.checkPreviewDisk(fileEvent: true) == .init(versionChanged: false, exists: true))

        memory.put("pdf-v2", at: pdfURL)
        #expect(persistence.checkPreviewDisk(fileEvent: false) == .init(versionChanged: true, exists: true))

        memory.remove(pdfURL)
        #expect(persistence.checkPreviewDisk(fileEvent: true) == .init(versionChanged: true, exists: false))
    }
}
