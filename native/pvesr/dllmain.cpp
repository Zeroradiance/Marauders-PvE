// PveSR increment 1: UE4SS native SR mod door + capture the game's DX11 device.
//
// The game (UE 4.26) loads d3d11.dll dynamically and resolves D3D11CreateDevice via
// GetProcAddress, so the capture point is the exe's IAT slot for GetProcAddress —
// the same IAT-door class pvenet.dll uses live (Denuvo-tolerated when done from a
// loader-loaded DLL). On capture we log the device pointer; increment 2 hooks the
// swapchain off the device and runs the FSR pass (Luma patch spec).
//
// Build: native/build.sh pvesr (portable llvm-mingw; msvcrt CRT to match UE4SS.dll).
#include <Mod/CppUserModBase.hpp>

#include <windows.h>
#include <d3d11.h>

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
// ---------------------------------------------------------------------------
typedef FARPROC(WINAPI* PFN_GetProcAddress)(HMODULE, LPCSTR);
static PFN_GetProcAddress g_realGetProc = nullptr;

typedef HRESULT(WINAPI* PFN_D3D11CreateDevice)(
    IDXGIAdapter*, D3D_DRIVER_TYPE, HMODULE, UINT,
    const D3D_FEATURE_LEVEL*, UINT, UINT,
    ID3D11Device**, ID3D11DeviceContext**, UINT);
static PFN_D3D11CreateDevice g_realCreateDevice = nullptr;

static HRESULT WINAPI myCreateDevice(
    IDXGIAdapter* a, D3D_DRIVER_TYPE t, HMODULE m, UINT f,
    const D3D_FEATURE_LEVEL* fl, UINT n, UINT rl,
    ID3D11Device** dev, ID3D11DeviceContext** ctx, UINT st) {
    if (!g_realCreateDevice && g_realGetProc) {
        g_realCreateDevice = (PFN_D3D11CreateDevice)g_realGetProc(
            GetModuleHandleA("d3d11.dll"), "D3D11CreateDevice");
    }
    HRESULT hr = g_realCreateDevice
                   ? g_realCreateDevice(a, t, m, f, fl, n, rl, dev, ctx, st)
                   : E_FAIL;
    plog("PVESR: D3D11CreateDevice hr=%08x dev=%p\n", (unsigned)hr, dev ? (void*)*dev : nullptr);
    return hr;
}

static FARPROC WINAPI gpa_hook(HMODULE h, LPCSTR name) {
    if (name) {
        if (_stricmp(name, "D3D11CreateDevice") == 0 ||
            _stricmp(name, "D3D11CreateDeviceAndSwapChain") == 0) {
            plog("PVESR: GetProcAddress(%s) -> intercepted\n", name);
            return (FARPROC)myCreateDevice;
        }
    }
    return g_realGetProc ? g_realGetProc(h, name) : nullptr;
}

// Patch the exe's IAT slot for GetProcAddress. Only the exact name match; no
// ordinal slots touched (pvenet rule: ordinal-patching by loader numbers crashed).
static bool patch_iat_getproc(HMODULE exe) {
    auto* dos = (const IMAGE_DOS_HEADER*)exe;
    if (dos->e_magic != IMAGE_DOS_SIGNATURE) return false;
    auto* nt = (const IMAGE_NT_HEADERS*)((const char*)exe + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE) return false;
    auto& dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress) return false;
    const char* base = (const char*)exe;
    auto* desc = (const IMAGE_IMPORT_DESCRIPTOR*)(base + dir.VirtualAddress);
    for (; desc->Name; ++desc) {
        const char* dll = base + desc->Name;
        if (_stricmp(dll, "kernel32.dll") != 0 && _stricmp(dll, "KernelBase.dll") != 0) {
            continue;
        }
        DWORD oname = desc->OriginalFirstThunk ? desc->OriginalFirstThunk : desc->FirstThunk;
        auto* thunk = (const IMAGE_THUNK_DATA*)(base + oname);
        auto* iat = (IMAGE_THUNK_DATA*)(base + desc->FirstThunk);
        for (; thunk->u1.AddressOfData; ++thunk, ++iat) {
            if (thunk->u1.Ordinal & IMAGE_ORDINAL_FLAG64) continue;
            auto* byname = (const IMAGE_IMPORT_BY_NAME*)(base + thunk->u1.AddressOfData);
            if (strcmp(byname->Name, "GetProcAddress") != 0) continue;
            DWORD old = 0;
            if (!VirtualProtect(iat, sizeof(void*), PAGE_READWRITE, &old)) return false;
            *(void**)iat = (void*)gpa_hook;
            VirtualProtect(iat, sizeof(void*), old, &old);
            plog("PVESR: IAT slot for GetProcAddress patched in %s\n", dll);
            return true;
        }
    }
    return false;
}

// ---------------------------------------------------------------------------
// UE4SS native mod door (same shape the live cppmod-spike shipped through).
// ---------------------------------------------------------------------------
class PveSR : public CppUserModBase {
public:
    PveSR() : CppUserModBase() {
        ModName = STR("PveSR");
        ModVersion = STR("0.1");
        ModDescription = STR("FSR super-resolution layer (increment 1: device capture)");
    }

    auto on_unreal_init() -> void override {
        plog("PVESR: mod door alive (on_unreal_init)\n");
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
        // IAT patching crashed a boot (crash_2026_12_23_23_48_27.dmp); gated behind a
        // bridge file so the door can be A/B'd without rebuilds. Off = mod loads, no hook.
        bool iat_on = false;
        if (FILE* f = fopen("/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pvesr_iat_on.txt", "r")) {
            iat_on = true;
            fclose(f);
        }
        if (iat_on && g_realGetProc) {
            bool ok = patch_iat_getproc(GetModuleHandleA(nullptr));
            plog("PVESR: IAT patch %s\n", ok ? "OK" : "FAILED");
        } else {
            plog("PVESR: IAT patch gated off\n");
        }
    }
    return TRUE;
}