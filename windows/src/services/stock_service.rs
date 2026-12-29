//! 30-second micro-indicator stock quote polling coordinator with in-flight guard.

use crate::core::stocks::{StockQuote, StockSymbol};
use crate::services::BgMessage;
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const STOCK_POLL_INTERVAL: Duration = Duration::from_secs(30);

pub struct StockService {
    pub symbols: Vec<StockSymbol>,
    pub quotes: HashMap<String, StockQuote>,
    last_poll: Option<Instant>,
    in_flight: Arc<AtomicBool>,
}

impl StockService {
    pub fn new(symbols: Vec<StockSymbol>) -> Self {
        Self {
            symbols,
            quotes: HashMap::new(),
            last_poll: None,
            in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_symbols(&mut self, symbols: Vec<StockSymbol>) {
        self.symbols = symbols;
        self.quotes.clear();
        self.last_poll = None;
    }

    pub fn on_updated(&mut self, code: String, quote: StockQuote) {
        self.quotes.insert(code, quote);
    }

    pub fn poll_if_due(&mut self, bg_tx: &Sender<BgMessage>) {
        if self.symbols.is_empty() || self.in_flight.load(Ordering::Acquire) {
            return;
        }
        let due = self
            .last_poll
            .map(|t| t.elapsed() >= STOCK_POLL_INTERVAL)
            .unwrap_or(true);
        if !due {
            return;
        }
        self.last_poll = Some(Instant::now());
        self.in_flight.store(true, Ordering::Release);
        let in_flight = self.in_flight.clone();
        let syms = self.symbols.clone();
        let tx = bg_tx.clone();
        thread::spawn(move || {
            for sym in syms {
                if let Some(quote) = sym.fetch_blocking() {
                    let _ = tx.send(BgMessage::StockUpdated {
                        code: sym.code,
                        quote,
                    });
                }
            }
            in_flight.store(false, Ordering::Release);
        });
    }
}
