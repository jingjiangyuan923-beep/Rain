import Foundation
import Testing
@testable import AppCore

@Suite struct StockQuoteTests {
    @Test func stockCodesPreserveOrderAndLimit() {
        #expect(StockSymbol.parse("600519，0700  aapl")?.map(\.code) == ["600519", "00700", "AAPL"])
        #expect(StockSymbol.parse("000001, 920001, brk.b")?.map(\.ticker) == ["sz000001", "bj920001", "BRK-B"])
        #expect(StockSymbol.parse("  ") == [])
        #expect(StockSymbol.parse("00700 0700") == nil)
        #expect(StockSymbol.parse("600519 AAPL aapl") == nil)
        #expect(StockSymbol.parse("600519 00700 AAPL 000001") == nil)
        #expect(StockSymbol.parse("123, AAPL") == nil)
        #expect(StockSymbol.parse("AAPL?") == nil)
    }

    @Test func lastTradingDayUsesItsOwnCloseAndPrice() throws {
        let json = """
        {"data":{"sh600519":{
          "data":[{"date":"20261228","prec":"95","data":[]},
                  {"date":"20261225","prec":"100","data":["0930 98 1","1500 95 2"]},
                  {"date":"20261224","prec":"99","data":["1500 100 1"]}],
          "qt":{"sh600519":["1","示例","600519","110",\(String(repeating: "\"\",", count: 26))"20261228091000"]}
        }}}
        """
        let symbol = try #require(StockSymbol("600519"))
        let quote = try #require(try StockQuote.decode(Data(json.utf8), for: symbol))
        #expect(quote.time == "2026-12-25 15:00")
        #expect(quote.change == -5)
        #expect(quote.trend == [98, 95])
    }

    @Test func snapshotReplacesLunchPlaceholder() throws {
        let json = """
        {"data":{"hk00700":{
          "data":[{"date":"20261224","prec":"100","data":["1200 101 5","1300 101 5"]}],
          "qt":{"hk00700":["100","示例","00700","102",\(String(repeating: "\"\",", count: 26))"2026/12/24 11:59:59"]}
        }}}
        """
        let symbol = try #require(StockSymbol("00700"))
        let quote = try #require(try StockQuote.decode(Data(json.utf8), for: symbol))
        #expect(quote.time == "2026-12-24 11:59")
        #expect(quote.change == 2)
        #expect(quote.trend.last == 102)
    }

    @Test func usQuoteSkipsMissingPrices() throws {
        let json = """
        {"chart":{"result":[{"meta":{"symbol":"AAPL","regularMarketPrice":101,"previousClose":100,
        "regularMarketTime":1798059601},"indicators":{"quote":[{"close":[100,null,0,99]}]}}]}}
        """
        let symbol = try #require(StockSymbol("AAPL"))
        let quote = try #require(try StockQuote.decode(Data(json.utf8), for: symbol))
        #expect(quote.time == "2026-12-23 16:00 ET")
        #expect(quote.change == 1)
        #expect(quote.trend == [100, 99, 101])
        #expect(try StockQuote.decode(Data("{}".utf8), for: symbol) == nil)
    }
}
