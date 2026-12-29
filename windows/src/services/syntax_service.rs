//! Dedicated per-document coalescing Tree-sitter syntax worker service.
//!
//! Accepts O(1) `ropey::Rope` snapshots on the UI thread, coalesces burst edits independently
//! per `doc_id` (so rapid typing in tab A never drops queued highlights for tab B), and emits
//! strictly disjoint highlight spans back over `BgMessage::SyntaxDone`.

use crate::services::BgMessage;
use crate::syntax::{Grammar, SyntaxEngine};
use crossbeam_channel::{unbounded, Sender};
use ropey::Rope;
use std::collections::{HashMap, VecDeque};
use std::thread;

pub struct SyntaxService {
    tx: Sender<(u64, u64, Grammar, Rope)>,
}

impl SyntaxService {
    pub fn spawn(bg_tx: Sender<BgMessage>) -> Self {
        let (tx, rx) = unbounded::<(u64, u64, Grammar, Rope)>();
        let _ = thread::Builder::new()
            .name("rio-syntax".into())
            .spawn(move || {
                let mut engine = SyntaxEngine::new();
                let mut order: VecDeque<u64> = VecDeque::new();
                let mut latest_by_doc: HashMap<u64, (u64, Grammar, Rope)> = HashMap::new();

                while let Ok((doc_id, version, grammar, rope)) = rx.recv() {
                    if !latest_by_doc.contains_key(&doc_id) {
                        order.push_back(doc_id);
                    }
                    latest_by_doc.insert(doc_id, (version, grammar, rope));
                    while let Ok((d, v, g, r)) = rx.try_recv() {
                        if !latest_by_doc.contains_key(&d) {
                            order.push_back(d);
                        }
                        latest_by_doc.insert(d, (v, g, r));
                    }
                    while let Some(d) = order.pop_front() {
                        while let Ok((nd, nv, ng, nr)) = rx.try_recv() {
                            if !latest_by_doc.contains_key(&nd) {
                                order.push_back(nd);
                            }
                            latest_by_doc.insert(nd, (nv, ng, nr));
                        }
                        if let Some((ver, gram, doc_rope)) = latest_by_doc.remove(&d) {
                            let source = doc_rope.to_string();
                            if let Some((_tree, spans)) = engine.highlight_full(gram, &source) {
                                let _ = bg_tx.send(BgMessage::SyntaxDone {
                                    doc_id: d,
                                    version: ver,
                                    spans,
                                });
                            }
                        }
                    }
                }
            });
        Self { tx }
    }

    pub fn submit(&self, doc_id: u64, version: u64, grammar: Grammar, snapshot: Rope) {
        let _ = self.tx.send((doc_id, version, grammar, snapshot));
    }
}
