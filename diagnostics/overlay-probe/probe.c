// Isolated diagnostic probe for the GBE emu steamclient64.dll (overlay root-cause hunt).
//
// Does exactly what the game's steam_api64 does, minus the game:
//   1. LoadLibraryA the emulator's steamclient64.dll
//   2. GetProcAddress("CreateInterface")
//   3. CreateInterface("SteamClient017")
//   4. ISteamClient::CreateSteamPipe()   (vtable slot 0)
//   5. ISteamClient::ConnectToGlobalUser() (vtable slot 2) -> emu does userLogIn + overlay SetupOverlay
//
// Every step is appended to C:\probetest\PROBE_OUT.txt (flushed as it goes), so a
// crash still leaves evidence of how far it got.
//
// Build (from repo root):
//   third-party/dl/crossbin/clang -O2 -o probe.exe diagnostics/overlay-probe/probe.c
// Run (same wine the game uses, same prefix):
//   WINEPREFIX=<prefix> "<proton>/files/bin/wine" 'C:\probetest\probe.exe'
#include <windows.h>
#include <stdio.h>

typedef void * (*CreateInterfaceFn)(const char *, int *);

static FILE *g_log;
static void say(const char *fmt, void *p, unsigned long err)
{
    fprintf(g_log, fmt, p, err);
    fflush(g_log);
}

int main(void)
{
    g_log = fopen("C:\\probetest\\PROBE_OUT.txt", "w");
    if (!g_log)
        g_log = fopen("PROBE_OUT.txt", "w");
    if (!g_log)
        return 1;

    fprintf(g_log, "probe start\n");
    fflush(g_log);

    // A/B: does wine call DllMain for a minimal toolchain-built DLL?
    HMODULE mini = LoadLibraryA("C:\\probetest\\mini.dll");
    fprintf(g_log, "mini LoadLibraryA -> %p\n", (void *)mini);
    if (mini) {
        int (*mp)(void) = (int (*)(void))GetProcAddress(mini, "mini_probe");
        fprintf(g_log, "mini GetProcAddress(mini_probe) -> %p call=%d\n", (void *)mp, mp ? mp() : -1);
    }
    fflush(g_log);

    // A/B: same DLL under a neutral name (is the "steamclient64.dll" name special-cased?)
    HMODULE rn = LoadLibraryA("C:\\probetest\\emu_renamed.dll");
    fprintf(g_log, "renamed LoadLibraryA -> %p\n", (void *)rn);
    if (rn) {
        CreateInterfaceFn rc = (CreateInterfaceFn)GetProcAddress(rn, "CreateInterface");
        int ver = 0;
        void *rs = rc ? rc("SteamClient017", &ver) : 0;
        fprintf(g_log, "renamed CI -> %p obj=%p", (void *)rc, rs);
        if (rs) fprintf(g_log, " vt0=%p vt1=%p vt2=%p", ((void **)rs)[0], ((void **)rs)[1], ((void **)rs)[2]);
        fprintf(g_log, "\n");
        fflush(g_log);
    }

    HMODULE h = LoadLibraryA("C:\\steamemu\\steamclient64.dll");
    say("step1 LoadLibraryA(steamclient64) -> %p err=%lu\n", (void *)h, 0);

    if (!h) { fclose(g_log); return 2; }

    CreateInterfaceFn ci = (CreateInterfaceFn)GetProcAddress(h, "CreateInterface");
    say("step2 GetProcAddress(CreateInterface) -> %p\n", (void *)ci, 0);

    if (!ci) { fclose(g_log); return 3; }

    int ver = 0;
    void *sc = ci("SteamClient017", &ver);
    say("step3 CreateInterface(SteamClient017) -> %p\n", sc, 0);

    if (!sc) { fclose(g_log); return 4; }

    // ISteamClient vtable (sdk/steam/isteamclient.h): 0=CreateSteamPipe, 1=BReleaseSteamPipe, 2=ConnectToGlobalUser
    // obj starts with the vptr; the vtable is the table the vptr points at (fix 14:2x — an
    // earlier probe revision called the vptr itself and faulted, masking a healthy emu).
    void *vptr = *(void **)sc;
    void **vt = (void **)vptr;
    fprintf(g_log, "vptr=%p vt0=%p vt1=%p vt2=%p\n", vptr, vt[0], vt[1], vt[2]);
    fflush(g_log);
    void *(*csp)(void *) = (void *(*)(void *))vt[0];
    void *(*ctgu)(void *, void *) = (void *(*)(void *, void *))vt[2];

    void *pipe = csp(sc);
    say("step4 CreateSteamPipe -> %p\n", pipe, 0);

    void *user = ctgu(sc, pipe);
    say("step5 ConnectToGlobalUser -> %p\n", user, 0);

    fprintf(g_log, "probe done\n");
    fclose(g_log);
    return 0;
}