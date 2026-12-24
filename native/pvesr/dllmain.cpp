// PveSR increment 1.5: UE4SS native SR mod door + early device capture.
//
// The game (UE 4.26) creates its D3D11 device during RHI init, which can land
// BEFORE UE4SS dispatches on_unreal_init (proven 2026-12-24: the on_update hook
// install logged OK but never saw a D3D11CreateDevice call). So the capture hook
// goes in as early as the door allows: DllMain (if d3d11 is already mapped) or a
// loader notification that fires the instant d3d11.dll lands. Both D3D11CreateDevice
// and D3D11CreateDeviceAndSwapChain are hooked so either creation path is caught.
// Inline hooks live inside DXVK's d3d11.dll (system module), never the exe.
//
// Build: .github/workflows/pvesr.yml (CI MSVC against shipped d935b5b vintage).
#include <Mod/CppUserModBase.hpp>

#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>

#include <cstdarg>
#include <cstdio>
#include <cstring>

using namespace RC;

static FILE* g_log = nullptr;
static void plog(const char* fmt, ...) {
    if (!g_log) {
        g_log = fopen("/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pvesr.log", "a");
    }
    if (g_log) {
        va_list ap;
        va_start(ap, fmt);
        vfprintf(g_log, fmt, ap);
        va_end(ap);
        fflush(g_log);
    }
}

// ---------------------------------------------------------------------------
// GetProcAddress intercept (exe IAT slot for kernel32 GetProcAddress).
// PROVEN HOSTILE (crash_2026_12_23_23_48_27.dmp): kept gated-off forever, code
// retained only as a record of the bisection.
// ---------------------------------------------------------------------------
typedef FARPROC(WINAPI* PFN_GetProcAddress)(HMODULE, LPCSTR);
static PFN_GetProcAddress g_realGetProc = nullptr;

// ---------------------------------------------------------------------------
// Inline hooks on DXVK's d3d11 exports. 5-byte E9 jmp; trampoline = copied
// original bytes + E9 back. Gated behind bridge/pvesr_hook_on.txt.
// ---------------------------------------------------------------------------
static bool g_hook_done = false;
static bool g_hook_on = false;

typedef HRESULT(WINAPI* PFN_CD)(IDXGIAdapter*, D3D_DRIVER_TYPE, HMODULE, UINT,
                                const D3D_FEATURE_LEVEL*, UINT, UINT,
                                ID3D11Device**, ID3D11DeviceContext**, UINT);
typedef HRESULT(WINAPI* PFN_CDSC)(IDXGIAdapter*, D3D_DRIVER_TYPE, HMODULE, UINT,
                                  const D3D_FEATURE_LEVEL*, UINT, UINT,
                                  ID3D11Device**, ID3D11DeviceContext**,
                                  const DXGI_SWAP_CHAIN_DESC*, IDXGISwapChain**);

static void* g_tramp_cd = nullptr;
static void* g_tramp_cdsc = nullptr;

static HRESULT WINAPI detour_cd(
    IDXGIAdapter* a, D3D_DRIVER_TYPE t, HMODULE m, UINT f,
    const D3D_FEATURE_LEVEL* fl, UINT n, UINT rl,
    ID3D11Device** dev, ID3D11DeviceContext** ctx, UINT st) {
    auto orig = (PFN_CD)g_tramp_cd;
    HRESULT hr = orig ? orig(a, t, m, f, fl, n, rl, dev, ctx, st) : E_FAIL;
    plog("PVESR: D3D11CreateDevice hr=%08x dev=%p\n", (unsigned)hr, dev ? (void*)*dev : nullptr);
    return hr;
}

static HRESULT WINAPI detour_cdsc(
    IDXGIAdapter* a, D3D_DRIVER_TYPE t, HMODULE m, UINT f,
    const D3D_FEATURE_LEVEL* fl, UINT n, UINT rl,
    ID3D11Device** dev, ID3D11DeviceContext** ctx,
    const DXGI_SWAP_CHAIN_DESC* sc, IDXGISwapChain** swap) {
    auto orig = (PFN_CDSC)g_tramp_cdsc;
    HRESULT hr = orig ? orig(a, t, m, f, fl, n, rl, dev, ctx, sc, swap) : E_FAIL;
    plog("PVESR: D3D11CreateDeviceAndSwapChain hr=%08x dev=%p swap=%p\n", (unsigned)hr,
         dev ? (void*)*dev : nullptr, swap ? (void*)*swap : nullptr);
    return hr;
}

static bool install_inline_hook(void* target, void* detour, void** tramp_out) {
    unsigned char orig[5];
    memcpy(orig, target, 5);
    void* tramp = VirtualAlloc(nullptr, 64, MEM_COMMIT | MEM_RESERVE,
                               PAGE_EXECUTE_READWRITE);
    if (!tramp) return false;
    memcpy(tramp, orig, 5);
    long back = (long)((char*)target + 5 - ((char*)tramp + 10));
    ((unsigned char*)tramp)[5] = 0xE9;
    memcpy((char*)tramp + 6, &back, 4);
    DWORD old = 0;
    if (!VirtualProtect(target, 5, PAGE_READWRITE, &old)) return false;
    long rel = (long)((char*)detour - ((char*)target + 5));
    ((unsigned char*)target)[0] = 0xE9;
    memcpy((char*)target + 1, &rel, 4);
    VirtualProtect(target, 5, old, &old);
    *tramp_out = tramp;
    return true;
}

static bool install_hook_now() {
    if (g_hook_done) return true;
    HMODULE h = GetModuleHandleA("d3d11.dll");
    if (!h) return false;
    bool any = false;
    void* t1 = (void*)GetProcAddress(h, "D3D11CreateDevice");
    if (t1) {
        any |= install_inline_hook(t1, (void*)detour_cd, &g_tramp_cd);
        plog("PVESR: hook D3D11CreateDevice %s\n", g_tramp_cd ? "OK" : "FAILED");
    }
    void* t2 = (void*)GetProcAddress(h, "D3D11CreateDeviceAndSwapChain");
    if (t2) {
        any |= install_inline_hook(t2, (void*)detour_cdsc, &g_tramp_cdsc);
        plog("PVESR: hook D3D11CreateDeviceAndSwapChain %s\n", g_tramp_cdsc ? "OK" : "FAILED");
    }
    if (any) {
        g_hook_done = true;
        plog("PVESR: device-capture hooks live (d3d11 at %p)\n", (void*)h);
    }
    return any;
}

// Loader notification: fires the instant d3d11.dll lands, even before RHI init.
typedef LONG(NTAPI* PFN_LdrRegisterDllNotification)(
    ULONG, void (*)(ULONG, PVOID, void*), PVOID, void**);

static void NTAPI ldr_cb(ULONG, PVOID, void*) { install_hook_now(); }

static void register_early_hook() {
    HMODULE ntdll = GetModuleHandleA("ntdll.dll");
    if (!ntdll) return;
    auto reg = (PFN_LdrRegisterDllNotification)GetProcAddress(ntdll, "LdrRegisterDllNotification");
    if (reg) {
        void* cookie = nullptr;
        reg(0, ldr_cb, nullptr, &cookie);
        plog("PVESR: loader notification registered (early d3d11 hook)\n");
    }
}

// ---------------------------------------------------------------------------
// UE4SS native mod door (same shape the live cppmod-spike shipped through).
// ---------------------------------------------------------------------------
class PveSR : public CppUserModBase {
public:
    PveSR() : CppUserModBase() {
        ModName = STR("PveSR");
        ModVersion = STR("0.2");
        ModDescription = STR("FSR super-resolution layer (increment 1.5: early device capture)");
    }

    auto on_unreal_init() -> void override {
        plog("PVESR: mod door alive (on_unreal_init)\n");
    }

    // Fallback: if the door and the loader notification both missed d3d11, catch it per frame.
    auto on_update() -> void override {
        if (g_hook_done || !g_hook_on) return;
        install_hook_now();
    }
};

#define PVE_SR_API __declspec(dllexport)
extern "C" {
PVE_SR_API CppUserModBase* start_mod() { return new PveSR(); }
PVE_SR_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}

BOOL WINAPI DllMain(HMODULE h, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(h);
        g_realGetProc = (PFN_GetProcAddress)GetProcAddress(
            GetModuleHandleA("kernel32.dll"), "GetProcAddress");
        plog("PVESR: dll attached; real GetProcAddress=%p\n", (void*)g_realGetProc);
        bool hook_on = false;
        if (FILE* f = fopen("/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pvesr_hook_on.txt", "r")) {
            hook_on = true;
            fclose(f);
        }
        g_hook_on = hook_on;
        if (hook_on) {
            // Earliest possible: if d3d11 is already mapped, hook right here.
            if (!install_hook_now()) register_early_hook();
        } else {
            plog("PVESR: hook gated off\n");
        }
    }
    return TRUE;
}