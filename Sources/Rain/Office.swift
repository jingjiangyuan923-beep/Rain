import AppKit
import ImageIO
import UniformTypeIdentifiers
import WebKit

// Quick Look exports a static copy. Keep its local resources while the tab is open.
final class OfficeCopy {
    // Quick Look encodes charts as single-page PDFs referenced by <img> tags.
    static func chartImage(_ file: URL) -> Data? {
        guard let pdf = CGPDFDocument(file as CFURL), pdf.isUnlocked,
              let page = pdf.page(at: 1) else { return nil }
        let crop = page.getBoxRect(.cropBox).standardized.size
        let size = page.rotationAngle % 180 == 0 ? crop : CGSize(width: crop.height, height: crop.width)
        guard size.width > 0, size.height > 0, size.width.isFinite, size.height.isFinite else { return nil }
        let scale = min(2.5, 2560 / max(size.width, size.height))
        let width = Int(ceil(size.width * scale))
        let height = Int(ceil(size.height * scale))
        guard let context = CGContext(
            data: nil, width: width, height: height,
            bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }
        context.scaleBy(x: scale, y: scale)
        context.concatenate(
            page.getDrawingTransform(.cropBox, rect: CGRect(origin: .zero, size: size), rotate: 0, preserveAspectRatio: true)
        )
        context.drawPDFPage(page)
        let buffer = NSMutableData()
        guard let image = context.makeImage(),
              let out = CGImageDestinationCreateWithData(buffer, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(out, image, nil)
        return CGImageDestinationFinalize(out) ? buffer as Data : nil
    }

    let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("Rain-Preview-\(UUID().uuidString)", isDirectory: true)
    private let lock = NSLock()
    private weak var runningTask: Process?
    private var cancelled = false

    deinit {
        cancel()
        try? FileManager.default.removeItem(at: directory)
    }

    func cancel() {
        lock.lock()
        cancelled = true
        let task = runningTask
        lock.unlock()
        if let task, task.isRunning { task.terminate() }
    }

    func convert(_ url: URL) throws -> (URL, String) {
        try FileManager.default.createDirectory(
            at: directory,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/bin/qlmanage")
        task.arguments = ["-p", "-o", directory.path, url.path]
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice

        lock.lock()
        if cancelled {
            lock.unlock()
            throw CocoaError(.userCancelled)
        }
        runningTask = task
        lock.unlock()

        defer {
            lock.lock()
            if runningTask === task { runningTask = nil }
            lock.unlock()
        }

        try task.run()
        DispatchQueue.global().asyncAfter(deadline: .now() + 30) { [weak task] in
            if let task, task.isRunning { task.terminate() }
        }
        task.waitUntilExit()
        let file = directory.appendingPathComponent(url.lastPathComponent + ".qlpreview/Preview.html")
        let page = try String(contentsOf: file, encoding: .utf8)
        guard task.terminationStatus == 0, !page.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
        return (file, page)
    }
}

// A private file editing session per open DOCX/PPTX tab. No external application is opened on edit.
final class OfficeSession: NSObject, WKScriptMessageHandler {
    private static let maxFileBytes = 80 * 1024 * 1024
    private static let zipSignature: [UInt8] = [80, 75, 3, 4]

    let url: URL
    private let queue = DispatchQueue(label: "rain.office.autosave", qos: .userInitiated)
    weak var editor: WKWebView?

    // Keep original bytes only until the first session backup is written; afterwards verify via SHA-256.
    private var initialBackupSource: Data?
    private var baseFingerprint: FileFingerprint?
    private var savedVersion = 0
    private var latestVersion = 0
    private var revision = 0
    private var writing = 0
    private var queued: (Int, String)?
    private var closing = false
    private var invalidated = false

    private(set) var backup: URL?
    private(set) var message = ""
    private(set) var failed = false
    private(set) var conflict = false

    var dirty: Bool { latestVersion > savedVersion }
    var changed: () -> Void = {}
    var didWrite: () -> Void = {}
    var format: String { url.pathExtension.lowercased().hasPrefix("ppt") ? "pptx" : "docx" }

    init(_ url: URL) { self.url = url }

    private func status(_ value: String, failure: Bool = false) {
        message = value
        failed = failure
        changed()
    }

    func invalidate() {
        invalidated = true
        editor?.stopLoading()
        editor?.configuration.userContentController.removeScriptMessageHandler(forName: "rainOffice", contentWorld: .defaultClient)
        editor = nil
        initialBackupSource = nil
    }

    func command(_ name: String) {
        guard !invalidated, let editor else { return }
        editor.window?.makeFirstResponder(editor)
        editor.callAsyncJavaScript("window.rainCommand?.(name)", arguments: ["name": name], in: nil, in: .defaultClient, completionHandler: nil)
    }

    func externalChange(exists: Bool = true) {
        guard !invalidated, let expectedHash = baseFingerprint, writing == 0 else { return }
        if !exists {
            conflict = true
            status("磁盘文件已移除或变更，已暂停自动保存", failure: true)
            return
        }
        let file = url
        let expectedRevision = revision
        queue.async { [weak self] in
            let same = FileFingerprint.of(url: file) == expectedHash
            DispatchQueue.main.async { [weak self] in
                guard let self, !invalidated, !same, revision == expectedRevision, writing == 0 else { return }
                conflict = true
                status("磁盘文件已变更，已暂停自动保存", failure: true)
            }
        }
    }

    func begin(_ view: WKWebView) {
        editor = view
        status("正在载入可编辑文本…")
        let file = url
        let target = format
        queue.async { [weak self] in
            do {
                let info = try file.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
                guard info.isRegularFile == true, let size = info.fileSize, size <= Self.maxFileBytes else {
                    throw CocoaError(.fileReadTooLarge)
                }
                let original = try Data(contentsOf: file)
                guard original.starts(with: Self.zipSignature), original.count <= Self.maxFileBytes else {
                    throw CocoaError(.fileReadCorruptFile)
                }
                let fingerprint = FileFingerprint.of(original)
                let encoded = original.base64EncodedString()
                DispatchQueue.main.async { [weak self] in
                    guard let self, !invalidated, let editor else { return }
                    initialBackupSource = original
                    baseFingerprint = fingerprint
                    let html = """
                    <!doctype html><html><head><meta charset="utf-8">
                    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'">
                    </head><body><div hidden id="data" data-format="\(target)">\(encoded)</div></body></html>
                    """
                    editor.loadHTMLString(html, baseURL: nil)
                }
            } catch {
                DispatchQueue.main.async { [weak self] in
                    self?.status("无法编辑，文件加密、无效或超过 80 MB", failure: true)
                }
            }
        }
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard !invalidated, message.frameInfo.isMainFrame, message.webView === editor,
              let event = message.body as? [String: Any] else { return }
        if let error = event["error"] as? String {
            status(error, failure: true)
            return
        }
        if event["ready"] != nil {
            status("自动保存已开启")
            return
        }
        if let synced = event["synced"] as? Int, synced >= latestVersion, queued == nil, writing == 0 {
            savedVersion = max(savedVersion, synced)
            status(dirty ? "待保存" : "已自动保存")
            return
        }
        guard let number = event["version"] as? Int, number > savedVersion else { return }
        latestVersion = max(latestVersion, number)
        guard !conflict else { return }
        guard let encoded = event["data"] as? String else {
            if self.message != "待保存" { status("待保存") }
            return
        }
        queued = (number, encoded)
        writeQueued()
    }

    private func writeQueued() {
        guard !invalidated, writing == 0, !conflict,
              let (number, encoded) = queued,
              let expectedHash = baseFingerprint else { return }
        writing = number
        status("正在保存…")
        let file = url
        let priorBackup = backup
        let backupPayload = initialBackupSource
        queue.async { [weak self] in
            do {
                guard let bytes = Data(base64Encoded: encoded),
                      bytes.count <= Self.maxFileBytes,
                      bytes.starts(with: Self.zipSignature) else {
                    throw CocoaError(.fileWriteUnknown)
                }
                guard FileFingerprint.of(url: file) == expectedHash else {
                    DispatchQueue.main.async { [weak self] in
                        guard let self, !invalidated else { return }
                        writing = 0
                        conflict = true
                        status("磁盘文件已更改，自动保存暂停", failure: true)
                    }
                    return
                }
                let backupURL: URL
                if let priorBackup {
                    backupURL = priorBackup
                } else {
                    let fm = FileManager.default
                    let folder = try AppResources.backupRoot(for: file).appendingPathComponent(UUID().uuidString, isDirectory: true)
                    try fm.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
                    backupURL = folder.appendingPathComponent(file.lastPathComponent)
                    let originalBytes = try backupPayload ?? Data(contentsOf: file)
                    try originalBytes.write(to: backupURL, options: .withoutOverwriting)
                }
                try bytes.write(to: file, options: .atomic)
                let nextHash = FileFingerprint.of(bytes)
                DispatchQueue.main.async { [weak self] in
                    guard let self, !invalidated else { return }
                    initialBackupSource = nil
                    baseFingerprint = nextHash
                    backup = backupURL
                    savedVersion = number
                    if queued?.0 == number { queued = nil }
                    revision += 1
                    writing = 0
                    status(dirty ? "待保存" : "已自动保存")
                    didWrite()
                    if dirty { flush() }
                }
            } catch {
                DispatchQueue.main.async { [weak self] in
                    guard let self, !invalidated else { return }
                    writing = 0
                    status("保存失败，按 ⌘S 重试", failure: true)
                }
            }
        }
    }

    func flush(force: Bool = false) {
        guard !invalidated, dirty, !conflict, writing == 0 else { return }
        if queued != nil {
            writeQueued()
            return
        }
        let call = force ? "window.flushRain?.(true)" : "window.flushRain?.(false)"
        editor?.evaluateJavaScript(call, in: nil, in: .defaultClient, completionHandler: nil)
    }

    func mayClose() -> Bool {
        guard !closing else { return false }
        guard dirty else { return true }
        closing = true
        defer { closing = false }

        flush(force: true)
        let deadline = Date().addingTimeInterval(8)
        while dirty && !failed && Date() < deadline {
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.03))
        }
        if !dirty { return true }
        let detail = writing != 0 ? "文档仍在写入磁盘，建议稍候再关闭。" : message
        return prompt("修改尚未写入原文档", detail, ["继续编辑", "放弃本次修改"]) == 1
    }
}
