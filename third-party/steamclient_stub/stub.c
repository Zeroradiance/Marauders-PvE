// steamclient64.dll forwarding stub — ROOT-CAUSE FIX for the dead GBE overlay.
//
// Root cause (proven 2026-12-24 with diagnostics/overlay-probe/): this wine build
// special-cases the module NAME "steamclient64.dll". When that name is loaded it
// pulls in wine's builtin lsteamclient.dll and maps the native PE without ever
// calling its entry point — so DllMain and all C++ static initializers never run,
// the mingw CRT stays uninitialized (every fopen/ofstream inside silently fails),
// and CreateInterface hands back garbage. The SAME DLL loaded under a neutral name
// (e.g. emu_real.dll) initializes fully: DllMain runs, ctors run, CreateInterface
// returns a valid ISteamClient.
//
// The game's steam_api64 loads the emu by the special name, so the file at that
// name must be this tiny stub: its exports DO work under the special handling
// (export resolution + calls are fine; only DllMain/ctors are skipped). The stub
// loads the real emulator under a neutral name and forwards CreateInterface —
// the factory the whole steam_api64 flow goes through. From there CreateSteamPipe /
// ConnectToGlobalUser drive the emu's userLogIn + overlay SetupOverlay as on
// real Windows, and SHIFT+TAB presents the GBE experimental overlay.
//
// Build (from repo root):
//   third-party/dl/crossbin/clang -O2 -shared -o third-party/steamclient_stub/steamclient64.dll \
//       third-party/steamclient_stub/stub.c
#include <windows.h>
#include <stdio.h>

#define REAL_EMU L"C:\\steamemu\\emu_real.dll"

typedef void *(*CreateInterfaceFn)(const char *, int *);

static CreateInterfaceFn g_real_ci = 0;
static HMODULE g_real = 0;

static void ensure_real(void)
{
    if (g_real)
        return;
    g_real = LoadLibraryW(REAL_EMU);
    if (g_real)
        g_real_ci = (CreateInterfaceFn)GetProcAddress(g_real, "CreateInterface");
    // diag (2026-12-24 root-cause hunt): log what the stub actually resolved
    FILE *f = fopen("C:\\probetest\\STUB_OUT.txt", "a");
    if (f) { fprintf(f, "stub real=%p ci=%p\n", (void *)g_real, (void *)g_real_ci); fclose(f); }
}

__declspec(dllexport) void *CreateInterface(const char *name, int *version)
{
    ensure_real();
    return g_real_ci ? g_real_ci(name, version) : 0;
}

BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, LPVOID reserved)
{
    (void)h; (void)reason; (void)reserved;
    return TRUE;
}