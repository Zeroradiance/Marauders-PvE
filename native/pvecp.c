// Native control-plane spike (docs/NATIVE-CONTROL-PLANE.md): hello-world on the
// package.loadlib door pvepatch/pvenet already use. Heavy logic lives on the Rust
// side; this proves the door — load + call + log — before concerns move across.
#include <stdio.h>

__declspec(dllexport) int pvecp_ping(void)
{
    FILE* f = fopen("pvecp_native.log", "a");
    if (f) { fprintf(f, "pvecp_ping called\n"); fclose(f); }
    return 42;
}