import AppCore
@testable import Line
import Testing

@Suite struct TextStyleTests {
    @Test func clampsFontSizeAndRoundTripsColor() {
        var style = TextStyle()
        style.size = -1
        #expect(style.size == TextStyle.sizes.lowerBound)
        style.size = 500
        #expect(style.size == TextStyle.sizes.upperBound)
        style.size = 22
        style.rgb = 0xAFD9CC
        #expect(style.color.rgb == style.rgb)
    }

    @Test func fixedStyleUsesTheRequestedSizeAndDefaultColor() {
        let style = TextStyle(size: 15)
        #expect(style.size == 15)
        #expect(style.rgb == TextStyle.defaultRGB)
        #expect(TextStyle().size == 17)
        #expect(TextStyle(size: 100).size == 17)
        #expect(TextStyle(size: 22, rgb: 0xAFD9CC).rgb == 0xAFD9CC)
    }
}
