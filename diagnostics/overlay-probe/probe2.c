// Order/path isolation test for the wine steamclient64 special-case.
// argv[1] mode: 0 = emu_real only; 1 = stub(steamclient64) then emu_real;
// 2 = emu_real then stub. Prints module bases + CreateInterface vtable each.
// Build: third-party/dl/crossbin/clang -O2 -o probe2.exe diagnostics/overlay-probe/probe2.c
#include <windows.h>
#include <stdio.h>

typedef void *(*CI)(const char *, int *);

static void dump(const char *tag, HMODULE m)
{
    FILE *f = fopen("C:\\probetest\\PROBE2_OUT.txt", "a");
    fprintf(f, "%s base=%p\n", tag, (void *)m);
    if (!m) { fclose(f); return; }
    CI ci = (CI)GetProcAddress(m, "CreateInterface");
    int ver = 0;
    void *o = ci ? ci("SteamClient017", &ver) : 0;
    fprintf(f, "%s ci=%p obj=%p", tag, (void *)ci, o);
    if (o) { void *vptr = *(void **)o; void **vt = (void **)vptr;
             fprintf(f, " vptr=%p vt0=%p vt1=%p vt2=%p", vptr, vt[0], vt[1], vt[2]); }
    fprintf(f, "\n");
    fflush(f);
    fclose(f);
}

int main(int argc, char **argv)
{
    int mode = argc > 1 ? atoi(argv[1]) : 0;
    FILE *f = fopen("C:\\probetest\\PROBE2_OUT.txt", "w");
    fprintf(f, "mode=%d\n", mode);
    fclose(f);
    HMODULE real, stub;
    if (mode == 0) {
        real = LoadLibraryA("C:\\steamemu\\emu_real.dll");
        dump("real-first", real);
    } else if (mode == 1) {
        stub = LoadLibraryA("C:\\steamemu\\steamclient64.dll");
        dump("stub-first", stub);
        real = LoadLibraryA("C:\\steamemu\\emu_real.dll");
        dump("then-real", real);
    } else {
        real = LoadLibraryA("C:\\steamemu\\emu_real.dll");
        dump("real-first", real);
        stub = LoadLibraryA("C:\\steamemu\\steamclient64.dll");
        dump("then-stub", stub);
    }
    return 0;
}