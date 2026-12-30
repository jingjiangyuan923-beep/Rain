import AppKit
import ImageIO
import os
import UniformTypeIdentifiers

// Quick Look exports a static copy. Keep its local resources while the tab is open.
// `@unchecked Sendable`: `directory` is immutable and all mutable state lives in `state`,
// an unfair lock; conversions run on a background queue and cancellation comes from main.
final class OfficeCopy: @unchecked Sendable {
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

    private struct State {
        weak var runningTask: Process?
        var cancelled = false
    }

    let directory = FileManager.default.temporaryDirectory
        .appendingPathComponent("Rain-Preview-\(UUID().uuidString)", isDirectory: true)
    private let state = OSAllocatedUnfairLock(initialState: State())

    deinit {
        cancel()
        try? FileManager.default.removeItem(at: directory)
    }

    func cancel() {
        let task = state.withLock { current -> Process? in
            current.cancelled = true
            return current.runningTask
        }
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

        if state.withLock({ $0.cancelled }) { throw CocoaError(.userCancelled) }
        try task.run()
        // Closing the tab can race with launching Quick Look.
        let shouldStop = state.withLock { current in
            current.runningTask = task
            return current.cancelled
        }
        if shouldStop && task.isRunning { task.terminate() }

        defer {
            state.withLock { current in
                if current.runningTask === task { current.runningTask = nil }
            }
        }

        task.waitUntilExit()
        let file = directory.appendingPathComponent(url.lastPathComponent + ".qlpreview/Preview.html")
        let page = try String(contentsOf: file, encoding: .utf8)
        guard task.terminationStatus == 0, !page.isEmpty else { throw CocoaError(.fileReadCorruptFile) }
        return (file, page)
    }
}
