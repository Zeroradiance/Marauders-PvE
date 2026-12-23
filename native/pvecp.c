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

__declspec(dllexport) int pvecp_ping(void *L)
{
    (void)L;
    logline("pvecp_ping called");
    return 0;
}

/* Zero-arg tick (main.lua onTick). Owns the settings store + the bridge-state mirror. */
__declspec(dllexport) int pvecp_cp_tick(void *L)
{
    (void)L;
    if (!haveProject && !resolve_project((void *)&pvecp_cp_tick)) return 0;

    char buf[STORE_MAX];
    if (!read_store(buf, sizeof buf)) return 0;
    parse_store(buf);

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
    return 0;
}