//! Shutdown registry (mirrors Nakama's server/shutdown.go at the spine level):
//! register handlers, trigger once, every handler runs exactly once.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub type Handler = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub struct Shutdown {
    handlers: Mutex<Vec<Handler>>,
    fired: AtomicBool,
}

impl Shutdown {
    pub fn on_shutdown(&self, handler: Handler) {
        self.handlers.lock().unwrap().push(handler);
    }

    /// Fire all handlers. Returns true if this call fired them (first wins).
    pub fn trigger(&self) -> bool {
        if self.fired.swap(true, Ordering::SeqCst) {
            return false;
        }
        let handlers = self.handlers.lock().unwrap().clone();
        for h in handlers {
            h();
        }
        true
    }

    pub fn handler_count(&self) -> usize {
        self.handlers.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    #[test]
    fn handlers_run_exactly_once() {
        let sd = Shutdown::default();
        let ran = Arc::new(AtomicU64::new(0));
        let c = ran.clone();
        sd.on_shutdown(Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
        }));
        assert!(sd.trigger());
        assert!(!sd.trigger());
        assert_eq!(ran.load(Ordering::SeqCst), 1);
        assert_eq!(sd.handler_count(), 1);
    }
}