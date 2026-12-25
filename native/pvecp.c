// Native control plane (docs/NATIVE-CONTROL-PLANE.md), concern 1: the hook-free bridge state +
// settings persistence. The loadlib door hands exports to the Lua VM as lua_CFunctions and UE4SS
// exports no lua_* symbols, so values can't cross the VM stack: the control plane talks through
// files instead. It owns config/control_plane.txt (the settings store, key=value lines) and mirrors
// it to bridge/cp_state.json for the Rust backend / launcher to read. main.lua's onTick calls
// pvecp_cp_tick() (zero args, returns 0); the beat is rate-limited inside, and the proof of life
// is bridge/cp_state.json + pvecp_native.log. Heavy logic stays Rust-side.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <windows.h>
#include <winhttp.h>

#include "pvecommon.h"

#define STORE_MAX (16 * 1024)
#define MAX_KEYS 32
#define BEAT_SECONDS 2
#define FRESH_EVERY_TICKS 15 /* rewrite the mirror even without a change, every ~30 s */

static char project[MAX_PATH];
static int haveProject = 0;
static long long ticks = 0;
static time_t lastBeat = 0;
static char lastStore[STORE_MAX];
static int haveLast = 0;

/* The real steam_api64.dll's pipe step does a search-skipping lookup of
 * "steamclient.dll" (wine trace: "Skipping file search" -> NULL -> "[S_API FAIL]
 * ... create pipe failed" -> the game's SteamAPI error dialog). That lookup only
 * sees modules the process ALREADY loaded, so preload the 64-bit emu under that
 * name (staged at C:\steamemu\steamclient.dll by the launcher) from a helper
 * thread at DLL load time — LoadLibrary inside DllMain itself is loader-unsafe.
 * This door is loadlib'd by UE4SS at mod init, before the game's Steam check. */
static int emuPreloadStarted = 0;
static DWORD WINAPI emu_preload_thread(LPVOID arg)
{
    (void)arg;
    LoadLibraryW(L"C:\\steamemu\\steamclient.dll");
    return 0;
}
BOOL WINAPI DllMain(HINSTANCE hinst, DWORD reason, LPVOID reserved)
{
    (void)hinst;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH && !emuPreloadStarted) {
        emuPreloadStarted = 1;
        CreateThread(NULL, 0, emu_preload_thread, NULL, 0, NULL);
    }
    return TRUE;
}

static struct {
    char k[64];
    char v[128];
} keys[MAX_KEYS];
static int nKeys = 0;

/* <project>\native\pvecp.dll -> <project>\ with a trailing backslash (pvecommon.h). */
static int resolve_project(void *fn)
{
    HMODULE m = NULL;
    if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           (LPCSTR)fn, &m) &&
        pve_project_dir(m, project, sizeof project)) {
        haveProject = 1;
        return 1;
    }
    return 0;
}

static void logline(const char *msg)
{
    FILE *f = fopen("pvecp_native.log", "a"); /* beside the game, as the spike did */
    if (f) {
        fprintf(f, "%s\n", msg);
        fclose(f);
    }
}

/* Read the store into buf (NUL-terminated); 0 on failure. First boot writes sane defaults so the
   settings surface is never empty. */
static int read_store(char *buf, size_t n)
{
    char path[MAX_PATH];
    snprintf(path, sizeof path, "%sconfig\\control_plane.txt", project);
    FILE *f = fopen(path, "rb");
    if (!f) {
        FILE *w = fopen(path, "wb");
        if (!w) return 0;
        fputs("# control-plane settings: key=value lines, # comments. Owned by native/pvecp.c;\n"
              "# the game-side mirror of this file is bridge/cp_state.json.\n"
              "BACKEND_URL=http://127.0.0.1:7350\n"
              "NAKAMA_PORT=7350\n"
              "PGOS_PORT=7352\n"
              "BOT_MASTER=1\n"
              "SAVE_ID=save-1\n"
              "HOST_API_KEY=\n"
              "CP_VERSION=1\n",
              w);
        fclose(w);
        f = fopen(path, "rb");
        if (!f) return 0;
    }
    size_t got = fread(buf, 1, n - 1, f);
    buf[got] = 0;
    fclose(f);
    return 1;
}

/* key=value lines into the fixed table; comments and blank lines skipped; long rows ignored. */
static void parse_store(const char *buf)
{
    const char *p = buf;
    nKeys = 0;
    while (*p && nKeys < MAX_KEYS) {
        const char *e = strchr(p, '\n');
        size_t len = e ? (size_t)(e - p) : strlen(p);
        while (len && (p[len - 1] == '\r' || p[len - 1] == ' ')) len--;
        if (len && p[0] != '#' && strchr(p, '=')) {
            const char *eq = memchr(p, '=', len);
            size_t kl = (size_t)(eq - p);
            const char *vs = eq + 1;
            size_t vl = len - kl - 1;
            if (kl < sizeof keys[nKeys].k && vl < sizeof keys[nKeys].v) {
                memcpy(keys[nKeys].k, p, kl);
                keys[nKeys].k[kl] = 0;
                memcpy(keys[nKeys].v, vs, vl);
                keys[nKeys].v[vl] = 0;
                nKeys++;
            }
        }
        if (!e) break;
        p = e + 1;
    }
}

static void jesc(FILE *f, const char *s)
{
    for (; *s; s++) {
        if (*s == '"' || *s == '\\') {
            fputc('\\', f);
            fputc(*s, f);
        } else if ((unsigned char)*s < 0x20) {
            fputc('?', f);
        } else {
            fputc(*s, f);
        }
    }
}

/* bridge/cp_state.json: timestamp + tick count + the settings echo, for Rust/launcher consumers. */
static void write_state(void)
{
    char path[MAX_PATH], tmp[64];
    time_t now = time(NULL);
    struct tm tmv;
    snprintf(path, sizeof path, "%sbridge\\cp_state.json", project);
    FILE *f = fopen(path, "wb");
    if (!f) return;
    localtime_s(&tmv, &now);
    strftime(tmp, sizeof tmp, "%Y-%m-%d %H:%M:%S", &tmv);
    fputs("{\"ts\":\"", f);
    jesc(f, tmp);
    fputs("\",\"ticks\":", f);
    fprintf(f, "%lld", ticks);
    fputs(",\"settings\":{", f);
    for (int i = 0; i < nKeys; i++) {
        if (i) fputs(",", f);
        fputs("\"", f);
        jesc(f, keys[i].k);
        fputs("\":\"", f);
        jesc(f, keys[i].v);
        fputc('"', f);
    }
    fputs("}}\n", f);
    fclose(f);
}

/* ANSI -> wide (host, path, headers); 0 on overflow. */
static int to_w(const char *s, wchar_t *out, size_t n)
{
    return MultiByteToWideChar(CP_ACP, 0, s, -1, out, (int)n) != 0;
}

/* Concern 2 (docs/NATIVE-CONTROL-PLANE.md): the raid-tally sender. main.lua writes a fresh
   bridge/raid_tally.json at raid close; a worker thread POSTs it once to the host's settle
   endpoint (<BACKEND_URL>/saves/<SAVE_ID>/settle, x-raid-ai-key when the store carries one)
   and renames it .sent. The tick thread only snapshots the store keys and hands off, so a
   dead host never blocks the game thread. Fail-open: a dead host or a bad key only logs. */
static char sBase[160], sSaveid[64], sKey[128];
static char body[8192];
static volatile LONG settleBusy = 0;

static DWORD WINAPI settle_worker(LPVOID unused)
{
    (void)unused;
    char tpath[MAX_PATH];
    snprintf(tpath, sizeof tpath, "%sbridge\\raid_tally.json", project);
    FILE *f = fopen(tpath, "rb");
    if (!f) { InterlockedExchange(&settleBusy, 0); return 0; }
    size_t blen = fread(body, 1, sizeof body - 1, f);
    body[blen] = 0;
    fclose(f);

    char spath[MAX_PATH];
    snprintf(spath, sizeof spath, "%s.sent", tpath);
    /* Windows rename() will not replace a file, so last raid's .sent has to go first: with it
       there the tally stayed put and the same raid was booked again every 30 s. */
    remove(spath);
    if (rename(tpath, spath) != 0) {
        logline("settle tally skipped (cannot mark it sent)");
        InterlockedExchange(&settleBusy, 0);
        return 0;
    }

    const char *base = sBase, *saveid = sSaveid, *key = sKey;
    if (!saveid[0]) {
        logline("settle tally skipped (SAVE_ID unset)");
        InterlockedExchange(&settleBusy, 0);
        return 0;
    }

    /* <scheme>://<host>[:port] — the rest of the URL is our fixed path. */
    char host[128];
    int port = 80;
    const char *p = strstr(base, "://");
    if (!p) {
        logline("settle tally failed (BACKEND_URL malformed)");
        InterlockedExchange(&settleBusy, 0);
        return 0;
    }
    p += 3;
    const char *e = strchr(p, '/');
    size_t hl = e ? (size_t)(e - p) : strlen(p);
    if (hl >= sizeof host) hl = sizeof host - 1;
    memcpy(host, p, hl);
    host[hl] = 0;
    char *colon = strrchr(host, ':');
    if (colon && colon != host) {
        *colon = 0;
        port = atoi(colon + 1);
        if (port <= 0 || port > 65535) port = 80;
    }
    char path[128];
    snprintf(path, sizeof path, "/saves/%s/settle", saveid);

    char hdr[256];
    if (key[0]) {
        snprintf(hdr, sizeof hdr,
                 "Content-Type: application/json\r\nx-raid-ai-key: %s\r\n"
                 "Content-Length: %zu\r\n\r\n",
                 key, blen);
    } else {
        snprintf(hdr, sizeof hdr, "Content-Type: application/json\r\nContent-Length: %zu\r\n\r\n", blen);
    }

    wchar_t wHost[128], wPath[128], wHdr[256];
    if (!to_w(host, wHost, 128) || !to_w(path, wPath, 128) || !to_w(hdr, wHdr, 256)) {
        logline("settle tally failed (wide-convert)");
        InterlockedExchange(&settleBusy, 0);
        return 0;
    }

    HINTERNET h = WinHttpOpen(NULL, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, NULL, NULL, 0);
    if (!h) {
        logline("settle tally failed (WinHttpOpen)");
        InterlockedExchange(&settleBusy, 0);
        return 0;
    }
    WinHttpSetTimeouts(h, 5000, 5000, 5000, 5000);
    HINTERNET c = WinHttpConnect(h, wHost, (INTERNET_PORT)port, 0);
    int ok = 0;
    DWORD status = 0;
    DWORD size = sizeof status;
    if (c) {
        HINTERNET r = WinHttpOpenRequest(c, L"POST", wPath, NULL, WINHTTP_NO_REFERER,
                                         WINHTTP_DEFAULT_ACCEPT_TYPES, 0);
        if (r) {
            if (WinHttpSendRequest(r, wHdr, -1, body, (DWORD)blen, (DWORD)blen, 0) &&
                WinHttpReceiveResponse(r, NULL)) {
                ok = 1;
                char msg[96];
                if (WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                                        WINHTTP_HEADER_NAME_BY_INDEX, &status, &size,
                                        WINHTTP_NO_HEADER_INDEX)) {
                    snprintf(msg, sizeof msg, "settle tally posted (status %lu)", (unsigned long)status);
                } else {
                    snprintf(msg, sizeof msg, "settle tally posted (status unread)");
                }
                logline(msg);
            }
            WinHttpCloseHandle(r);
        }
        WinHttpCloseHandle(c);
    }
    WinHttpCloseHandle(h);
    if (!ok) logline("settle tally post failed (host unreachable or request error)");
    InterlockedExchange(&settleBusy, 0);
    return 0;
}

/* Tick-side entry: cheap attribute check + store snapshot, then hand off at most one
   worker thread (the 30 s throttle and the busy flag keep it to one POST in flight). */
static void settle_talk(void)
{
    time_t now = time(NULL);
    static time_t lastTry = 0;
    if (lastTry && now - lastTry < 30) return;
    char tpath[MAX_PATH];
    snprintf(tpath, sizeof tpath, "%sbridge\\raid_tally.json", project);
    if (GetFileAttributesA(tpath) == INVALID_FILE_ATTRIBUTES) return;
    for (int i = 0; i < nKeys; i++) {
        if (!strcmp(keys[i].k, "BACKEND_URL")) snprintf(sBase, sizeof sBase, "%s", keys[i].v);
        else if (!strcmp(keys[i].k, "SAVE_ID")) snprintf(sSaveid, sizeof sSaveid, "%s", keys[i].v);
        else if (!strcmp(keys[i].k, "HOST_API_KEY")) snprintf(sKey, sizeof sKey, "%s", keys[i].v);
    }
    if (InterlockedCompareExchange(&settleBusy, 1, 0) != 0) return;
    lastTry = now;
    HANDLE th = CreateThread(NULL, 0, settle_worker, NULL, 0, NULL);
    if (!th) InterlockedExchange(&settleBusy, 0);
}

__declspec(dllexport) int pvecp_ping(void *L)
{
    (void)L;
    logline("pvecp_ping called");
    return 0;
}

/* Stores seeded before the SAVE_ID / HOST_API_KEY keys existed (concern 2) would skip the
   settle talk forever — read_store only seeds a missing file. Append the missing keys once,
   per session; the next beat re-reads the file with them present. */
static void ensure_keys(void)
{
    static int done = 0;
    if (done) return;
    int haveSave = 0, haveKey = 0;
    for (int i = 0; i < nKeys; i++) {
        if (!strcmp(keys[i].k, "SAVE_ID")) haveSave = 1;
        if (!strcmp(keys[i].k, "HOST_API_KEY")) haveKey = 1;
    }
    if (haveSave && haveKey) return;
    char path[MAX_PATH];
    snprintf(path, sizeof path, "%sconfig\\control_plane.txt", project);
    FILE *f = fopen(path, "a");
    if (!f) return;
    done = 1;
    if (!haveSave) fputs("SAVE_ID=save-1\n", f);
    if (!haveKey) fputs("HOST_API_KEY=\n", f);
    fclose(f);
    logline("control-plane store: added missing keys");
}

/* Zero-arg tick (main.lua onTick). Owns the settings store + the bridge-state mirror. */
__declspec(dllexport) int pvecp_cp_tick(void *L)
{
    (void)L;
    if (!haveProject && !resolve_project((void *)&pvecp_cp_tick)) return 0;

    char buf[STORE_MAX];
    if (!read_store(buf, sizeof buf)) return 0;
    parse_store(buf);
    ensure_keys();

    time_t now = time(NULL);
    if (lastBeat && now - lastBeat < BEAT_SECONDS) return 0;
    lastBeat = now;
    ticks++;

    int changed = !haveLast || strcmp(buf, lastStore) != 0;
    if (changed) {
        haveLast = 1;
        snprintf(lastStore, sizeof lastStore, "%s", buf);
        logline("settings store read, mirror written (changed)");
        write_state();
    } else if ((ticks % FRESH_EVERY_TICKS) == 0) {
        write_state();
    }
    settle_talk();
    return 0;
}