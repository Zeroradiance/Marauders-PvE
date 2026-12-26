// 76561190000000000 is a made-up Steam ID. Put your own in config/steam_id.txt (never uploaded); for the server, set MARAUDERS_HOST_STEAM_ID to it.
/*
 * steamshim — own steam_api64.dll replacement for offline Marauders-PvE.
 *
 * Route (user decision 2026-12-22, option 1): the game lights its own chrome;
 * the Steam side of the social hybrid gate is faked here so the exe's login
 * manager gets a complete, immediate Steam story offline instead of waiting on
 * a friends graph that cannot exist without a real Steam connection.
 *
 * Export surface = the exact names the exe references (exe-re-specs §3o /
 * full-decomp census):
 *   SteamInternal_ContextInit, SteamInternal_FindOrCreateUserInterface,
 *   SteamAPI_Init, SteamAPI_InitSafe, SteamAPI_Shutdown,
 *   SteamAPI_RegisterCallback, SteamAPI_UnregisterCallback,
 *   SteamAPI_RunCallbacks, SteamAPI_GetHSteamUser, SteamAPI_GetHSteamPipe,
 *   SteamAPI_RestartAppIfNecessary, SteamAPI_IsSteamRunning
 * and the versioned interfaces the exe asks for by name:
 *   SteamUser020, SteamFriends017, SteamUtils009, SteamNetworking006,
 *   SteamMatchMaking009, SteamMatchMakingServers002.
 *
 * Vtable slot order is best-effort from the public Steamworks header order;
 * every un-overridden slot returns 0/empty so a missed method degrades to
 * "no data" instead of a crash. Slots proven by live playtest get fixed in
 * place (crash call-site -> exe decomp offset -> SLOT constant below).
 *
 * Build: x86_64-w64-mingw32-gcc -shared -O2 -DSHIM_STEAM_ID=$(cat ../config/steam_id.txt)ULL \
 *        -o steam_api64.dll steamshim.c
 * Swap-in: launcher copies this over Binaries/Win64/steam_api64.dll for the
 * offline run (backup kept), same pattern as the pgos_config.ini rewrite.
 */

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define EXPORT __attribute__((dllexport))

typedef uint64_t CSteamID;
typedef int HSteamPipe;
typedef int HSteamUser;

/* The user's Steam id, matching the PGOS auth handshake (76561190000000000). */
#ifndef SHIM_STEAM_ID
#define SHIM_STEAM_ID 76561190000000000ULL
#endif

/* ------------------------------------------------------------------ */
/* generic responder: every slot we do not model returns 0/empty      */
/* ------------------------------------------------------------------ */

static uint64_t shim_null(void) { return 0; }
static bool shim_false(void) { return 0; }
static bool shim_true(void) { return 1; }

/* GetSteamID(out CSteamID): write the id, return self-pointer-ish true. */
static void shim_user_get_steam_id(void *self, void *out) {
    (void)self;
    if (out) *(uint64_t *)out = SHIM_STEAM_ID;
}

static HSteamUser shim_user_get_hsteam_user(void *self) { (void)self; return 1; }

/* GetFriendCount(int flags) -> 0 friends (offline truth until the Rust
 * backend friends RPCs land behind this shim). */
static int shim_friends_get_friend_count(void *self, int flags) {
    (void)self; (void)flags; return 0;
}

/* ------------------------------------------------------------------ */
/* vtables                                                            */
/* ------------------------------------------------------------------ */

#define VT(n) static void *vt_##n[]

/* SteamUser020 — public header order: GetHSteamUser, BLoggedOn, GetSteamID,
 * BInit?..; GetAuthSessionTicket sits deeper. Slots unproven: playtest fixes. */
VT(user) = {
    [0] = (void *)shim_user_get_hsteam_user, /* GetHSteamUser */
    [1] = (void *)shim_true,                 /* BLoggedOn */
    [2] = (void *)shim_user_get_steam_id,    /* GetSteamID */
};

/* SteamFriends017 — GetFriendCount first in public order. */
VT(friends) = {
    [0] = (void *)shim_friends_get_friend_count, /* GetFriendCount */
};

/* The remaining interfaces: all-null responders for now. */
VT(utils) = { [0] = (void *)shim_null };
VT(net) = { [0] = (void *)shim_null };
VT(mm) = { [0] = (void *)shim_null };
VT(mmservers) = { [0] = (void *)shim_null };
/* pvenet.dll (our IAT hook) CreateInterfaces these at boot (run19 dialog:
 * "Unable to create interface ISteamApps/ISteamUser/ISteamClient"). */
VT(apps) = { [0] = (void *)shim_null };
VT(client) = { [0] = (void *)shim_null };

#define VT_SIZE(a) (sizeof(a) / sizeof((a)[0]))

/* Pad every vtable to 64 slots of shim_null so stray calls land safely. */
#define PADDED(name, real)                                                   \
    static void *vt_##name##_full[64];                                       \
    static void *get_##name(void) {                                          \
        static int done = 0;                                                 \
        if (!done) {                                                         \
            for (int i = 0; i < 64; i++) vt_##name##_full[i] = (void *)shim_null; \
            for (int i = 0; i < (int)VT_SIZE(real); i++)                     \
                vt_##name##_full[i] = real[i];                               \
            done = 1;                                                        \
        }                                                                    \
        return vt_##name##_full;                                             \
    }

PADDED(user, vt_user)
PADDED(friends, vt_friends)
PADDED(utils, vt_utils)
PADDED(net, vt_net)
PADDED(mm, vt_mm)
PADDED(mmservers, vt_mmservers)
PADDED(apps, vt_apps)
PADDED(client, vt_client)

/* ------------------------------------------------------------------ */
/* exports                                                            */
/* ------------------------------------------------------------------ */

/* Prefix dispatch: the real steam_api64 CreateInterface accepts any version
 * suffix (SteamUser017, SteamFriends015, ...). Longest prefix first. */
static void *shim_dispatch(const char *version) {
    if (!version) return get_utils();
    if (!strncmp(version, "SteamMatchMakingServers", 22)) return get_mmservers();
    if (!strncmp(version, "SteamMatchMaking", 16)) return get_mm();
    if (!strncmp(version, "SteamFriends", 12)) return get_friends();
    if (!strncmp(version, "SteamUser", 9)) return get_user();
    if (!strncmp(version, "SteamUtils", 10)) return get_utils();
    if (!strncmp(version, "SteamNetworking", 15)) return get_net();
    if (!strncmp(version, "SteamApps", 9)) return get_apps();
    if (!strncmp(version, "SteamClient", 11)) return get_client();
    return NULL;
}

EXPORT void *SteamInternal_FindOrCreateUserInterface(HSteamPipe pipe, const char *version) {
    (void)pipe;
    void *p = shim_dispatch(version);
    return p ? p : get_utils();
}

/* The real steam_api64.dll exports CreateInterface; pvenet.dll GetProcs it
 * and pops "Unable to find procedure CreateInterface" when missing (run19). */
EXPORT void *CreateInterface(const char *name, int *ok) {
    void *p = shim_dispatch(name);
    if (ok) *ok = p ? 1 : 0;
    return p;
}

/* The exe hammers ContextInit (88 refs) and derefs the return:
 * `p = SteamInternal_ContextInit(&funcs); if (*p == 0) SteamAPI_Init();`
 * (FUN_1408fef50). So it must return a POINTER to a zeroed context, not an
 * int — returning 1 made the exe deref 0x1 (handled SEH in run15 log). */
/* run25 fatal box "Unable to initialize SteamAPI": the exe does
 * p = ContextInit(&table); if (*p == 0) { if (!SteamAPI_Init()) fatal box; }
 * The real dll returns a NONZERO ctx so the exe skips Init entirely. Mirror
 * that: ctx[0] != 0, and fill the passed table with the null responder so any
 * table call degrades to "no data" instead of jumping to 0. */
static uint64_t g_ctx[8] = { 1 };

EXPORT void *SteamInternal_ContextInit(void *ctx) {
    if (ctx) {
        void **tbl = (void **)ctx;
        for (int i = 0; i < 64; i++) tbl[i] = (void *)shim_null;
    }
    return (void *)g_ctx;
}

/* Debug sink: which callback IDs the exe registers in the live flow. Under
 * wine, C:\steamshim.log lands in the prefix's drive_c. */
static void shim_log(const char *fmt, ...) {
    FILE *f = fopen("C:\\steamshim.log", "a");
    if (!f) return;
    va_list ap;
    va_start(ap, fmt);
    vfprintf(f, fmt, ap);
    va_end(ap);
    fclose(f);
}

/* Init must FAIL offline like the real dll does without a Steam client:
 * run20 playtest — returning 1 sent the exe down the "Steam is running"
 * path, which then waits forever on Steam callbacks that never arrive and
 * the game never creates a window. The real no-Steam path boots to the
 * lobby (run17, proven). The friends-side chrome comes later via the
 * PGOS lane / callback firing, not by lying about Steam up-front. */
EXPORT int SteamAPI_Init(void) { return 0; }
EXPORT int SteamAPI_InitSafe(void) { return 0; }
EXPORT void SteamAPI_Shutdown(void) {}
EXPORT int SteamAPI_RegisterCallback(void *cb, int slot) {
    shim_log("register cb=%p id=%d\n", cb, slot);
    (void)cb;
    return 1;
}
EXPORT void SteamAPI_UnregisterCallback(int handle) { (void)handle; }
EXPORT void SteamAPI_RunCallbacks(void) {}
EXPORT HSteamUser SteamAPI_GetHSteamUser(void) { return 1; }
EXPORT HSteamPipe SteamAPI_GetHSteamPipe(void) { return 1; }
EXPORT int SteamAPI_RestartAppIfNecessary(uint32_t app_id) { (void)app_id; return 0; }
EXPORT int SteamAPI_IsSteamRunning(void) { return 0; }

/* Legacy call-result pair: the exe GetProcs these and shows an
 * "Unable to find procedure SteamAPI_RegisterCallResult" error box when the
 * shim does not export them (run18, 2026-12-22). Return 1 = "registered". */
EXPORT int SteamAPI_RegisterCallResult(void *cb, void *call) {
    shim_log("register callresult cb=%p call=%p\n", cb, call);
    (void)cb;
    (void)call;
    return 1;
}
EXPORT int SteamAPI_UnregisterCallResult(void *handle, void *call) {
    (void)handle;
    (void)call;
    return 1;
}

/* Unprefixed getters: the real steam_api64.dll exports both forms; cheap to
 * carry so a GetProc on either spelling succeeds. */
EXPORT HSteamUser GetHSteamUser(void) { return 1; }
EXPORT HSteamPipe GetHSteamPipe(void) { return 1; }