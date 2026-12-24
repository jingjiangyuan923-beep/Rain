import Foundation

struct StockSymbol: Hashable {
    let code: String
    let ticker: String
    let isUS: Bool

    init?(_ input: String) {
        let value = input.uppercased()
        guard input.utf8.allSatisfy({ $0 < 128 }), !input.isEmpty else { return nil }
        if value.allSatisfy(\.isNumber) {
            switch value.count {
            case 4, 5:
                code = value.count == 4 ? "0" + value : value
                ticker = "hk" + code
            case 6:
                code = value
                switch value.first {
                case "0", "1", "2", "3": ticker = "sz" + value
                case "5", "6": ticker = "sh" + value
                case "4", "8", "9": ticker = "bj" + value
                default: return nil
                }
            default: return nil
            }
            isUS = false
        } else {
            let parts = value.split(separator: ".", omittingEmptySubsequences: false)
            guard parts.count <= 2, (1...5).contains(parts[0].count),
                  parts.count == 1 || parts[1].count == 1,
                  parts.allSatisfy({ $0.allSatisfy(\.isLetter) }) else { return nil }
            code = value
            ticker = parts.joined(separator: "-")
            isUS = true
        }
    }

    static func parse(_ input: String) -> [Self]? {
        let tokens = input.split { $0.isWhitespace || $0 == "," || $0 == "，" }
        guard tokens.count <= 3 else { return nil }
        let symbols = tokens.compactMap { Self(String($0)) }
        guard symbols.count == tokens.count, Set(symbols).count == symbols.count else { return nil }
        return symbols
    }

    func fetch(using session: URLSession) async throws -> StockQuote? {
        let address = isUS
            ? "https://query1.finance.yahoo.com/v8/finance/chart/\(ticker)?interval=5m&range=1d"
            : "https://web.ifzq.gtimg.cn/appstock/app/day/query?code=\(ticker)"
        guard let url = URL(string: address) else { return nil }
        let (data, response) = try await session.data(from: url)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        return try StockQuote.decode(data, for: self)
    }
}

struct StockQuote: Equatable {
    let name: String
    let time: String
    let price: Double
    let change: Double
    let trend: [Double]

    private init?(name: String, time: String, price: Double, previous: Double, trend: [Double]) {
        guard price > 0, previous > 0, price.isFinite, previous.isFinite else { return nil }
        self.name = name
        self.time = time
        self.price = price
        change = (price - previous) / previous * 100
        guard change.isFinite else { return nil }
        // Average each small interval so the 30-point line stays legible.
        let steps = min(30, trend.count)
        if steps == trend.count {
            self.trend = trend
        } else {
            self.trend = (0..<steps).map { index in
                if index == 0 { return trend[0] }
                if index == steps - 1 { return price }
                let start = index * trend.count / steps
                let end = (index + 1) * trend.count / steps
                return trend[start..<end].reduce(0, +) / Double(end - start)
            }
        }
    }

    private typealias Object = [String: Any]

    static func decode(_ data: Data, for symbol: StockSymbol) throws -> Self? {
        guard let root = try JSONSerialization.jsonObject(with: data) as? Object else { return nil }
        if symbol.isUS { return usQuote(root, ticker: symbol.ticker) }
        guard let quotes = root["data"] as? Object, let item = quotes[symbol.ticker] as? Object,
              let days = item["data"] as? [Object] else { return nil }
        let fields = (item["qt"] as? Object)?[symbol.ticker] as? [Any]
        let name = fields?.dropFirst().first as? String ?? ""
        // Tencent returns the most recent sessions first. An empty pre-open entry
        // must not replace the last session or change its previous-close baseline.
        for day in days {
            guard let date = day["date"] as? String, date.count == 8, date.allSatisfy(\.isNumber),
                  let baseline = day["prec"] as? String, let previous = Double(baseline), previous > 0,
                  let rows = day["data"] as? [String] else { continue }
            var trend = [Double]()
            var minute = ""
            for row in rows {
                let parts = row.split(separator: " ", maxSplits: 2)
                guard parts.count >= 2, parts[0].count == 4, parts[0].allSatisfy(\.isNumber),
                      let price = Double(parts[1]), price.isFinite, price > 0 else { continue }
                minute = String(parts[0])
                trend.append(price)
            }
            guard var price = trend.last else { continue }
            // The snapshot is more recent between minute ticks. During lunch
            // the chart can also contain a placeholder for the afternoon open.
            if let fields, fields.count > 30, let raw = fields[30] as? String,
               let value = fields[3] as? String, let latest = Double(value), latest > 0, latest.isFinite {
                let stamp = raw.filter(\.isNumber)
                if stamp.hasPrefix(date), stamp.count >= 12 {
                    minute = String(stamp.dropFirst(8).prefix(4))
                    price = latest
                    trend[trend.count - 1] = price
                }
            }
            let dayLabel = "\(date.prefix(4))-\(date.dropFirst(4).prefix(2))-\(date.suffix(2))"
            let time = "\(dayLabel) \(minute.prefix(2)):\(minute.suffix(2))"
            return Self(name: name, time: time, price: price, previous: previous, trend: trend)
        }
        return nil
    }

    private static func usQuote(_ root: Object, ticker: String) -> Self? {
        guard let chart = root["chart"] as? Object, let result = (chart["result"] as? [Object])?.first,
              let meta = result["meta"] as? Object, meta["symbol"] as? String == ticker,
              let price = meta["regularMarketPrice"] as? Double,
              let previous = (meta["previousClose"] ?? meta["chartPreviousClose"]) as? Double,
              let timestamp = meta["regularMarketTime"] as? Double,
              let indicators = result["indicators"] as? Object,
              let quote = (indicators["quote"] as? [Object])?.first,
              let closes = quote["close"] as? [Any] else { return nil }
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_US_POSIX")
        format.timeZone = TimeZone(identifier: "America/New_York")
        format.dateFormat = "yyyy-MM-dd HH:mm"
        let time = format.string(from: Date(timeIntervalSince1970: timestamp))
        var trend = closes.compactMap { $0 as? Double }.filter { $0 > 0 && $0.isFinite }
        trend.append(price)
        return Self(name: meta["shortName"] as? String ?? "", time: time + " ET",
                    price: price, previous: previous, trend: trend)
    }
}
