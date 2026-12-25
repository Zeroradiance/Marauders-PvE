# Accounts, friends and party invites

Status: approved (2026-12-25); stage 1 built and checked in the game (2026-12-25). Stage 1 plan: ../plans/2026-12-25-accounts-and-reset.md

## Intent

People have an account on a Marauders PvE server, add each other as friends, invite friends to their crew or
party, and go on a raid together. The server will be public later. The server's admin can help players who are
locked out.

## Goals

- A player makes an account (username and password) once, in the launcher, which then stays signed in.
- The game's own side bar friends screen works against the server: find a player by name, send a request,
  accept or reject, remove, block, see who is online.
- A player invites a friend to their party from the game's own screen.
- The admin can, from the dashboard: list accounts, reset a password, change a username, disable or delete an
  account. Friends and saves stay with the account through a reset or rename.

## Not goals

- No friends screen of our own in the overlay: keep the game vanilla.
- No e-mail, and no self-service "forgot password". The admin is the recovery path.
- Raiding together is the reason for invites but gets its own design: today's co-op takes one joiner, and only
  once the host is in a raid. PvP likewise.
- No official services, Steam friends or achievements.

Failure even if it "works": one player can act as another by editing a file or an ID.

## Constraints

- Nothing is pushed; no game files or keys are committed.
- The game signs in with a Steam ticket from the emulator and never sends our password. It cannot prove who a
  player is by itself.
- The admin never sees a password, old or new after the player changes it.

## Added by the user (2026-12-25, during the build)

- The dashboard offers the database: SQLite (nothing to set up, the default) or PostgreSQL. SQLite needs crates
  from crates.io (`rusqlite`, bundled), so ask before fetching. A switch takes effect at the next server
  restart; say what happens to the data already there before building it.
- Encrypt the traffic. Fika's server (SPT) serves HTTPS and WSS with a self-signed certificate (seen in its
  logs and community Docker setups, not in its source). Ours: the same, with the launcher remembering the
  server's certificate at first sign-in. Its own step, before the server is public.

## Approaches (how the game's friends screen reaches the server)

1. **The main Rust server answers the game's friend requests** (chosen). It already has accounts, friends
   (`/v2/friend`), parties, a dashboard and storage; `pgos_http.rs` already receives the game's requests but
   returns canned replies. One place holds the truth.
2. The small stand-in translates each game request into the main server's existing API. Less change to the
   server, but two layers to keep in step, on every player's PC.
3. A friends screen of our own in the overlay. Full control, but not the vanilla game.

## Decided

- Username and password, signed in from the launcher; the admin can reset both.
- The game's own friends screen.
- Order, each tried in the game before the next: accounts and reset, then friends, then party invites.

## My calls (change any)

- **Proving who you are.** The launcher signs in and gets a session token. A small relay on the player's PC (the
  stand-in's place today) passes the game's requests to the server and adds the token. The server takes the
  player's identity from the token only, never from an ID the game sends.
- **Reset.** The admin's reset makes a temporary password, shown once. The player must pick a new one at next
  sign-in. A reset or disable signs that account out everywhere. Every admin action is logged.
- **Players** can change their own password in the launcher when they know the old one.
- **Usernames** are unique, ignoring case. The game shows the username. Each account gets its own player number
  (today everyone is 1000001).
- **Before the server is public:** passwords stored with a slow hash (PBKDF2, already on this PC; no download) instead of today's salted
  SHA-256, sign-in attempts rate limited, and the connection encrypted.
- **Testing** with one PC and one game: the second player is a test account driven by script.

## What the game asks for

- Friends: `/friend/get_friend_list`, `add_friend_request`, `accept_friend_request`, `reject_friend_request`,
  `get_received_friend_requests`, `get_sent_friend_requests`, `del_sent_friend_request`, `remove_friend`,
  `subscribe_friend_presence`; blocking under `/player/`.
- Live updates (a request arrives, a friend comes online) go over the game's websocket, which only the
  stand-in serves today.
- Invites: the game has both `/group/invite_player_to_group` and `/lobby/invite_member`, and its own
  `InviteFriend` / `InviteFriendToCrew` functions.

## Open, to be traced before building that step

- Which of those the invite button uses, and what "party" and "crew" map to.
- The request and reply shapes for search and friend requests, and the websocket messages for live updates.
- Whether account data already survives a server restart in every edition.

## Built 2026-12-25 (stage 1)

- Accounts have a store of their own: `accounts.json` in the server's data folder, or the `accounts_kv` table on
  PostgreSQL. Game requests choose storage keys, so sharing their store would let one forge an account.
- Limits: 4 password checks at once, 30 new accounts a minute, 5 wrong tries lock a name for a minute.
- Not tried against a real PostgreSQL, and not yet checked in the game.
- Still open from review: sign-ins never expire; a server address without a port (port 80) signs in but the
  stand-in cannot reach it.
