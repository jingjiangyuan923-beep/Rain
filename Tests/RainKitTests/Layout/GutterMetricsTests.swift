import Foundation
import RainKit
import Testing

@Suite struct GutterMetricsTests {
    @Test func countsDigits() {
        #expect(GutterMetrics.digitCount(0) == 1)
        #expect(GutterMetrics.digitCount(9) == 1)
        #expect(GutterMetrics.digitCount(10) == 2)
        #expect(GutterMetrics.digitCount(99_999) == 5)
        #expect(GutterMetrics.digitCount(1_000_000) == 7)
    }

    @Test func widthGrowsWithLineCountAndNeverShrinksBelowMinimum() {
        #expect(GutterMetrics.width(lineCount: 1, digitWidth: 8) == GutterMetrics.minimumWidth)
        let five = GutterMetrics.width(lineCount: 10_000, digitWidth: 8)
        let seven = GutterMetrics.width(lineCount: 1_000_000, digitWidth: 8)
        #expect(five == 63)
        #expect(seven > five)
    }

    @Test func labelsAreRightAligned() {
        let x1 = GutterMetrics.labelX(line: 7, gutterWidth: 56, digitWidth: 8)
        let x3 = GutterMetrics.labelX(line: 700, gutterWidth: 56, digitWidth: 8)
        #expect(x1 + 8 == 56 - GutterMetrics.trailingInset)
        #expect(x1 - x3 == 16)
    }
}
