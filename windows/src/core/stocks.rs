//! Micro-indicator stock quote parsing and fetching (A-share/HK via Tencent, US via Yahoo Finance).
//! Mirrors `Sources/AppCore/Stocks/StockQuote.swift`.

use chrono::{DateTime, Utc};
use chrono_tz::America::New_York;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

fn stock_http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .build();
        ureq::Agent::new_with_config(config)
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StockSymbol {
    pub code: String,
    pub ticker: String,
    pub is_us: bool,
}

impl StockSymbol {
    pub fn parse_one(input: &str) -> Option<Self> {
        if input.is_empty() || !input.is_ascii() {
            return None;
        }
        let value = input.to_ascii_uppercase();
        if value.bytes().all(|b| b.is_ascii_digit()) {
            match value.len() {
                4 | 5 => {
                    let code = if value.len() == 4 {
                        format!("0{value}")
                    } else {
                        value
                    };
                    let ticker = format!("hk{code}");
                    Some(Self {
                        code,
                        ticker,
                        is_us: false,
                    })
                }
                6 => {
                    let prefix = match value.as_bytes()[0] {
                        b'0' | b'1' | b'2' | b'3' => "sz",
                        b'5' | b'6' => "sh",
                        b'4' | b'8' | b'9' => "bj",
                        _ => return None,
                    };
                    let ticker = format!("{prefix}{value}");
                    Some(Self {
                        code: value,
                        ticker,
                        is_us: false,
                    })
                }
                _ => None,
            }
        } else {
            let parts: Vec<&str> = value.split('.').collect();
            if parts.len() > 2
                || !(1..=5).contains(&parts[0].len())
                || (parts.len() == 2 && parts[1].len() != 1)
                || !parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphabetic()))
            {
                return None;
            }
            let ticker = parts.join("-");
            Some(Self {
                code: value,
                ticker,
                is_us: true,
            })
        }
    }

    pub fn parse_list(input: &str) -> Option<Vec<Self>> {
        let tokens: Vec<&str> = input
            .split(|c: char| c.is_whitespace() || c == ',' || c == '，')
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.len() > 3 {
            return None;
        }
        let mut out = Vec::with_capacity(tokens.len());
        let mut seen = HashSet::new();
        for tok in tokens {
            let sym = Self::parse_one(tok)?;
            if !seen.insert(sym.clone()) {
                return None;
            }
            out.push(sym);
        }
        Some(out)
    }

    pub fn endpoint_url(&self) -> String {
        if self.is_us {
            format!(
                "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval=5m&range=1d",
                self.ticker
            )
        } else {
            format!(
                "https://web.ifzq.gtimg.cn/appstock/app/day/query?code={}",
                self.ticker
            )
        }
    }

    pub fn fetch_blocking(&self) -> Option<StockQuote> {
        let mut resp = stock_http_agent()
            .get(&self.endpoint_url())
            .header("User-Agent", "Mozilla/5.0 RainIDE")
            .call()
            .ok()?;
        let bytes = resp.body_mut().read_to_vec().ok()?;
        StockQuote::decode(&bytes, self)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockQuote {
    pub name: String,
    pub time: String,
    pub price: f64,
    pub change: f64,
    pub trend: Vec<f64>,
}

impl StockQuote {
    fn build(name: String, time: String, price: f64, previous: f64, trend: Vec<f64>) -> Option<Self> {
        if !(price > 0.0 && previous > 0.0 && price.is_finite() && previous.is_finite()) {
            return None;
        }
        let change = (price - previous) / previous * 100.0;
        if !change.is_finite() {
            return None;
        }
        let steps = 30.min(trend.len());
        let sampled = if steps == trend.len() {
            trend
        } else {
            (0..steps)
                .map(|i| {
                    if i == 0 {
                        trend[0]
                    } else if i == steps - 1 {
                        price
                    } else {
                        let start = i * trend.len() / steps;
                        let end = (i + 1) * trend.len() / steps;
                        let sum: f64 = trend[start..end].iter().sum();
                        sum / (end - start) as f64
                    }
                })
                .collect()
        };
        Some(Self {
            name,
            time,
            price,
            change,
            trend: sampled,
        })
    }

    pub fn decode(data: &[u8], symbol: &StockSymbol) -> Option<Self> {
        let root: Value = serde_json::from_slice(data).ok()?;
        if symbol.is_us {
            return Self::decode_us(&root, &symbol.ticker);
        }
        let item = root.get("data")?.get(&symbol.ticker)?;
        let days = item.get("data")?.as_array()?;
        let fields = item.get("qt").and_then(|q| q.get(&symbol.ticker)).and_then(|v| v.as_array());
        let name = fields
            .and_then(|f| f.get(1))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        for day in days {
            let date = day.get("date").and_then(|v| v.as_str())?;
            if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let baseline = day
                .get("prec")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok())?;
            if !(baseline > 0.0) {
                continue;
            }
            let rows = match day.get("data").and_then(|v| v.as_array()) {
                Some(r) => r,
                None => continue,
            };
            let mut trend = Vec::new();
            let mut minute = String::new();
            for row in rows {
                let Some(s) = row.as_str() else { continue };
                let mut parts = s.splitn(3, ' ');
                let Some(hm) = parts.next() else { continue };
                let Some(p_str) = parts.next() else { continue };
                if hm.len() != 4 || !hm.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let Ok(price) = p_str.parse::<f64>() else {
                    continue;
                };
                if price.is_finite() && price > 0.0 {
                    minute = hm.to_string();
                    trend.push(price);
                }
            }
            let Some(mut price) = trend.last().copied() else {
                continue;
            };
            if let Some(fields) = fields {
                if let (Some(raw_stamp), Some(val_str)) = (
                    fields.get(30).and_then(|v| v.as_str()),
                    fields.get(3).and_then(|v| v.as_str()),
                ) {
                    if let Ok(latest) = val_str.parse::<f64>() {
                        if latest > 0.0 && latest.is_finite() {
                            let stamp: String =
                                raw_stamp.chars().filter(|c| c.is_ascii_digit()).collect();
                            if stamp.starts_with(date) && stamp.len() >= 12 {
                                minute = stamp[8..12].to_string();
                                price = latest;
                                if let Some(last) = trend.last_mut() {
                                    *last = price;
                                }
                            }
                        }
                    }
                }
            }
            let day_label = format!("{}-{}-{}", &date[0..4], &date[4..6], &date[6..8]);
            let time = format!("{day_label} {}:{}", &minute[0..2], &minute[2..4]);
            return Self::build(name, time, price, baseline, trend);
        }
        None
    }

    fn decode_us(root: &Value, ticker: &str) -> Option<Self> {
        let result = root.get("chart")?.get("result")?.as_array()?.first()?;
        let meta = result.get("meta")?;
        if meta.get("symbol")?.as_str()? != ticker {
            return None;
        }
        let price = meta.get("regularMarketPrice")?.as_f64()?;
        let previous = meta
            .get("previousClose")
            .or_else(|| meta.get("chartPreviousClose"))?
            .as_f64()?;
        let timestamp = meta.get("regularMarketTime")?.as_i64()?;
        let closes = result
            .get("indicators")?
            .get("quote")?
            .as_array()?
            .first()?
            .get("close")?
            .as_array()?;

        let dt = DateTime::<Utc>::from_timestamp(timestamp, 0)?.with_timezone(&New_York);
        let time = format!("{} ET", dt.format("%Y-%m-%d %H:%M"));
        let mut trend: Vec<f64> = closes
            .iter()
            .filter_map(|v| v.as_f64())
            .filter(|&p| p > 0.0 && p.is_finite())
            .collect();
        trend.push(price);
        let name = meta
            .get("shortName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        Self::build(name, time, price, previous, trend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_codes_preserve_order_and_limit() {
        let parsed = StockSymbol::parse_list("600519，0700  aapl").unwrap();
        let codes: Vec<_> = parsed.iter().map(|s| s.code.as_str()).collect();
        assert_eq!(codes, vec!["600519", "00700", "AAPL"]);

        let parsed2 = StockSymbol::parse_list("000001, 920001, brk.b").unwrap();
        let tickers: Vec<_> = parsed2.iter().map(|s| s.ticker.as_str()).collect();
        assert_eq!(tickers, vec!["sz000001", "bj920001", "BRK-B"]);

        assert_eq!(StockSymbol::parse_list("  "), Some(vec![]));
        assert_eq!(StockSymbol::parse_list("00700 0700"), None);
        assert_eq!(StockSymbol::parse_list("600519 AAPL aapl"), None);
        assert_eq!(StockSymbol::parse_list("600519 00700 AAPL 000001"), None);
        assert_eq!(StockSymbol::parse_list("123, AAPL"), None);
        assert_eq!(StockSymbol::parse_list("AAPL?"), None);
    }

    #[test]
    fn decodes_tencent_last_trading_day_and_lunch_snapshot() {
        let pad = "\"\",".repeat(26);
        let json = format!(
            r#"{{"data":{{"sh600519":{{
              "data":[{{"date":"20261228","prec":"95","data":[]}},
                      {{"date":"20261225","prec":"100","data":["0930 98 1","1500 95 2"]}},
                      {{"date":"20261224","prec":"99","data":["1500 100 1"]}}],
              "qt":{{"sh600519":["1","示例","600519","110",{pad}"20261228091000"]}}
            }}}}}}"#
        );
        let sym = StockSymbol::parse_one("600519").unwrap();
        let q = StockQuote::decode(json.as_bytes(), &sym).unwrap();
        assert_eq!(q.time, "2026-12-25 15:00");
        assert!((q.change - (-5.0)).abs() < 1e-9);
        assert_eq!(q.trend, vec![98.0, 95.0]);

        let lunch_json = format!(
            r#"{{"data":{{"hk00700":{{
              "data":[{{"date":"20261224","prec":"100","data":["1200 101 5","1300 101 5"]}}],
              "qt":{{"hk00700":["100","示例","00700","102",{pad}"2026/12/24 11:59:59"]}}
            }}}}}}"#
        );
        let hk = StockSymbol::parse_one("00700").unwrap();
        let q2 = StockQuote::decode(lunch_json.as_bytes(), &hk).unwrap();
        assert_eq!(q2.time, "2026-12-24 11:59");
        assert!((q2.change - 2.0).abs() < 1e-9);
        assert_eq!(q2.trend.last().copied(), Some(102.0));
    }

    #[test]
    fn decodes_us_quote_skipping_nulls() {
        let json = r#"{"chart":{"result":[{"meta":{"symbol":"AAPL","regularMarketPrice":101,"previousClose":100,"regularMarketTime":1798059601},"indicators":{"quote":[{"close":[100,null,0,99]}]}}]}}"#;
        let sym = StockSymbol::parse_one("AAPL").unwrap();
        let q = StockQuote::decode(json.as_bytes(), &sym).unwrap();
        assert_eq!(q.time, "2026-12-23 16:00 ET");
        assert!((q.change - 1.0).abs() < 1e-9);
        assert_eq!(q.trend, vec![100.0, 99.0, 101.0]);
        assert!(StockQuote::decode(b"{}", &sym).is_none());
    }
}
