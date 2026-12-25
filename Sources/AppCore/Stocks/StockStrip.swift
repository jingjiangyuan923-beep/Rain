import AppKit
import Combine

// One refresh cycle per application, regardless of the number of windows.
@MainActor
final class StockList: NSObject, NSTextFieldDelegate {
    static let shared = StockList()
    private let key = "stockSymbols"
    private let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        config.urlCache = nil
        config.timeoutIntervalForResource = 15
        config.networkServiceType = .background
        return URLSession(configuration: config)
    }()
    private var timer: Timer?
    private var requests = [Task<Void, Never>]()
    private weak var saveButton: NSButton?

    struct Item {
        let symbol: StockSymbol
        var quote: StockQuote?
    }
    @Published private(set) var items = [Item]()

    private override init() {
        super.init()
        let saved = UserDefaults.standard.string(forKey: key) ?? ""
        configure(StockSymbol.parse(saved) ?? [])
    }

    func edit() {
        let alert = NSAlert()
        alert.messageText = "微指标"
        alert.informativeText = "最多输入 3 个不同的代码，用空格或逗号分隔。清空后隐藏并停止更新。"
        let field = EditingField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
        field.usesSingleLineMode = true
        field.placeholderString = "600519   00700   AAPL"
        field.stringValue = items.map(\.symbol.code).joined(separator: "  ")
        field.delegate = self
        alert.accessoryView = field
        saveButton = alert.addButton(withTitle: "保存")
        alert.addButton(withTitle: "取消")
        alert.window.initialFirstResponder = field
        field.selectText(nil)
        (field.currentEditor() as? NSTextView)?.useEditingMenu()
        guard alert.runModal() == .alertFirstButtonReturn,
              let symbols = StockSymbol.parse(field.stringValue) else { return }
        UserDefaults.standard.set(symbols.map(\.code).joined(separator: " "), forKey: key)
        configure(symbols)
    }

    func controlTextDidChange(_ notification: Notification) {
        guard let field = notification.object as? NSTextField else { return }
        saveButton?.isEnabled = StockSymbol.parse(field.stringValue) != nil
    }

    private func configure(_ symbols: [StockSymbol]) {
        guard symbols != items.map(\.symbol) else { return }
        timer?.invalidate()
        requests.forEach { $0.cancel() }
        items = symbols.map { symbol in items.first { $0.symbol == symbol } ?? Item(symbol: symbol) }
        guard !items.isEmpty else { return }
        refresh()
        timer = Timer.scheduledTimer(timeInterval: 30, target: self, selector: #selector(refresh),
                                     userInfo: nil, repeats: true)
    }

    @objc private func refresh() {
        requests.forEach { $0.cancel() }
        requests = items.enumerated().map { index, item in
            Task(priority: .utility) {
                guard let quote = try? await item.symbol.fetch(using: session),
                      !Task.isCancelled, items[index].quote != quote else { return }
                items[index].quote = quote
            }
        }
    }
}

package final class StockStrip: NSView {
    package var countChanged: (() -> Void)?
    private var subscription: AnyCancellable?
    private var cells = [StockCell]()
    private static let gap: CGFloat = 10

    package init() {
        super.init(frame: .zero)
        subscription = StockList.shared.$items.sink { [weak self] items in
            guard let self else { return }
            let resized = cells.count != items.count
            if resized {
                cells.forEach { $0.removeFromSuperview() }
                cells = items.map { _ in StockCell(frame: .zero) }
                cells.forEach(addSubview)
                needsLayout = true
            }
            for (cell, item) in zip(cells, items) { cell.update(item) }
            if resized { countChanged?() }
        }
    }

    required init?(coder: NSCoder) { fatalError() }

    package func width(available: CGFloat) -> CGFloat {
        guard !cells.isEmpty else { return 0 }
        let count = CGFloat(cells.count)
        let gaps = (count - 1) * Self.gap
        let full = count * 84 + gaps
        return full <= available ? full : count * 50 + gaps
    }

    override package func layout() {
        super.layout()
        guard !cells.isEmpty else { return }
        let stride = (bounds.width + Self.gap) / CGFloat(cells.count)
        for (index, cell) in cells.enumerated() {
            cell.frame = NSRect(x: CGFloat(index) * stride, y: 0,
                                width: max(0, stride - Self.gap), height: bounds.height)
        }
    }
}

private final class StockCell: NSView {
    private static let opacity: CGFloat = 0.15
    private var quote: StockQuote?

    func update(_ item: StockList.Item) {
        quote = item.quote
        if let quote {
            let price = quote.price.formatted(.number.precision(.fractionLength(2...4)))
            toolTip = "\(item.symbol.code)  \(quote.name)  \(price)\n\(quote.time)"
        } else {
            toolTip = nil
        }
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let quote else { return }
        let color = NSColor(0x98A2B1)
        let text = String(format: "%+.2f%%", quote.change) as NSString
        let attributes: [NSAttributedString.Key: Any] = [
            .font: NSFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .regular),
            .foregroundColor: color.withAlphaComponent(Self.opacity)
        ]
        let size = text.size(withAttributes: attributes)
        let x = bounds.width - size.width
        text.draw(at: NSPoint(x: x, y: round(bounds.midY - size.height / 2)), withAttributes: attributes)

        let points = quote.trend
        guard x >= 30, points.count > 1, let low = points.min(), let high = points.max() else { return }
        let path = NSBezierPath()
        let width = min(30, x - 5)
        for (i, value) in points.enumerated() {
            let ratio = high > low ? (value - low) / (high - low) : 0.5
            let point = NSPoint(x: 1 + width * CGFloat(i) / CGFloat(points.count - 1),
                                y: bounds.midY + (ratio - 0.5) * 10)
            if i == 0 { path.move(to: point) } else { path.line(to: point) }
        }
        path.lineJoinStyle = .round
        path.lineWidth = 1
        color.withAlphaComponent(Self.opacity * 0.75).setStroke()
        path.stroke()
    }
}
