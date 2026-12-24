/*
 * steamproxy — thin stand-in that sits where the real steam_api64.dll loads.
 *
 * The real steam_api64.dll works offline against the GBE emulator for everything
 * EXCEPT one race: its pipe step calls LoadLibrary("steamclient.dll"), and wine's
 * search-skipping lookup only sees modules already loaded in the process, so it
 * gets NULL -> "[S_API FAIL] ... create pipe failed" + the game's error box. The
 * full-replacement steamshim died a different death instead (the exe's login gate
 * rejects the faked story; runs 25-26). This proxy attacks the race:
 *
 *  1. the exe's import loads THIS dll as steam_api64.dll; its DllMain runs at
 *     process attach, before the exe's protected startup calls SteamAPI_Init;
 *  2. DllMain loads the emulator's client under the exact name the pipe step
 *     looks for (C:\steamemu\steamclient.dll, staged by the launcher);
 *  3. DllMain loads the REAL steam_api64.dll (launcher stages it as
 *     C:\steamemu\steamreal.dll) and resolves every export the exe/pvenet
 *     GetProc; each export is a trampoline forwarding to the real one.
 *
 * The pipe step's LoadLibrary then finds our already-loaded module, the pipe
 * connects to the emulator, and the real DLL completes the whole Steam story —
 * no Steam client anywhere, the game's own DLL does all the work.
 *
 * Build: native/build.sh steamproxy (llvm-mingw on this PC).
 */

#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <windows.h>

#define EXPORT __attribute__((dllexport))

typedef uint32_t HSteamUser;
typedef uint32_t HSteamPipe;

static HMODULE g_real = 0;
static HMODULE g_preload = 0;

static void blog(const char *fmt, ...)
{
    FILE *f = fopen("C:\\steamproxy.log", "a");
    if (!f) return;
    va_list ap;
    va_start(ap, fmt);
    vfprintf(f, fmt, ap);
    va_end(ap);
    fclose(f);
}

#define RES(x) ((void *)GetProcAddress(g_real, x))

/* resolved real-DLL entry points; NULL when the real dll or an export is missing */
static void *(*r_CreateInterface)(const char *, int *) = 0;
static int (*r_Init)(void) = 0;
static int (*r_InitSafe)(void) = 0;
static void (*r_Shutdown)(void) = 0;
static int (*r_RegisterCallback)(void *, int) = 0;
static void (*r_UnregisterCallback)(int) = 0;
static void (*r_RunCallbacks)(void) = 0;
static HSteamUser (*r_GetHSteamUser)(void) = 0;
static HSteamPipe (*r_GetHSteamPipe)(void) = 0;
static int (*r_RestartApp)(uint32_t) = 0;
static int (*r_IsSteamRunning)(void) = 0;
static int (*r_RegisterCallResult)(void *, void *) = 0;
static int (*r_UnregisterCallResult)(void *, void *) = 0;
static void *(*r_ContextInit)(void *) = 0;
static void *(*r_FindOrCreateUserInterface)(HSteamPipe, const char *) = 0;
static HSteamUser (*r_pGetHSteamUser)(void) = 0;
static HSteamPipe (*r_pGetHSteamPipe)(void) = 0;

static void load_all(void)
{
    g_real = LoadLibraryW(L"C:\\steamemu\\steamreal.dll");
    if (!g_real) {
        blog("steamproxy: FAILED to load C:\\steamemu\\steamreal.dll\n");
        return;
    }
    r_CreateInterface = RES("SteamInternal_CreateInterface") ? RES("SteamInternal_CreateInterface") : RES("CreateInterface");
    if (!r_CreateInterface) r_CreateInterface = RES("CreateInterface");
    r_Init = RES("SteamAPI_Init");
    r_InitSafe = RES("SteamAPI_InitSafe");
    r_Shutdown = RES("SteamAPI_Shutdown");
    r_RegisterCallback = RES("SteamAPI_RegisterCallback");
    r_UnregisterCallback = RES("SteamAPI_UnregisterCallback");
    r_RunCallbacks = RES("SteamAPI_RunCallbacks");
    r_GetHSteamUser = RES("SteamAPI_GetHSteamUser");
    r_GetHSteamPipe = RES("SteamAPI_GetHSteamPipe");
    r_RestartApp = RES("SteamAPI_RestartAppIfNecessary");
    r_IsSteamRunning = RES("SteamAPI_IsSteamRunning");
    r_RegisterCallResult = RES("SteamAPI_RegisterCallResult");
    r_UnregisterCallResult = RES("SteamAPI_UnregisterCallResult");
    r_ContextInit = RES("SteamInternal_ContextInit");
    r_FindOrCreateUserInterface = RES("SteamInternal_FindOrCreateUserInterface");
    r_pGetHSteamUser = RES("GetHSteamUser");
    r_pGetHSteamPipe = RES("GetHSteamPipe");
    blog("steamproxy: real dll loaded, exports resolved\n");
}

BOOL WINAPI DllMain(HINSTANCE hinst, DWORD reason, LPVOID reserved)
{
    (void)hinst;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        /* win the race BEFORE the exe's SteamAPI_Init: a module named
         * steamclient.dll must be in the process when the real dll's pipe
         * step does its search-skipping LoadLibrary. */
        g_preload = LoadLibraryW(L"C:\\steamemu\\steamclient.dll");
        if (!g_preload) g_preload = LoadLibraryW(L"C:\\steamemu\\steamclient64.dll");
        blog("steamproxy: preload steamclient.dll -> %p\n", (void *)g_preload);
        load_all();
    }
    return TRUE;
}

EXPORT void *CreateInterface(const char *name, int *ok)
{
    if (!r_CreateInterface) { if (ok) *ok = 0; return 0; }
    return r_CreateInterface(name, ok);
}
EXPORT int SteamAPI_Init(void) { return r_Init ? r_Init() : 0; }
EXPORT int SteamAPI_InitSafe(void) { return r_InitSafe ? r_InitSafe() : 0; }
EXPORT void SteamAPI_Shutdown(void) { if (r_Shutdown) r_Shutdown(); }
EXPORT int SteamAPI_RegisterCallback(void *cb, int slot) { return r_RegisterCallback ? r_RegisterCallback(cb, slot) : 0; }
EXPORT void SteamAPI_UnregisterCallback(int handle) { if (r_UnregisterCallback) r_UnregisterCallback(handle); }
EXPORT void SteamAPI_RunCallbacks(void) { if (r_RunCallbacks) r_RunCallbacks(); }
EXPORT HSteamUser SteamAPI_GetHSteamUser(void) { return r_GetHSteamUser ? r_GetHSteamUser() : 0; }
EXPORT HSteamPipe SteamAPI_GetHSteamPipe(void) { return r_GetHSteamPipe ? r_GetHSteamPipe() : 0; }
EXPORT int SteamAPI_RestartAppIfNecessary(uint32_t app_id) { return r_RestartApp ? r_RestartApp(app_id) : 0; }
EXPORT int SteamAPI_IsSteamRunning(void) { return r_IsSteamRunning ? r_IsSteamRunning() : 0; }
EXPORT int SteamAPI_RegisterCallResult(void *cb, void *call) { return r_RegisterCallResult ? r_RegisterCallResult(cb, call) : 0; }
EXPORT int SteamAPI_UnregisterCallResult(void *handle, void *call) { return r_UnregisterCallResult ? r_UnregisterCallResult(handle, call) : 0; }
EXPORT void *SteamInternal_ContextInit(void *ctx) { return r_ContextInit ? r_ContextInit(ctx) : 0; }
EXPORT void *SteamInternal_FindOrCreateUserInterface(HSteamPipe pipe, const char *v)
{
    return r_FindOrCreateUserInterface ? r_FindOrCreateUserInterface(pipe, v) : 0;
}
EXPORT HSteamUser GetHSteamUser(void) { return r_pGetHSteamUser ? r_pGetHSteamUser() : 0; }
EXPORT HSteamPipe GetHSteamPipe(void) { return r_pGetHSteamPipe ? r_pGetHSteamPipe() : 0; }