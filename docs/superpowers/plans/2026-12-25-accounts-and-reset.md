# Accounts and Admin Reset Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A player makes an account in the launcher, the game shows that account's name, and the admin can reset,
rename, disable or delete accounts from the dashboard.

**Architecture:** The main server gets its own saved account store. The launcher signs in and keeps a token; the
small stand-in on the player's PC forwards the game's social requests to the server with that token, and the
server answers with that account's number and name. Signed out or unreachable, the stand-in answers as today.

**Tech Stack:** Rust (workspace, `--offline`), `pbkdf2` 0.13 and `sha2` (already downloaded), `ureq` 2 in the
launcher, egui.

**Spec:** [docs/superpowers/specs/2026-12-25-friends-and-accounts-design.md](../specs/2026-12-25-friends-and-accounts-design.md)
(stage 1 of 3; friends and party invites get their own plans).

## Global Constraints

- Branch `rust-rewrite`; never push; never commit game files, keys or account data.
- No new downloads: `cargo ... --offline` must keep working.
- Usernames: 3 to 20 characters, letters, digits, `_` and `-`; unique ignoring case.
- Passwords: at least 8 characters. Stored as PBKDF2-HMAC-SHA256, 600000 rounds, 16-byte random salt.
- Player numbers start at 1000101 and are never reused. 1000001 stays the signed-out player.
- Tokens: 32 random bytes as hex; the server stores only their SHA-256.
- A reset password is 12 random characters, shown once; that account must change it at next sign-in.
- The admin never sees a password hash in any response.
- Progress (saves) stays per install as today; this stage does not move it.
- Not in this plan: encrypted connection. It is required before the server is public.

## Review Focus

- Server restart: accounts and signed-in launchers survive it.
- Server off or unreachable: the game still starts and plays, signed out.
- A token for a disabled, deleted or just-reset account: refused at once, not at next restart.
- Two sign-ups for `Bob` and `bob` at the same moment: one wins.
- Wrong password over and over: refused for 60 s after 5 tries, including the right password.

---

### Task 1: Account store

**Files:**
- Create: `crates/nakama-server/src/accounts.rs`
- Modify: `crates/nakama-server/src/main.rs` (`mod accounts;`, `Server.accounts: Arc<Accounts>`),
  `crates/nakama-server/Cargo.toml` (`pbkdf2` with `hmac`, `sha2`, `rand`), root `Cargo.toml`
  (`[profile.dev.package.pbkdf2]` and `[profile.dev.package.sha2]` `opt-level = 3`)

**Interfaces:**
- Consumes: `nakama_storage::StorageService::{new, open, read, write, delete, list}`; owner `"system:accounts"`,
  collections `players` (key = id) and `sessions` (key = SHA-256 of token), `meta` key `next_number`.
- Produces:
  - `pub struct Player { pub id: String /* "acct-<16 hex>" */, pub number: u64, pub username: String, pub disabled: bool, pub must_change: bool, pub created: u64 }` (Serialize; the password record is private and never serialized outward)
  - `pub enum AccountError { BadUsername, WeakPassword, Taken, WrongLogin, Locked, Disabled, MustChange, BadToken, NotFound }`
  - `Accounts::new(storage: Arc<StorageService>) -> Accounts`
  - `register(&self, name, password) -> Result<(Player, String /* token */), AccountError>`
  - `login(&self, name, password) -> Result<(Player, String), AccountError>` (succeeds with `must_change`)
  - `change_password(&self, token, old, new) -> Result<(), AccountError>`
  - `player_for(&self, token) -> Result<Player, AccountError>` (`Disabled`, `MustChange`, `BadToken`)
  - `logout(&self, token)`, `list(&self) -> Vec<Player>`
  - `reset_password(&self, id) -> Result<String, AccountError>`, `rename(&self, id, new)`,
    `set_disabled(&self, id, bool)`, `delete(&self, id)` (all `Result<(), AccountError>` except reset)

- [ ] **Step 1: Write the failing tests** in `accounts.rs`, over `StorageService::new()` unless said:
  - `register_then_login_gives_a_working_token`: `player_for(token).username == "Bob"`, `number == 1000101`.
  - `names_are_unique_ignoring_case_and_checked`: `register("bob", ..)` after `Bob` is `Taken`; `"ab"`, `"a b"`, 21 chars are `BadUsername`; a 7-char password is `WeakPassword`.
  - `five_wrong_passwords_lock_the_name`: sixth try with the right password is `Locked`.
  - `reset_signs_out_and_forces_a_change`: old token is `BadToken`; login with the temporary one works, `player_for` is `MustChange`; after `change_password` it is `Ok`.
  - `disable_and_delete_refuse_the_token_at_once`; a deleted player's number is not given out again.
  - `rename_keeps_id_and_number`.
  - `accounts_and_sessions_survive_a_restart`: `StorageService::open(tmp)`, register, drop, reopen, `player_for(token)` is `Ok`.
  - `stored_text_holds_neither_password_nor_token`: read the file; assert neither string occurs.
- [ ] **Step 2:** `cargo test -p nakama-server --offline accounts` fails (module empty).
- [ ] **Step 3: Implement.** One `Mutex<()>` around every check-then-write; the lockout map lives in memory.
- [ ] **Step 4:** the same command passes.
- [ ] **Step 5:** Commit `feat: saved player accounts on the server`.

### Task 2: Account web calls

**Files:**
- Create: `crates/nakama-server/src/pve_account_http.rs`
- Modify: `crates/nakama-server/src/http.rs` (dispatch before the PGOS seam), `main.rs` (`mod`)

**Interfaces:**
- Consumes: Task 1.
- Produces: `handle(req: &Request, server: &Server, stream: &mut TcpStream) -> bool` and a pure
  `route(accounts: &Accounts, method: &str, path: &str, token: Option<&str>, body: &[u8]) -> (u16, String)`:
  `POST /pve/account/register|login` `{username,password}` → 200 `{token,username,number,must_change}`;
  `POST /pve/account/password` `{old,new}` and `POST /pve/account/logout` with header `x-pve-token` → `{}`.
  Errors `{"error":"<sentence>"}`: 400 bad name or weak password, 401 wrong login or bad token, 403 disabled or
  must change, 409 taken, 429 locked. A wrong username and a wrong password give the same sentence.

- [ ] **Step 1: Failing tests** on `route`: register → 200 with `number` 1000101; second register → 409;
  login wrong password and login unknown name → identical `(401, body)`; password change with header → 200.
- [ ] **Step 2:** `cargo test -p nakama-server --offline pve_account` fails.
- [ ] **Step 3: Implement** and dispatch from `http.rs`. Never log bodies or tokens.
- [ ] **Step 4:** passes. **Step 5:** Commit `feat: sign up and sign in over HTTP`.

### Task 3: Dashboard

**Files:**
- Modify: `crates/nakama-console/src/lib.rs`, `crates/nakama-server/src/console_http.rs`

**Interfaces:**
- Produces: `ConsoleService::authorize(&self, token, action, target) -> Result<String, ConsoleError>` (the
  existing private `admin`, made public); `GET /console/accounts` → `{"accounts":[Player]}`;
  `POST /console/accounts/{reset,rename,disable,delete}` `{id, username?, disabled?}`; reset →
  `{"password":"..."}`. A "Player accounts" card with those four buttons; the temporary password shows in a
  dialog once. All text through the page's `esc`.

- [ ] **Step 1: Failing tests** beside the existing console tests: no console token → 401; reset returns a
  password that signs in; the list JSON contains no `password` key; each action appears in `/console/audit`.
- [ ] **Step 2:** `cargo test -p nakama-server --offline console` fails.
- [ ] **Step 3: Implement.** **Step 4:** passes.
- [ ] **Step 5:** Commit `feat: the dashboard manages player accounts`.

### Task 4: The game is answered as the signed-in player

**Files:**
- Modify: `crates/nakama-protocol/src/lib.rs` (`mod pgos`), `crates/nakama-server/src/pgos_http.rs`

**Interfaces:**
- Produces: `pgos::body_for_player(path: &str, number: u64, name: &str) -> String`;
  `pgos::body_for(path)` = `body_for_player(path, 1000001, "Zeroradiance")`. Server: header `x-pve-token`
  present and good → that player's body; present and refused → 401; absent → `body_for(path)` as today.

- [ ] **Step 1: Failing tests:** for `/auth/authentication`, `/player/get_player_detail` and
  `/group/get_group_list`, `body_for_player(p, 1000101, "Bob")` contains `1000101` and no `1000001`;
  detail's `display_name` is `Bob`; a name holding `"` still parses as JSON. On the server, a pure
  `answer(accounts, path, token: Option<&str>) -> (u16, String)` with the three token cases.
- [ ] **Step 2:** `cargo test -p nakama-protocol -p nakama-server --offline` fails.
- [ ] **Step 3: Implement.** **Step 4:** passes.
- [ ] **Step 5:** Commit `feat: social replies carry the signed-in player`.

### Task 5: The stand-in forwards to the server

**Files:**
- Create: `crates/pgos-standin/src/forward.rs`
- Modify: `crates/pgos-standin/src/main.rs` (flags `--server http://host:port`, `--token-file <path>`; use in
  both the HTTP/1.1 and the h2 answer paths)

**Interfaces:**
- Produces: `forwards(path: &str) -> bool` (PGOS paths except `/dr/`, `/msgsvr/`, `/online/`);
  `fetch(server: &str, token: &str, path: &str, body: &[u8]) -> Option<String>` (std `TcpStream`, 2 s
  timeouts, `None` on anything but 200). `None` means: answer locally as today. The websocket stays local.
- The wire log must not gain the token: it is added to the outgoing request only.

- [ ] **Step 1: Failing tests** with a one-shot `TcpListener` as the server: the request carries the
  `x-pve-token` header and path, and the 200 body comes back; a 401 and a closed port give `None`;
  `forwards("/friend/get_friend_list")` and not `forwards("/dr/metrics")`.
- [ ] **Step 2:** `cargo test -p pgos-standin --offline forward` fails.
- [ ] **Step 3: Implement.** The token file is read per request, so sign-in works without a restart.
- [ ] **Step 4:** passes. **Step 5:** Commit `feat: the stand-in asks the server who you are`.

### Task 6: Launcher sign-in

**Files:**
- Create: `crates/pve-launcher/src/account.rs`
- Modify: `crates/pve-launcher/src/lib.rs`, `src/main.rs` (commands `account signup|signin|password|signout`,
  and start the stand-in in `run`), `Cargo.toml` (`ureq = "2"`)

**Interfaces:**
- Produces: `server_url(root) -> Option<String>` / `set_server_url(root, url)` (`config/server_url.txt`);
  `sign_up(root, name, password) -> Result<Signed, String>`, `sign_in(..)`, `change_password(root, old, new)`,
  `sign_out(root)`, `status(root) -> Option<(String, u64)>`; `Signed { username, number, must_change }`. Token in
  `config/account_token` (mode 0600 on Unix), name and number in `config/account.json`. Both gitignored.
- Errors are the server's sentence, or "Can't reach the server at <url>."
- `run`: if the stand-in's port is free, start the `pgos-standin` binary beside the launcher with that port,
  plus `--server` and `--token-file` when a server is set; stop it when the game closes (only the one it
  started). If the port is taken, say so and leave it. Passwords are read from the terminal, never arguments.

- [ ] **Step 1: Failing tests** against a one-shot listener: `sign_in` writes the token and `status` returns
  the name; a 401 leaves no token file and returns the server's sentence; `sign_out` removes both files even
  when the server is down.
- [ ] **Step 2:** `cargo test -p pve-launcher --offline account` fails.
- [ ] **Step 3: Implement.** **Step 4:** passes.
- [ ] **Step 5:** Commit `feat: the launcher signs you in`.

### Task 7: Account page in the window

**Files:**
- Modify: `crates/pve-gui/src/main.rs` (`Page::Account`, "Account" in the side list, `page_account`),
  `crates/pve-gui/Cargo.toml` (path dependency on `pve-launcher`)

**Interfaces:**
- Consumes: Task 6. Server address field; signed out: name, password, "Sign in", "Create account"; signed in:
  name, player number, "Change password", "Sign out"; `must_change` shows the change form and says why.
  Network calls run off the UI thread; password fields are masked and cleared after use.

- [ ] **Step 1:** `cargo build -p pve-gui --features gui --offline` passes after the change.
- [ ] **Step 2:** Open the window, screenshot the page signed out and signed in against a local server.
- [ ] **Step 3:** Commit `feat: account page in the launcher window`.

### Task 8: Check in the game

**Files:**
- Modify: `docs/HANDOFF.md`, the spec's status line

- [ ] **Step 1:** `cargo test --workspace --offline` with the game closed: 0 failed.
- [ ] **Step 2:** Run the server with a data folder, sign up in the launcher, restart the stand-in, launch the
  game (the user's go-ahead first), open the profile card: it shows the account's name. Screenshot it.
- [ ] **Step 3:** Stop the server, launch again: the game reaches the menu signed out.
- [ ] **Step 4:** Reset that account on the dashboard: the launcher asks for a new password.
- [ ] **Step 5:** Commit the notes.
