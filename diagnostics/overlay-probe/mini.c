// Minimal mingw/lld DLL to test whether wine calls DllMain at all for
// toolchain-built DLLs (independent of the big GBE emu PE).
// Build: third-party/dl/crossbin/clang -O2 -shared -o mini.dll diagnostics/overlay-probe/mini.c
#include <windows.h>

BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, LPVOID reserved)
{
    (void)h; (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        HANDLE f = CreateFileW(L"C:\\probetest\\MINI_MARKER.txt", GENERIC_WRITE, 0,
                               NULL, CREATE_ALWAYS, 0, NULL);
        if (f != INVALID_HANDLE_VALUE) {
            const char m[] = "mini dllmain ran\n";
            DWORD w = 0;
            WriteFile(f, m, sizeof(m) - 1, &w, NULL);
            CloseHandle(f);
        }
    }
    return TRUE;
}

__declspec(dllexport) int mini_probe(void)
{
    return 42;
}