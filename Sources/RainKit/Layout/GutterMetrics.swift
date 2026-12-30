import Foundation

/// Line-number gutter geometry. Digits use a monospaced-digit font, so one cached digit width
/// sizes every label and the gutter grows with the line count instead of overflowing.
package enum GutterMetrics {
    package static let trailingInset: CGFloat = 7
    package static let leadingInset: CGFloat = 16
    package static let minimumWidth: CGFloat = 56

    package static func digitCount(_ value: Int) -> Int {
        var n = max(1, value), digits = 1
        while n >= 10 {
            n /= 10
            digits += 1
        }
        return digits
    }

    package static func width(lineCount: Int, digitWidth: CGFloat) -> CGFloat {
        max(minimumWidth, ceil(leadingInset + trailingInset + CGFloat(digitCount(lineCount)) * digitWidth))
    }

    /// Left edge of a right-aligned line number.
    package static func labelX(line: Int, gutterWidth: CGFloat, digitWidth: CGFloat) -> CGFloat {
        gutterWidth - trailingInset - CGFloat(digitCount(line)) * digitWidth
    }
}
