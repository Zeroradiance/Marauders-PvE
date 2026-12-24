// cross-compile smoke test: prove clang (linux host) can build a Windows DLL
// against the downloaded mingw target files, no wine, no sudo.
__declspec(dllexport) int pve_add(int a, int b) { return a + b; }