# Slice 16 — PgosWeaver / Launcher (PGOS frontend)

**Target:** the `GAME:PgosWeaver` bucket — 567 exe `UPgos*` classes + pak module `PgosWeaver` (139, exe∩pak) +
`pgos_client.dll` + `pgos_res/pgos_config.ini`. This is the **crew / social / matchmaking frontend** (Tencent
PGOS), distinct from the raid gameplay and from the Nakama backend.
**Status:** characterized at the subsystem level. This is the **re-pgos pillar's** foundation (backend/self-host
priority). Builds on Slice 3 (matchmaking flow) + the network RE assessment (t17os auth, PGOS bypass).
**Method:** 100% read-only. SUBSYSTEM-MAP + census + network assessment + `pgos_config.ini` (read-only).

---

## 1. What PGOS is, and where it sits

**Tencent PGOS** is a proprietary managed BaaS (backend-as-a-service) for crew/social/matchmaking. In Marauders
it is the **frontend layer** the player interacts with before/around a raid: friends, crew, chat, announcements,
avatars, account service, and crew-based matchmaking launch. It is **not** the raid server (that is the AwsWs /
GameLift path, Slice 3) and **not** the progression backend (Nakama, Slice 2).

Topology (verified from `pgos_res/pgos_config.ini`, read-only):
- **WebSocket:** `wss://{lc}.ws.pgos.intlgame.{com}` (`{lc}` = locale, `{com}` = TLD)
- **HTTP:** `https://{lc}.client.pgos.intlgame.{com}`
- Own sockets + TLS stack (in `pgos_client.dll`), CEF web views for some UI.
- **Auth anchor (already traced, DISASM-EVIDENCE §6):** t17os launcher auth `FUN_1408ffad0` →
  `POST https://2-0-0.play.qa.t17os.t17service.com/auth/get-token` → stores `Currentt17osToken`. This is the
  launcher-level token that gates the PGOS/raid session.

## 2. The 567 exe `UPgos*` classes — subsystem families

The native PGOS frontend classes group into clear families (from SUBSYSTEM-MAP + census):

| Family | Example classes | Role |
|---|---|---|
| **Chat** | `UPgosChatManager`, `UPgosChatChannel`, `UPgosChatMessage`, `UPgosChatMessageWidget`, `UPgosChatPopoutView`, `UPgosChattingLibrary`, `UPgosChatUser` | In-game/lobby chat (channels, messages, popout) |
| **Contacts / friends** | `UPgosBaseContactsEntry`, `PgosFriendListEntry`, `PgosFriendsPanel` (pak BP) | Friends list, invites, block, Steam friends |
| **Announcements** | `UPgosAnnouncementHandler`, `UPgosAnnouncementMainView`, `UPgosAnnouncementInfo` | In-game announcement/news feed |
| **Avatar / profile** | `UPgosAvatarDescriptionWidget`, `UPgosAvatarImagePickerBase`, `UPgosAvatarImageSelectWidget` | Avatar selection/profile cosmetics |
| **Account / auth** | `UPgosAuthManager`, `UPgosAccountServiceDialog`, `UPgosAsyncAPIBase` | Account service, login/token flow |
| **Actions / registry** | `UPgosActionManager`, `UPgosActionRegistry`, `UPgosBlueprintFunctionLibrary` | UI action dispatch, BP-exposed helpers |
| **Menu / UI chrome** | `UPgosAbstractMenuItem`, `UPgosAlternativeListView`, `UPgosBadgeWrapperWidget`, `UPgosCircularMaskWidget`, `UPgosBindingObjectListView` | Menu items, list views, badges, overlay chrome |

The **pak module `PgosWeaver` (139 classes, all exe∩pak)** is the Blueprint/widget side of the same surface
(`PgosAccountServiceDialog`, `PgosChatMessageWidget`, `PgosAvatarImageSelectWidget`, …) — the visible UI bound
to the native managers. The census also shows the **friend/crew BP widgets** (`PgosFriendListEntry`,
`PgosFriendsPanel` with Chat/Invite/Profile/Ban/Steam/Recent buttons) — the social panel.

## 3. How this fits the whole-game picture + self-host

- **Slice 3** (matchmaking) showed crew launch goes through PGOS; **Slice 16** shows the *frontend* that drives
  it — the 567 `UPgos*` managers/widgets are the crew/social UI that sits in front of the PGOS service.
- **Self-host verdict (network assessment §10, confirmed):** Tencent PGOS is **proprietary closed** — there is
  no open-source server to run. The **Marauders-PvE mod already bypasses it**: it swaps `pgos_config.ini` →
  `127.0.0.1:1` and re-implements crews/matchmaking in Lua against a local replacement. So for self-hosting,
  PGOS is **replaced, not replicated**: the nakama-lite target (assessment §13–14) becomes the membership/chat
  source once PGOS is dead.
- **What a self-hosted build must keep:** the t17os auth token flow (`/auth/get-token`) is the launcher gate —
  a self-host would stub or replace it. The PGOS UI (567 classes) can be left dead (mod already does) or the
  chat/crew features re-pointed at the local backend.

## 4. Why this is "PARTIAL" and what completing it would mean

The bucket is PARTIAL because the **PGOS wire protocol itself is not reverse-engineered** (Tencent proprietary,
own TLS stack — network assessment §3.5: "bypass is the only sane path"). What *is* done: t17os auth traced,
PGOS endpoints + config characterized, the 567-class frontend family-mapped, and the bypass path documented.
Deep RE of the PGOS protocol is **not required** for the self-host goal (the mod bypasses it) — it would only
matter if you wanted the *original* PGOS overlay UI to work against a fake server, which the project does not.

## Open items (Slice 16)
- **t17os token → AwsWs URL linkage** — the last backend unknown (fu-wsurl): how `Currentt17osToken` feeds the
  AwsWs WebSocket URL assembly (DISASM-EVIDENCE §6 verdict: assembled at runtime from the token/MM response).
- **PGOS chat/crew wire protocol** — only if re-implementing the *original* PGOS UI (not needed for the mod's
  bypass; the mod uses its own Lua crew layer).
- **`pgos_client.dll` deep pass** — the native PGOS SDK (re-dlls workstream) — own TLS + CEF; characterizing it
  confirms the bypass surface but is not on the critical path for self-host.