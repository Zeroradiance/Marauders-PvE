//! Full-edition database backend: PostgreSQL over the wire protocol (also
//! compatible with CockroachDB, the oracle's database). One connection behind
//! a mutex — friend-scale servers mutate storage a few times per raid, not per
//! frame; connection pooling is future work, not a correctness need.
//!
//! TLS: v1 connects with `NoTls`. The self-host target is a database on the
//! same host or a private network (docker bridge, LAN, or tunnel); a database
//! exposed to the public internet must be reached through a tunnel until the
//! `MakeTlsConnect` seam below grows a rustls implementation. This mirrors
//! libpq's own default (`sslmode=prefer`) being unsafe only when the network
//! is hostile — the deployment guidance in docs/PORT-PLAN.md is the control.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use postgres::{Client, NoTls};

use crate::Backend;

/// Key/value backend backed by a `storage_kv` table (key TEXT PRIMARY KEY,
/// value TEXT NOT NULL), created on connect if absent.
pub struct SqlBackend {
    client: Mutex<Client>,
    dsn: String,
    table: &'static str,
    errors: AtomicU64,
}

impl SqlBackend {
    /// Connect to the database at `dsn` (libpq connection string, e.g.
    /// `postgres://user:pass@host:5432/db`) and ensure the storage table exists.
    pub fn connect(dsn: &str) -> Result<Self, postgres::Error> {
        Self::connect_table(dsn, "storage_kv")
    }

    /// The same, keeping the rows in `table` (a name from this program, never from a request).
    pub fn connect_table(dsn: &str, table: &'static str) -> Result<Self, postgres::Error> {
        let mut client = Client::connect(dsn, NoTls)?;
        // CREATE TABLE IF NOT EXISTS is not atomic across sessions — two
        // concurrent connects to a fresh database can both pass the existence
        // check and one then fails on the catalog's unique index. A transaction
        // advisory lock held across the DDL serialises the connects: the second
        // session waits until the first's create has committed (and the table is
        // visible), so IF NOT EXISTS does its job.
        client.batch_execute(&format!(
            "SELECT pg_advisory_xact_lock(73506752);
             CREATE TABLE IF NOT EXISTS {table} (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );"
        ))?;
        Ok(Self { client: Mutex::new(client), dsn: dsn.to_string(), table, errors: AtomicU64::new(0) })
    }

    /// Run a query against the shared connection. The `Backend` trait has no
    /// error channel (mirroring the port's simplified storage surface), so DB
    /// failures degrade safely — `get` → absent, `set` → no-op, `delete` →
    /// false — and are reported on stderr so they land in the server log
    /// instead of vanishing. A poisoned mutex means the connection is
    /// unusable anyway; treat it the same way.
    fn with<T>(
        &self,
        what: &str,
        f: impl FnOnce(&mut Client) -> Result<T, postgres::Error>,
    ) -> Option<T> {
        let mut guard = match self.client.lock() {
            Ok(g) => g,
            Err(_) => {
                eprintln!("[nakama-storage] database connection poisoned during {what}");
                self.errors.fetch_add(1, Ordering::SeqCst);
                return None;
            }
        };
        // a restarted database closes the connection for good: make a new one
        if guard.is_closed() {
            if let Ok(client) = Client::connect(&self.dsn, NoTls) {
                *guard = client;
            }
        }
        match f(&mut guard) {
            Ok(v) => Some(v),
            Err(e) => {
                eprintln!("[nakama-storage] database error during {what}: {e}");
                self.errors.fetch_add(1, Ordering::SeqCst);
                None
            }
        }
    }
}

impl Backend for SqlBackend {
    fn get(&self, key: &str) -> Option<String> {
        self.with("get", |c| {
            let row = c.query_opt(&format!("SELECT value FROM {} WHERE key = $1", self.table), &[&key])?;
            match row {
                Some(row) => Ok(Some(row.try_get::<_, String>(0)?)),
                None => Ok(None),
            }
        })
        .flatten()
    }

    fn set(&self, key: &str, value: &str) {
        self.with("set", |c| {
            c.execute(
                &format!(
                    "INSERT INTO {} (key, value) VALUES ($1, $2)
                     ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
                    self.table
                ),
                &[&key, &value],
            )?;
            Ok(())
        });
    }

    fn delete(&self, key: &str) -> bool {
        self.with("delete", |c| {
            let n = c.execute(&format!("DELETE FROM {} WHERE key = $1", self.table), &[&key])?;
            Ok(n > 0)
        })
        .unwrap_or(false)
    }

    fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        let pattern = like_escape(prefix);
        self.with("keys_with_prefix", move |c| {
            let rows = c.query(&format!("SELECT key FROM {} WHERE key LIKE $1", self.table), &[&pattern])?;
            rows.iter()
                .map(|row| row.try_get::<_, String>(0))
                .collect::<Result<Vec<String>, _>>()
        })
        .unwrap_or_default()
    }

    fn errors(&self) -> u64 {
        self.errors.load(Ordering::SeqCst)
    }
}

/// Escape SQL `LIKE` metacharacters so a user key containing `%` or `_`
/// matches literally; the trailing `%` is the prefix wildcard we add.
fn like_escape(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 4);
    for ch in prefix.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out.push('%');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_prefix_escapes_wildcards() {
        assert_eq!(like_escape("u1.stash."), "u1.stash.%");
        assert_eq!(like_escape("50%_\\x"), "50\\%\\_\\\\x%");
    }

    /// Real-database integration test. Skipped unless `MARAUDERS_TEST_DB_DSN`
    /// is set; docs/PORT-PLAN.md documents spinning up a throwaway Postgres:
    ///   docker run -d --rm --name marauders-pgtest -e POSTGRES_PASSWORD=pgtest \
    ///     -e POSTGRES_DB=marauders_test -p 127.0.0.1:55432:5432 postgres:16-alpine
    #[test]
    fn sql_backend_round_trip_against_real_db() {
        let Ok(dsn) = std::env::var("MARAUDERS_TEST_DB_DSN") else {
            eprintln!("skip: set MARAUDERS_TEST_DB_DSN to run the sql backend integration test");
            return;
        };
        let backend = SqlBackend::connect(&dsn).expect("connect to test database");

        backend.set("u1.stash.player", "{\"slots\":10}");
        assert_eq!(backend.get("u1.stash.player").as_deref(), Some("{\"slots\":10}"));

        // upsert, not duplicate-key failure
        backend.set("u1.stash.player", "{\"slots\":11}");
        assert_eq!(backend.get("u1.stash.player").as_deref(), Some("{\"slots\":11}"));

        backend.set("u1.inv.gun", "x");
        let mut keys = backend.keys_with_prefix("u1.");
        keys.sort();
        assert_eq!(
            keys,
            vec!["u1.inv.gun".to_string(), "u1.stash.player".to_string()]
        );

        assert!(backend.delete("u1.stash.player"));
        assert!(!backend.delete("u1.stash.player"));
        assert!(backend.get("u1.stash.player").is_none());
        backend.delete("u1.inv.gun");
    }

    /// Service-level: data written through one connection survives a fresh
    /// connection — the whole point of the full edition.
    #[test]
    fn sql_backend_persists_across_connections() {
        let Ok(dsn) = std::env::var("MARAUDERS_TEST_DB_DSN") else {
            return;
        };
        let s1 = crate::StorageService::with_backend(Box::new(
            SqlBackend::connect(&dsn).expect("connect"),
        ));
        s1.write("u2", "stash", "player", serde_json::json!({"hp": 100}));
        drop(s1);

        let s2 = crate::StorageService::with_backend(Box::new(
            SqlBackend::connect(&dsn).expect("reconnect"),
        ));
        let back = s2.read("u2", "stash", "player").expect("survives reconnect");
        assert_eq!(back.value, serde_json::json!({"hp": 100}));
        s2.delete("u2", "stash", "player");
    }
}