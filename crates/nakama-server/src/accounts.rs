//! Player accounts: a name and a password, saved through the storage service, with sign-in tokens the admin can
//! cut off. Separate from the oracle-shaped `AuthService` (memory only, and it trusts the id a client presents):
//! an `acct-` id cannot be reached through any of its providers.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nakama_storage::{StorageOpWrite, StorageService};
use pbkdf2::pbkdf2_hmac;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The storage owner of every account row (the dashboard's storage browser leaves it out).
pub const OWNER: &str = "system-accounts";
const PLAYERS: &str = "players";
const SESSIONS: &str = "sessions";
const ROUNDS: u32 = 600_000;
/// 1000001 is the signed-out player the stand-in answers as.
const FIRST_NUMBER: u64 = 1_000_101;
const TRIES: u32 = 5;
const LOCK: Duration = Duration::from_secs(60);

/// An account as everything outside this module sees it (no password record).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub number: u64,
    pub username: String,
    pub disabled: bool,
    pub must_change: bool,
    pub created: u64,
}

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(flatten)]
    player: Player,
    password: String,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum AccountError {
    BadUsername,
    WeakPassword,
    Taken,
    WrongLogin,
    Locked,
    Disabled,
    MustChange,
    BadToken,
    NotFound,
}

impl std::fmt::Display for AccountError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::BadUsername => "A name is 3 to 20 letters, digits, _ or -.",
            Self::WeakPassword => "A password is at least 8 characters, and not the one you have now.",
            Self::Taken => "That name is taken.",
            Self::WrongLogin => "Wrong name or password.",
            Self::Locked => "Too many wrong tries. Wait a minute.",
            Self::Disabled => "This account is disabled. Ask the server's admin.",
            Self::MustChange => "Your password was reset. Pick a new one.",
            Self::BadToken => "You are signed out. Sign in again.",
            Self::NotFound => "No such account.",
        })
    }
}

pub struct Accounts {
    storage: Arc<StorageService>,
    /// Held across every check-then-write.
    write: Mutex<()>,
    /// lower-case name -> (wrong tries in a row, locked until)
    tries: Mutex<HashMap<String, (u32, Option<Instant>)>>,
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::rng().fill_bytes(&mut b);
    hex(&b)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn derive(password: &str, salt: &str, rounds: u32) -> String {
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), salt.as_bytes(), rounds, &mut out);
    hex(&out)
}

fn hash(password: &str) -> String {
    let salt = random_hex(16);
    format!("{ROUNDS}${salt}${}", derive(password, &salt, ROUNDS))
}

fn verify(password: &str, record: &str) -> bool {
    let mut parts = record.split('$');
    let (Some(rounds), Some(salt), Some(want)) = (parts.next(), parts.next(), parts.next()) else { return false };
    let Ok(rounds) = rounds.parse() else { return false };
    derive(password, salt, rounds) == want
}

fn check_name(name: &str) -> Result<(), AccountError> {
    let ok = (3..=20).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    ok.then_some(()).ok_or(AccountError::BadUsername)
}

fn check_password(password: &str) -> Result<(), AccountError> {
    (password.chars().count() >= 8).then_some(()).ok_or(AccountError::WeakPassword)
}

fn token_key(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

impl Accounts {
    pub fn new(storage: Arc<StorageService>) -> Self {
        Self { storage, write: Mutex::new(()), tries: Mutex::new(HashMap::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, ()> {
        self.write.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn records(&self) -> Vec<Record> {
        self.storage
            .list(OWNER, PLAYERS)
            .into_iter()
            .filter_map(|o| serde_json::from_value(o.value).ok())
            .collect()
    }

    fn record(&self, id: &str) -> Result<Record, AccountError> {
        self.storage
            .read(OWNER, PLAYERS, id)
            .and_then(|o| serde_json::from_value(o.value).ok())
            .ok_or(AccountError::NotFound)
    }

    fn by_name(&self, name: &str) -> Option<Record> {
        self.records().into_iter().find(|r| r.player.username.eq_ignore_ascii_case(name))
    }

    /// Every row is hidden from the storage API: players read only public rows and their own.
    fn put(&self, collection: &str, key: &str, value: serde_json::Value) {
        let op = StorageOpWrite {
            owner_id: OWNER.to_string(),
            collection: collection.to_string(),
            key: key.to_string(),
            value,
            version: String::new(),
            permission_read: Some(false),
            permission_write: Some(false),
        };
        self.storage.write_objects(&[op], true).expect("an authoritative write is not refused");
    }

    fn save(&self, r: &Record) {
        let value = serde_json::to_value(r).expect("an account record serialises");
        self.put(PLAYERS, &r.player.id, value);
    }

    fn new_session(&self, id: &str) -> String {
        let token = random_hex(32);
        self.put(SESSIONS, &token_key(&token), serde_json::json!({ "player": id }));
        token
    }

    /// Drop every sign-in of `id`, except the one stored under `keep`.
    fn sign_out_everywhere(&self, id: &str, keep: Option<&str>) {
        for o in self.storage.list(OWNER, SESSIONS) {
            if o.value["player"] == id && Some(o.key.as_str()) != keep {
                self.storage.delete(OWNER, SESSIONS, &o.key);
            }
        }
    }

    fn session(&self, token: &str) -> Result<Record, AccountError> {
        let o = self.storage.read(OWNER, SESSIONS, &token_key(token)).ok_or(AccountError::BadToken)?;
        let id = o.value["player"].as_str().ok_or(AccountError::BadToken)?;
        self.record(id).map_err(|_| AccountError::BadToken)
    }

    pub fn register(&self, name: &str, password: &str) -> Result<(Player, String), AccountError> {
        check_name(name)?;
        check_password(password)?;
        let password = hash(password);
        let _held = self.lock();
        if self.by_name(name).is_some() {
            return Err(AccountError::Taken);
        }
        let number = self
            .storage
            .read(OWNER, "meta", "next_number")
            .and_then(|o| o.value.as_u64())
            .unwrap_or(FIRST_NUMBER);
        self.put("meta", "next_number", serde_json::json!(number + 1));
        let player = Player {
            id: format!("acct-{}", random_hex(8)),
            number,
            username: name.to_string(),
            disabled: false,
            must_change: false,
            created: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        };
        self.save(&Record { player: player.clone(), password });
        let token = self.new_session(&player.id);
        Ok((player, token))
    }

    pub fn login(&self, name: &str, password: &str) -> Result<(Player, String), AccountError> {
        let key = name.to_ascii_lowercase();
        {
            let mut tries = self.tries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, Some(until))) = tries.get(&key) {
                if Instant::now() < *until {
                    return Err(AccountError::Locked);
                }
                tries.remove(&key);
            }
            // Counted before the check, so tries made at the same moment count too.
            let t = tries.entry(key.clone()).or_insert((0, None));
            t.0 += 1;
            if t.0 >= TRIES {
                t.1 = Some(Instant::now() + LOCK);
            }
        }
        let found = self.by_name(name);
        // An unknown name costs the same work as a wrong password.
        let ok = match &found {
            Some(r) => verify(password, &r.password),
            None => {
                derive(password, "no-such-account", ROUNDS);
                false
            }
        };
        let Some(r) = found.filter(|_| ok) else { return Err(AccountError::WrongLogin) };
        self.tries.lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        let _held = self.lock();
        // Read again: a reset, disable or delete may have happened during the password check.
        let now = self.record(&r.player.id).map_err(|_| AccountError::WrongLogin)?;
        if now.password != r.password {
            return Err(AccountError::WrongLogin);
        }
        if now.player.disabled {
            return Err(AccountError::Disabled);
        }
        let token = self.new_session(&now.player.id);
        Ok((now.player, token))
    }

    pub fn change_password(&self, token: &str, old: &str, new: &str) -> Result<(), AccountError> {
        check_password(new)?;
        let _held = self.lock();
        let mut r = self.session(token)?;
        if !verify(old, &r.password) {
            return Err(AccountError::WrongLogin);
        }
        if old == new {
            return Err(AccountError::WeakPassword);
        }
        r.password = hash(new);
        r.player.must_change = false;
        self.save(&r);
        self.sign_out_everywhere(&r.player.id, Some(&token_key(token)));
        Ok(())
    }

    pub fn player_for(&self, token: &str) -> Result<Player, AccountError> {
        let p = self.session(token)?.player;
        if p.disabled {
            return Err(AccountError::Disabled);
        }
        if p.must_change {
            return Err(AccountError::MustChange);
        }
        Ok(p)
    }

    pub fn logout(&self, token: &str) {
        self.storage.delete(OWNER, SESSIONS, &token_key(token));
    }

    pub fn list(&self) -> Vec<Player> {
        let mut all: Vec<Player> = self.records().into_iter().map(|r| r.player).collect();
        all.sort_by_key(|p| p.number);
        all
    }

    pub fn reset_password(&self, id: &str) -> Result<String, AccountError> {
        let temp = random_hex(6);
        let password = hash(&temp);
        let _held = self.lock();
        let mut r = self.record(id)?;
        r.password = password;
        r.player.must_change = true;
        self.save(&r);
        self.sign_out_everywhere(id, None);
        let name = r.player.username.to_ascii_lowercase();
        self.tries.lock().unwrap_or_else(|e| e.into_inner()).remove(&name);
        Ok(temp)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), AccountError> {
        check_name(name)?;
        let _held = self.lock();
        let mut r = self.record(id)?;
        if self.by_name(name).is_some_and(|other| other.player.id != id) {
            return Err(AccountError::Taken);
        }
        r.player.username = name.to_string();
        self.save(&r);
        Ok(())
    }

    pub fn set_disabled(&self, id: &str, disabled: bool) -> Result<(), AccountError> {
        let _held = self.lock();
        let mut r = self.record(id)?;
        r.player.disabled = disabled;
        self.save(&r);
        if disabled {
            self.sign_out_everywhere(id, None);
        }
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<(), AccountError> {
        let _held = self.lock();
        self.record(id)?;
        self.storage.delete(OWNER, PLAYERS, id);
        self.sign_out_everywhere(id, None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new() -> Accounts {
        Accounts::new(Arc::new(StorageService::new()))
    }

    #[test]
    fn register_then_login_gives_a_working_token() {
        let a = new();
        let (p, token) = a.register("Bob", "password1").unwrap();
        assert_eq!((p.username.as_str(), p.number), ("Bob", 1000101));
        assert!(p.id.starts_with("acct-"));
        assert_eq!(a.player_for(&token).unwrap().username, "Bob");
        let (_, second) = a.login("bob", "password1").unwrap();
        assert_ne!(token, second);
        assert_eq!(a.player_for(&second).unwrap().number, 1000101);
    }

    #[test]
    fn names_are_unique_ignoring_case_and_checked() {
        let a = new();
        a.register("Bob", "password1").unwrap();
        assert_eq!(a.register("bob", "password1").unwrap_err(), AccountError::Taken);
        for bad in ["ab", "a b", "abcdefghijklmnopqrstu", "bob\""] {
            assert_eq!(a.register(bad, "password1").unwrap_err(), AccountError::BadUsername, "{bad}");
        }
        assert_eq!(a.register("Carl", "1234567").unwrap_err(), AccountError::WeakPassword);
    }

    #[test]
    fn five_wrong_passwords_lock_the_name() {
        let a = new();
        a.register("Bob", "password1").unwrap();
        for _ in 0..5 {
            assert_eq!(a.login("Bob", "nope-nope").unwrap_err(), AccountError::WrongLogin);
        }
        assert_eq!(a.login("BOB", "password1").unwrap_err(), AccountError::Locked);
        assert_eq!(a.login("Nobody", "password1").unwrap_err(), AccountError::WrongLogin);
    }

    #[test]
    fn reset_signs_out_and_forces_a_change() {
        let a = new();
        let (p, old) = a.register("Bob", "password1").unwrap();
        let temp = a.reset_password(&p.id).unwrap();
        assert_eq!(temp.len(), 12);
        assert_eq!(a.player_for(&old).unwrap_err(), AccountError::BadToken);
        assert_eq!(a.login("Bob", "password1").unwrap_err(), AccountError::WrongLogin);
        let (p, token) = a.login("Bob", &temp).unwrap();
        assert!(p.must_change);
        assert_eq!(a.player_for(&token).unwrap_err(), AccountError::MustChange);
        assert_eq!(a.change_password(&token, &temp, &temp).unwrap_err(), AccountError::WeakPassword);
        a.change_password(&token, &temp, "password2").unwrap();
        assert!(!a.player_for(&token).unwrap().must_change);
        a.login("Bob", "password2").unwrap();
    }

    #[test]
    fn a_password_change_signs_out_the_other_places_and_logout_this_one() {
        let a = new();
        let (_, here) = a.register("Bob", "password1").unwrap();
        let (_, there) = a.login("Bob", "password1").unwrap();
        assert_eq!(a.change_password(&here, "wrong-old", "password2").unwrap_err(), AccountError::WrongLogin);
        a.change_password(&here, "password1", "password2").unwrap();
        assert!(a.player_for(&here).is_ok());
        assert_eq!(a.player_for(&there).unwrap_err(), AccountError::BadToken);
        a.logout(&here);
        assert_eq!(a.player_for(&here).unwrap_err(), AccountError::BadToken);
    }

    #[test]
    fn disable_and_delete_refuse_the_token_at_once() {
        let a = new();
        let (p, token) = a.register("Bob", "password1").unwrap();
        a.set_disabled(&p.id, true).unwrap();
        assert!(a.player_for(&token).is_err());
        assert_eq!(a.login("Bob", "password1").unwrap_err(), AccountError::Disabled);
        a.set_disabled(&p.id, false).unwrap();
        let (_, token) = a.login("Bob", "password1").unwrap();
        a.delete(&p.id).unwrap();
        assert!(a.player_for(&token).is_err());
        assert!(a.list().is_empty());
        assert_eq!(a.delete(&p.id).unwrap_err(), AccountError::NotFound);
        assert_eq!(a.register("Bob", "password1").unwrap().0.number, 1000102);
    }

    #[test]
    fn rename_keeps_id_and_number() {
        let a = new();
        let (p, token) = a.register("Bob", "password1").unwrap();
        a.register("Carl", "password1").unwrap();
        assert_eq!(a.rename(&p.id, "carl").unwrap_err(), AccountError::Taken);
        a.rename(&p.id, "Robert").unwrap();
        let q = a.player_for(&token).unwrap();
        assert_eq!((q.id, q.number, q.username.as_str()), (p.id, p.number, "Robert"));
        a.login("robert", "password1").unwrap();
    }

    #[test]
    fn two_sign_ups_for_one_name_at_once_leave_one() {
        let a = Arc::new(new());
        let threads: Vec<_> = ["Bob", "bob", "BOB", "boB"]
            .into_iter()
            .map(|n| {
                let a = a.clone();
                std::thread::spawn(move || a.register(n, "password1").is_ok())
            })
            .collect();
        let wins = threads.into_iter().map(|t| t.join().unwrap()).filter(|w| *w).count();
        assert_eq!((wins, a.list().len()), (1, 1));
    }

    #[test]
    fn nothing_saved_is_readable_through_the_storage_api_or_dashboard() {
        let storage = Arc::new(StorageService::new());
        Accounts::new(storage.clone()).register("Bob", "password1").unwrap();
        for (owner, obj) in storage.list_all("") {
            assert_eq!(obj.permission_read, Some(false), "{owner} {}", obj.collection);
            assert_eq!(obj.permission_write, Some(false));
        }
    }

    #[test]
    fn saved_across_a_restart_with_no_password_or_token_in_the_file() {
        let path = std::env::temp_dir().join(format!("pve-accounts-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let token = {
            let a = Accounts::new(Arc::new(StorageService::open(&path).unwrap()));
            a.register("Bob", "very-secret-pw").unwrap().1
        };
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("very-secret-pw") && !text.contains(&token));
        let a = Accounts::new(Arc::new(StorageService::open(&path).unwrap()));
        assert_eq!(a.player_for(&token).unwrap().username, "Bob");
        assert_eq!(a.register("Carl", "password1").unwrap().0.number, 1000102);
        let _ = std::fs::remove_file(&path);
    }
}
