// Native control-plane spike (docs/NATIVE-CONTROL-PLANE.md): hello-world on the
// package.loadlib door pvepatch/pvenet already use. package.loadlib hands the export
// straight to the Lua VM as a C function, so it must follow the lua_CFunction shape:
// takes lua_State*, pushes its own return values, returns how many it pushed. UE4SS
// statically links Lua and exports no lua_* symbols, so a number can't be pushed back;
// the proof of the call lives in pvecp_native.log. Heavy logic lives Rust-side.
#include <stdio.h>

__declspec(dllexport) int pvecp_ping(void* L)
{
    (void)L;
    FILE* f = fopen("pvecp_native.log", "a");
    if (f) { fprintf(f, "pvecp_ping called\n"); fclose(f); }
    return 0;
}