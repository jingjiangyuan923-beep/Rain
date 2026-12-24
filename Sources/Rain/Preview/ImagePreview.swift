import AppCore
import AppKit
import ImageIO

final class ImageScroll: NSScrollView {
    private let canvas = Pane(.bg)
    let picture = NSImageView()
    private var viewport = NSSize.zero
    private(set) var zoom: CGFloat = 1

    // Decode off the main thread and bound memory even for very large photos.
    nonisolated static func decode(_ file: URL) -> (image: CGImage, width: Int, height: Int)? {
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = info[kCGImagePropertyPixelWidth] as? Int,
              let height = info[kCGImagePropertyPixelHeight] as? Int,
              width > 0, height > 0 else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: min(4096, max(width, height)),
            kCGImageSourceShouldCacheImmediately: true
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        let rotated = (info[kCGImagePropertyOrientation] as? Int ?? 1) >= 5
        return (image, rotated ? height : width, rotated ? width : height)
    }

    init(_ image: CGImage) {
        super.init(frame: .zero)
        backgroundColor = .bg
        hasVerticalScroller = true
        hasHorizontalScroller = true
        autohidesScrollers = true
        scrollerStyle = .overlay
        documentView = canvas
        picture.image = NSImage(cgImage: image, size: NSSize(width: image.width, height: image.height))
        picture.imageScaling = .scaleProportionallyUpOrDown
        canvas.add(picture)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        if contentSize != viewport { scale(zoom) }
    }

    func scale(_ value: CGFloat) {
        zoom = min(12, max(0.1, value))
        viewport = contentSize
        guard let size = picture.image?.size, viewport.width > 0, viewport.height > 0 else { return }
        let fit = min(1, max(1, viewport.width - 24) / size.width, max(1, viewport.height - 24) / size.height)
        let w = max(1, (size.width * fit * zoom).rounded())
        let h = max(1, (size.height * fit * zoom).rounded())
        canvas.setFrameSize(NSSize(width: max(viewport.width, w), height: max(viewport.height, h)))
        let center = NSPoint(x: canvas.bounds.midX, y: canvas.bounds.midY)
        picture.place(center.x - w / 2, center.y - h / 2, w, h)
        contentView.scroll(to: NSPoint(x: center.x - viewport.width / 2, y: center.y - viewport.height / 2))
        reflectScrolledClipView(contentView)
    }
}

@MainActor
final class ImagePreview: PreviewRenderer {
    private let url: URL
    private let baseCaption: String
    private weak var host: PreviewHost?
    private var scrollView: ImageScroll?
    private var generation = 0

    var focusView: NSView? { scrollView }

    init(url: URL, baseCaption: String, host: PreviewHost) {
        self.url = url
        self.baseCaption = baseCaption
        self.host = host
    }

    func refresh(source: String?) {
        generation += 1
        let ticket = generation
        let file = url
        host?.rendererDidShowNotice("正在载入图片…")
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = ImageScroll.decode(file)
            DispatchQueue.main.async { [weak self] in
                guard let self, ticket == self.generation else { return }
                guard let result else {
                    self.scrollView = nil
                    self.host?.rendererDidUpdateCaption(self.baseCaption)
                    self.host?.rendererDidShowNotice("无法读取图片，请检查文件格式和读取权限。")
                    return
                }
                let view = ImageScroll(result.image)
                self.scrollView = view
                self.host?.rendererDidUpdateCaption("\(self.baseCaption)   ·   \(result.width) × \(result.height)")
                self.host?.rendererDidDisplay(view)
            }
        }
    }

    func zoom(factor: CGFloat) {
        if let scrollView { scrollView.scale(scrollView.zoom * factor) }
    }

    func resetZoom() {
        scrollView?.scale(1)
    }

    func teardown() {
        generation += 1
        scrollView?.removeFromSuperview()
        scrollView = nil
    }
}
