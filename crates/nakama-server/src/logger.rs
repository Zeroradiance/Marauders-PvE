//! Minimal leveled logger (stands in for Nakama's zap logger at the spine level).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Lines kept for the dashboard.
const KEPT: usize = 200;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Line {
    pub at: u64,
    pub level: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn parse(s: &str) -> Option<Level> {
        match s.to_lowercase().as_str() {
            "trace" => Some(Level::Trace),
            "debug" => Some(Level::Debug),
            "info" => Some(Level::Info),
            "warn" => Some(Level::Warn),
            "error" => Some(Level::Error),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Level::Trace => "TRACE",
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Logger {
    level: Level,
    recent: Arc<Mutex<VecDeque<Line>>>,
}

impl Logger {
    pub fn new(level: Level) -> Self {
        Self { level, recent: Default::default() }
    }

    /// The last lines written, oldest first.
    pub fn recent(&self) -> Vec<Line> {
        self.recent.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    pub fn log(&self, level: Level, msg: &str) {
        if level < self.level {
            return;
        }
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        println!("[{}] {} {}", millis, level.as_str(), msg);
        let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        if recent.len() == KEPT {
            recent.pop_front();
        }
        recent.push_back(Line { at: millis as u64, level: level.as_str(), text: msg.to_string() });
    }

    pub fn trace(&self, msg: &str) {
        self.log(Level::Trace, msg)
    }
    pub fn debug(&self, msg: &str) {
        self.log(Level::Debug, msg)
    }
    pub fn info(&self, msg: &str) {
        self.log(Level::Info, msg)
    }
    pub fn warn(&self, msg: &str) {
        self.log(Level::Warn, msg)
    }
    pub fn error(&self, msg: &str) {
        self.log(Level::Error, msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_parsing_and_ordering() {
        assert_eq!(Level::parse("DEBUG"), Some(Level::Debug));
        assert_eq!(Level::parse("nonsense"), None);
        assert!(Level::Warn > Level::Info);
    }

    #[test]
    fn keeps_the_last_lines_and_only_those_it_writes() {
        let log = Logger::new(Level::Info);
        log.debug("not written");
        for n in 0..KEPT + 3 {
            log.info(&n.to_string());
        }
        let kept = log.clone().recent();
        assert_eq!((kept.len(), kept[0].text.as_str()), (KEPT, "3"));
    }
}