@testable import Line
import Testing

@Suite struct TerminalPreviewLayoutTests {
    @Test func keepsExistingSplitsVisibleWhileResizing() {
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: nil, canvasMinimum: 420) == 420)
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: 100, canvasMinimum: 420) == 320)
        #expect(TerminalPreviewLayout.width(available: 1000, preferred: 600, canvasMinimum: 620) == 380)
        #expect(TerminalPreviewLayout.width(available: 500, preferred: 320, canvasMinimum: 620) == 0)
    }
}
