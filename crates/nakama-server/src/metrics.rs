//! Counter metrics (stands in for Nakama's tracker at the spine level).

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct Metrics {
    counters: Mutex<HashMap<String, u64>>,
}

impl Metrics {
    pub fn inc(&self, name: &str) {
        *self.counters.lock().unwrap().entry(name.to_string()).or_insert(0) += 1;
    }

    pub fn add(&self, name: &str, delta: u64) {
        *self.counters.lock().unwrap().entry(name.to_string()).or_insert(0) += delta;
    }

    pub fn get(&self, name: &str) -> u64 {
        self.counters.lock().unwrap().get(name).copied().unwrap_or(0)
    }

    pub fn snapshot(&self) -> HashMap<String, u64> {
        self.counters.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_accumulate() {
        let m = Metrics::default();
        m.inc("rpc_calls");
        m.add("rpc_calls", 4);
        assert_eq!(m.get("rpc_calls"), 5);
        assert_eq!(m.get("unknown"), 0);
        assert_eq!(m.snapshot().get("rpc_calls"), Some(&5));
    }
}