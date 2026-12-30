import AppKit
@testable import Line
import Testing

@Suite struct StockOverlayTests {
    @MainActor
    @Test func stockOverlayPassesClicksThroughItsSubviews() {
        let root = NSView(frame: CGRect(x: 0, y: 0, width: 1009, height: 609))
        let content = NSView(frame: root.bounds)
        let overlay = StockOverlay(frame: NSRect(x: 745, y: 0, width: 252, height: 20))
        overlay.addSubview(NSView(frame: overlay.bounds))
        root.addSubview(content)
        root.addSubview(overlay)
        #expect(root.hitTest(NSPoint(x: 900, y: 14)) === content)
    }
}
