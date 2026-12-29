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
}
