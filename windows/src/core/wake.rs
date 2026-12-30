//! Cross-thread wake-up for the UI pump. Background threads (PTY readers, service workers)
//! call [`WakeSignal::notify`]; the pump awaits [`WakeSignal::poll_woken`] next to its timer,
//! so output renders as soon as it arrives instead of on the next polling tick.
//! Std-only: no async runtime or channel crate is needed.

use parking_lot::Mutex;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

#[derive(Default)]
struct State {
    woken: bool,
    waker: Option<Waker>,
}

/// A level-triggered, coalescing wake flag with a single waiting task.
/// Any number of `notify` calls before the waiter runs result in one wake-up.
#[derive(Clone, Default)]
pub struct WakeSignal(Arc<Mutex<State>>);

impl WakeSignal {
    /// Mark the signal and wake the waiting task, if any. Cheap when already marked.
    pub fn notify(&self) {
        let waker = {
            let mut state = self.0.lock();
            if state.woken {
                return;
            }
            state.woken = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// `Ready` (clearing the mark) once notified; otherwise registers `cx`'s waker.
    pub fn poll_woken(&self, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.0.lock();
        if std::mem::take(&mut state.woken) {
            return Poll::Ready(());
        }
        state.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::Wake;

    struct CountingWaker(AtomicUsize);

    impl Wake for CountingWaker {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn notifications_before_polling_coalesce_into_one_wake() {
        let signal = WakeSignal::default();
        let mut cx = Context::from_waker(Waker::noop());
        assert!(signal.poll_woken(&mut cx).is_pending());
        signal.notify();
        signal.notify();
        assert!(signal.poll_woken(&mut cx).is_ready());
        assert!(signal.poll_woken(&mut cx).is_pending());
    }

    #[test]
    fn notify_from_another_thread_wakes_the_registered_task() {
        let counter = Arc::new(CountingWaker(AtomicUsize::new(0)));
        let waker = Waker::from(counter.clone());
        let mut cx = Context::from_waker(&waker);
        let signal = WakeSignal::default();
        assert!(signal.poll_woken(&mut cx).is_pending());
        let remote = signal.clone();
        std::thread::spawn(move || {
            remote.notify();
            remote.notify();
        })
        .join()
        .unwrap();
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);
        assert!(signal.poll_woken(&mut cx).is_ready());
    }
}
