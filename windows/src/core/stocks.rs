//! Micro-indicator stock quote parsing and fetching (A-share/HK via Tencent, US via Yahoo Finance).
//! Mirrors `Sources/AppCore/Stocks/StockQuote.swift`.
//!
//! Uses Windows 11 native `WinHTTP` (OS TLS 1.3 + system proxy, zero embedded crypto crates) on
//! Windows and system `curl` on non-Windows, plus zero-dependency US Eastern DST conversion.

use serde_json::Value;
use std::collections::HashSet;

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
                        b'0'..=b'3' => "sz",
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

    pub fn endpoint_host_and_path(&self) -> (&'static str, String) {
        if self.is_us {
            (
                "query1.finance.yahoo.com",
                format!("/v8/finance/chart/{}?interval=5m&range=1d", self.ticker),
            )
        } else {
            (
                "web.ifzq.gtimg.cn",
                format!("/appstock/app/day/query?code={}", self.ticker),
            )
        }
    }

    pub fn endpoint_url(&self) -> String {
        let (host, path) = self.endpoint_host_and_path();
        format!("https://{host}{path}")
    }

    pub fn fetch_blocking(&self) -> Option<StockQuote> {
        let (host, path) = self.endpoint_host_and_path();
        let bytes = https_get_bytes(host, &path)?;
        StockQuote::decode(&bytes, self)
    }
}

#[cfg(windows)]
fn https_get_bytes(host: &str, path: &str) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryDataAvailable, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
        WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    };

    struct WinHttpHandle(*mut c_void);
    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
    let ua = HSTRING::from("Mozilla/5.0 RainIDE");
    let host_w = HSTRING::from(host);
    let verb_w = HSTRING::from("GET");
    let path_w = HSTRING::from(path);

    unsafe {
        let mut h_session = WinHttpOpen(
            &ua,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            h_session = WinHttpOpen(
                &ua,
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if h_session.is_null() {
            return None;
        }
        let session = WinHttpHandle(h_session);
        let _ = WinHttpSetTimeouts(session.0, 8_000, 8_000, 8_000, 8_000);

        let h_connect = WinHttpConnect(session.0, &host_w, INTERNET_DEFAULT_HTTPS_PORT, 0);
        if h_connect.is_null() {
            return None;
        }
        let connect = WinHttpHandle(h_connect);

        let h_request = WinHttpOpenRequest(
            connect.0,
            &verb_w,
            &path_w,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_request.is_null() {
            return None;
        }
        let request = WinHttpHandle(h_request);

        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;

        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut avail).ok()?;
            if avail == 0 {
                break;
            }
            let chunk_len = (avail as usize).min(64 * 1024);
            if body.len().saturating_add(chunk_len) > MAX_RESPONSE_BYTES {
                return None;
            }
            let start = body.len();
            body.resize(start + chunk_len, 0);
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr() as *mut c_void,
                chunk_len as u32,
                &mut read,
            )
            .ok()?;
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Some(body)
    }
}

#[cfg(not(windows))]
fn https_get_bytes(host: &str, path: &str) -> Option<Vec<u8>> {
    let url = format!("https://{host}{path}");
    let out = std::process::Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "8",
            "-A",
            "Mozilla/5.0 RainIDE",
            &url,
        ])
        .output()
        .ok()?;
    if out.status.success() {
        Some(out.stdout)
    } else {
        None
    }
}

/// Convert Unix epoch days to proleptic Gregorian `(year, month, day)` (Howard Hinnant algorithm).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m as u32, d as u32)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Day of week where 0 = Sunday, ..., 6 = Saturday (1970-01-01 was Thursday = 4).
fn weekday_sun0(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

fn nth_sunday_of_month(year: i32, month: u32, nth: u32) -> u32 {
    let first_dow = weekday_sun0(days_from_civil(year, month, 1));
    let offset_to_sun = (7 - first_dow) % 7;
    1 + offset_to_sun + (nth - 1) * 7
}

/// US Eastern Daylight Time (post-2007 rule): 2nd Sunday of March 02:00 EST (07:00 UTC)
/// through 1st Sunday of November 02:00 EDT (06:00 UTC).
fn format_us_eastern_et(utc_timestamp: i64) -> String {
    let (year, _, _) = civil_from_days(utc_timestamp.div_euclid(86_400));
    let start_day = nth_sunday_of_month(year, 3, 2);
    let end_day = nth_sunday_of_month(year, 11, 1);
    let dst_start_utc = days_from_civil(year, 3, start_day) * 86_400 + 7 * 3600;
    let dst_end_utc = days_from_civil(year, 11, end_day) * 86_400 + 6 * 3600;
    let offset_secs = if utc_timestamp >= dst_start_utc && utc_timestamp < dst_end_utc {
        -4 * 3600
    } else {
        -5 * 3600
    };
    let local = utc_timestamp + offset_secs;
    let days = local.div_euclid(86_400);
    let secs_of_day = local.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02} ET")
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
    fn build(
        name: String,
        time: String,
        price: f64,
        previous: f64,
        trend: Vec<f64>,
    ) -> Option<Self> {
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
        let fields = item
            .get("qt")
            .and_then(|q| q.get(&symbol.ticker))
            .and_then(|v| v.as_array());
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
            if !baseline.is_finite() || baseline <= 0.0 {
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

        let time = format_us_eastern_et(timestamp);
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
    fn decodes_us_quote_skipping_nulls_and_handles_dst() {
        // Winter (EST, UTC-5): 2026-12-23 21:00:01 UTC -> 2026-12-23 16:00 ET
        let json = r#"{"chart":{"result":[{"meta":{"symbol":"AAPL","regularMarketPrice":101,"previousClose":100,"regularMarketTime":1798059601},"indicators":{"quote":[{"close":[100,null,0,99]}]}}]}}"#;
        let sym = StockSymbol::parse_one("AAPL").unwrap();
        let q = StockQuote::decode(json.as_bytes(), &sym).unwrap();
        assert_eq!(q.time, "2026-12-23 16:00 ET");
        assert!((q.change - 1.0).abs() < 1e-9);
        assert_eq!(q.trend, vec![100.0, 99.0, 101.0]);
        assert!(StockQuote::decode(b"{}", &sym).is_none());

        // Summer (EDT, UTC-4): 2026-07-15 20:00:00 UTC -> 2026-07-15 16:00 ET
        let summer_utc = days_from_civil(2026, 7, 15) * 86_400 + 20 * 3600;
        assert_eq!(format_us_eastern_et(summer_utc), "2026-07-15 16:00 ET");
    }
}
