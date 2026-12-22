// pgosproxy.c: stand-in for pgos_client.dll (slice30 Route B1, slice31 ABI) — logging-stub phase.
// The exe resolves only GetSDKInstance/DestroyDefaultSDKInstance by name; every other game->dll
// call goes through the SDK instance vtable (slot 4 = create api-call by enum) and the returned
// handle's vtable (slot 0 = attach callback object). This stub logs exactly what the game asks
// for and answers NULL/0 so the exe takes its own "no SDK" paths. Milestone 1 will forward the
// handle calls to the Rust backend and deliver responses through the attached callbacks.
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>
#include <stdint.h>

#define LOG_PATH "Z:\\home\\zeroradiance\\Projects\\marauders\\Marauders-PvE\\bridge\\pgosproxy.log"

static void logf(const char *fmt, ...)
{
    FILE *f = fopen(LOG_PATH, "a");
    if (!f) return;
    va_list ap;
    va_start(ap, fmt);
    vfprintf(f, fmt, ap);
    va_end(ap);
    fputc('\n', f);
    fclose(f);
}

/* ---- the SDK instance + handle the exe walks ---- */
typedef struct { void *vt; } Inst;
typedef struct { void *vt; } Handle;
static void *g_inst_vt[16];
static void *g_handle_vt[4];
static Inst g_inst = { g_inst_vt };
static Handle g_handle = { g_handle_vt };

/* generic slot: log the slot index and answer NULL (the exe treats NULL as "absent" and skips) */
#define NULL_SLOT(n) \
    static void *slot_null_##n(void *a, void *b, void *c) \
    { \
        (void)a; (void)b; (void)c; \
        logf("inst vtable slot %d -> NULL", n); \
        return 0; \
    }
NULL_SLOT(0) NULL_SLOT(1) NULL_SLOT(2) NULL_SLOT(3) NULL_SLOT(5) NULL_SLOT(6)
NULL_SLOT(7) NULL_SLOT(8) NULL_SLOT(9) NULL_SLOT(10) NULL_SLOT(11) NULL_SLOT(12)
NULL_SLOT(13) NULL_SLOT(14) NULL_SLOT(15)

#define HNULL_SLOT(n) \
    static void *hslot_null_##n(void *a, void *b, void *c) \
    { \
        (void)a; (void)b; (void)c; \
        logf("handle vtable slot %d -> NULL", n); \
        return 0; \
    }
HNULL_SLOT(1) HNULL_SLOT(2) HNULL_SLOT(3)

/* instance vtable slot 4 (+0x20): create api-call(enum) -> handle */
static void *inst_create_call(void *inst, int enum_v, void *unused)
{
    (void)inst; (void)unused;
    logf("createCall enum=%d (0x%x)", enum_v, enum_v);
    return &g_handle;
}

/* handle vtable slot 0: attach callback object (the exe's per-API proxy obj + 0x18) */
static void *handle_attach(void *handle, void *cb, void *unused)
{
    (void)handle; (void)unused;
    logf("attach cb=%p vtbl=%p", cb, cb ? *(void **)cb : 0);
    return 0;
}

__declspec(dllexport) void *GetSDKInstance(void)
{
    logf("GetSDKInstance");
    return &g_inst;
}

__declspec(dllexport) void DestroyDefaultSDKInstance(void)
{
    logf("DestroyDefaultSDKInstance");
}

__declspec(dllexport) int SetPgosEventHandlerBool(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    logf("SetPgosEventHandlerBool");
    return 0;
}

__declspec(dllexport) int SetPgosEventHandlerOut(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    logf("SetPgosEventHandlerOut");
    return 0;
}

__declspec(dllexport) int SetPgosEventHandlerVoid(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    logf("SetPgosEventHandlerVoid");
    return 0;
}

__declspec(dllexport) int SendPgosClientApiCall(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    logf("SendPgosClientApiCall");
    return 0;
}

__declspec(dllexport) int FinishPgosSyncClientApiCall(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    logf("FinishPgosSyncClientApiCall");
    return 0;
}

BOOL WINAPI DllMain(HINSTANCE h, DWORD reason, void *reserved)
{
    (void)h; (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        void *islot[16] = {
            slot_null_0, slot_null_1, slot_null_2, slot_null_3,
            (void *)inst_create_call,
            slot_null_5, slot_null_6, slot_null_7, slot_null_8, slot_null_9, slot_null_10,
            slot_null_11, slot_null_12, slot_null_13, slot_null_14, slot_null_15,
        };
        for (int i = 0; i < 16; i++) g_inst_vt[i] = islot[i];
        void *hslot[4] = { (void *)handle_attach, hslot_null_1, hslot_null_2, hslot_null_3 };
        for (int i = 0; i < 4; i++) g_handle_vt[i] = hslot[i];
        logf("loaded");
    }
    return TRUE;
}