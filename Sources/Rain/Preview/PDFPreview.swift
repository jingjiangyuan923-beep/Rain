import AppCore
import AppKit
import PDFKit

// Only draw visible page rectangles. Core Graphics handles crop boxes and rotation.
private final class SheetCanvas: NSView {
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    let pages: [CGPDFPage]
    let sizes: [CGSize]
    var textDocument: PDFDocument?
    var frames = [CGRect]()
    private var anchor: (PDFPage, CGPoint)?
    private(set) var selection: PDFSelection? { didSet { needsDisplay = true } }

    init(_ pages: [CGPDFPage]) {
        self.pages = pages
        sizes = pages.map { page in
            let size = page.getBoxRect(.cropBox).standardized.size
            guard size.width > 0, size.height > 0 else { return CGSize(width: 612, height: 792) }
            return page.rotationAngle % 180 == 0 ? size : CGSize(width: size.height, height: size.width)
        }
        super.init(frame: .zero)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func resetCursorRects() {
        addCursorRect(visibleRect, cursor: .iBeam)
    }

    private func transform(for index: Int) -> CGAffineTransform {
        let frame = frames[index]
        let size = sizes[index]
        let map = pages[index].getDrawingTransform(
            .cropBox,
            rect: CGRect(origin: .zero, size: size),
            rotate: 0,
            preserveAspectRatio: true
        )
        return map.concatenating(
            CGAffineTransform(
                a: frame.width / size.width, b: 0,
                c: 0, d: -frame.height / size.height,
                tx: frame.minX, ty: frame.maxY
            )
        )
    }

    private func pagePoint(_ point: CGPoint) -> (PDFPage, CGPoint)? {
        guard let index = frames.firstIndex(where: { $0.contains(point) }),
              let page = textDocument?.page(at: index) else { return nil }
        return (page, point.applying(transform(for: index).inverted()))
    }

    func beginSelection(_ point: CGPoint, word: Bool) {
        anchor = pagePoint(point)
        selection = nil
        if word, let (page, pt) = anchor {
            selection = page.selectionForWord(at: pt)
        }
    }

    func extendSelection(_ point: CGPoint) {
        guard let (start, a) = anchor, let (end, b) = pagePoint(point) else { return }
        selection = textDocument?.selection(from: start, at: a, to: end, at: b)
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        beginSelection(convert(event.locationInWindow, from: nil), word: event.clickCount > 1)
    }

    override func mouseDragged(with event: NSEvent) {
        autoscroll(with: event)
        extendSelection(convert(event.locationInWindow, from: nil))
    }

    override func selectAll(_ sender: Any?) {
        selection = textDocument?.selectionForEntireDocument
    }

    @objc func copy(_ sender: Any?) {
        guard let value = selection?.string, !value.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(value, forType: .string)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        let menu = NSMenu.toolContext()
        menu.addItem(withTitle: "复制", action: #selector(copy(_:)), keyEquivalent: "c").target = self
        menu.addItem(withTitle: "全选", action: #selector(selectAll(_:)), keyEquivalent: "a").target = self
        return menu
    }

    func arrange(_ viewport: CGSize, zoom: CGFloat) {
        let width = max(1, viewport.width - 32)
        let pageWidth = min(width, 1000) * zoom
        let contentWidth = max(viewport.width, pageWidth + 32)
        var y: CGFloat = 14
        frames = sizes.map { size in
            let height = max(1, min(50000, pageWidth * size.height / size.width))
            defer { y += height + 14 }
            return CGRect(x: (contentWidth - pageWidth) / 2, y: y, width: pageWidth, height: height)
        }
        setFrameSize(CGSize(width: contentWidth, height: max(y, viewport.height)))
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        NSColor.bg.setFill()
        dirtyRect.fill()
        for (index, frame) in frames.enumerated() {
            if frame.minY > dirtyRect.maxY { break }
            if !dirtyRect.intersects(frame) { continue }
            context.saveGState()
            context.clip(to: frame)
            context.setFillColor(NSColor.white.cgColor)
            context.fill(frame)
            context.concatenate(transform(for: index))
            context.drawPDFPage(pages[index])
            if let selection, let pdfPage = textDocument?.page(at: index), selection.pages.contains(pdfPage) {
                context.setFillColor(NSColor.systemBlue.withAlphaComponent(0.3).cgColor)
                for line in selection.selectionsByLine() where line.pages.contains(pdfPage) {
                    context.fill(line.bounds(for: pdfPage))
                }
            }
            context.restoreGState()
        }
    }
}

final class PageScroll: NSScrollView {
    private let canvas: SheetCanvas
    private var viewport = CGSize.zero
    private(set) var zoom: CGFloat = 1

    var count: Int { canvas.pages.count }
    var selectedText: String? { canvas.selection?.string }
    var selectionView: NSView { canvas }

    init(_ pages: [CGPDFPage], textDocument: PDFDocument? = nil) {
        canvas = SheetCanvas(pages)
        canvas.textDocument = textDocument
        super.init(frame: NSRect(x: 0, y: 0, width: 800, height: 500))
        drawsBackground = true
        backgroundColor = .bg
        hasVerticalScroller = true
        hasHorizontalScroller = true
        autohidesScrollers = true
        scrollerStyle = .overlay
        documentView = canvas
        resizePages()
    }

    required init?(coder: NSCoder) { fatalError() }

    func selectText(from: CGPoint, to: CGPoint) {
        canvas.beginSelection(from, word: false)
        canvas.extendSelection(to)
    }

    override func layout() {
        super.layout()
        if contentSize != viewport { resizePages() }
    }

    func scale(_ value: CGFloat) {
        zoom = min(3, max(0.3, value))
        resizePages()
    }

    private func resizePages() {
        let point = contentView.bounds.origin
        let fraction = point.y / max(1, canvas.bounds.height)
        viewport = contentSize
        canvas.arrange(viewport, zoom: zoom)
        contentView.scroll(to: NSPoint(x: max(0, (canvas.bounds.width - viewport.width) / 2), y: fraction * canvas.bounds.height))
        reflectScrolledClipView(contentView)
    }
}

@MainActor
final class PDFPreview: PreviewRenderer {
    private let url: URL
    private weak var host: PreviewHost?
    private var scrollView: PageScroll?
    private var generation = 0

    var focusView: NSView? { scrollView?.selectionView }

    init(url: URL, host: PreviewHost) {
        self.url = url
        self.host = host
    }

    func refresh(source: String?) {
        generation += 1
        let ticket = generation
        let file = url
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            var pages = [CGPDFPage]()
            if let document = CGPDFDocument(file as CFURL), document.isUnlocked, document.numberOfPages > 0 {
                pages = (1...document.numberOfPages).compactMap { document.page(at: $0) }
            }
            let selectable = PDFDocument(url: file)
            DispatchQueue.main.async { [weak self] in
                guard let self, ticket == self.generation else { return }
                guard !pages.isEmpty else {
                    self.scrollView = nil
                    self.host?.rendererDidShowNotice("PDF 已加密或无法读取，请用右上角的按钮在默认应用中打开。")
                    return
                }
                let view = PageScroll(pages, textDocument: selectable)
                self.scrollView = view
                self.host?.rendererDidUpdateCaption("PDF   ·   \(view.count) 页")
                self.host?.rendererDidDisplay(view)
                self.host?.rendererDidRequestFocus(view.selectionView)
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
