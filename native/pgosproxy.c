// pgosproxy.c: stand-in for pgos_client.dll (slice30 Route B1, slice31 ABI) — MILESTONE 1.
// The exe resolves only GetSDKInstance/DestroyDefaultSDKInstance by name; every other game->dll
// call goes through the SDK instance vtable (slot 4 = create api-call by enum) and the returned
// handle's vtable (slot 0 = attach callback object). The logging-stub phase (§3b) showed the exe
// polls GetSDKInstance ~92x, fires createCall for ~15 enums and attaches per-API cb objects, then
// dies ~15-20s in on NULL/empty answers. Milestone 1 answers each attached call with the recovered
// success envelope, delivered through the cb object's vtable — the exe's own native chain — so its
// login manager sees a healthy PGOS and (per §3i) the online-status enum / chrome may finally build.
// Delivery convention is empirical: attempt 1 = cb vt[0](cb, json, len, 0) — §3e decomp shows
// e507c0 skips its whole body when p4=0 (run9's 25 clean deliveries were no-ops); attempt 2 =
// p4 = createCall's third arg (the exe's callObj), which e507c0 forwards via
// *(*p4+0x38)->vt[2](sub, json, &len) and tree-keys on p4. Whitelist: only vt0[0]==e507c0
// (e509b0 derefs p3 as an object and faults on a string payload, run10 UE4CC-4AC62328).
#include <windows.h>
#include <stdio.h>
#include <stdarg.h>
#include <stdint.h>
#include <string.h>

#define LOG_PATH "Z:\\home\\zeroradiance\\Projects\\marauders\\Marauders-PvE\\bridge\\pgosproxy.log"

static void pvlog(const char *fmt, ...)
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

/* The success envelope the Rust backend answers the dll with on 7352 (nakama-protocol body_for):
   result 0 = the SDK's success check. Empty-but-valid data settles solo/no-friends/no-guild. */
static const char BODY[] = "{\"result\":0,\"message\":\"success\",\"data\":{}}";

/* Per-call handle. The exe walks createCall(enum) -> handle vt[0] = attach(cb); each attach
   gets its own handle so concurrent per-API calls don't clobber each other's cb. */
typedef struct Call { void *vt; int enum_v; void *cb; void *req; } Call;
#define MAX_CALLS 64
static Call g_calls[MAX_CALLS];
static int g_call_n;
static void *g_handle_vt[4];

static void *h_attach(void *self, void *cb, void *unused)
{
    (void)unused;
    Call *c = (Call *)self;
    c->cb = cb;
    pvlog("attach enum=%d cb=%p vtbl=%p", c->enum_v, cb, cb ? *(void **)cb : 0);
    if (!cb) return 0;
    /* Delivery attempt 1: vt[0](cb, body, len, 0), synchronous on the game thread. */
    void *vt0 = *(void **)cb;
    if ((uintptr_t)vt0 < 0x100000000ull || (uintptr_t)vt0 >= 0x200000000ull) {
        /* enum 0x19's second argument is not an object — its "vtable" reads as wchar garbage
           (0x006d006100000002, §3b); run9 died dereferencing it. */
        pvlog("skip delivery enum=%d vtbl=%p (outside exe range)", c->enum_v, vt0);
        return 0;
    }
    void (*fn)(void *, const char *, int, void *) =
        *(void (**)(void *, const char *, int, void *))vt0;
    /* Run10 anatomy: the string-payload shape (cb, json, len, 0) is tolerated by the
       FUN_140e507c0 handler family (25 deliveries clean) but FUN_140e509b0 — slot-0 of
       some per-API cbs, sig (this, p2, p3) per §3e — faults at +0x13 on it (exe+e509c3,
       UE4CC-...4AC62328). Deliver ONLY to the known-good handler until the other
       families' shapes are recovered; log every skip so the next run narrows them. */
    if ((uintptr_t)fn != 0x140e507c0ull) {
        pvlog("skip delivery enum=%d vt0[0]=%p (not the e507c0 handler)", c->enum_v, (void *)fn);
        return 0;
    }
    void *p4 = ((uintptr_t)c->req > 0x10000) ? c->req : 0;
    pvlog("deliver enum=%d vt0[0]=%p p4=%p body=%s", c->enum_v, (void *)fn, p4, BODY);
    fn(cb, BODY, (int)strlen(BODY), p4);
    return 0;
}

/* instance vtable slot 4 (+0x20): create api-call(enum) -> handle */
static void *inst_create_call(void *inst, int enum_v, void *req)
{
    (void)inst;
    pvlog("createCall enum=%d (0x%x) req=%p", enum_v, enum_v, req);
    if (g_call_n >= MAX_CALLS) return 0;
    Call *c = &g_calls[g_call_n++];
    c->vt = g_handle_vt;
    c->enum_v = enum_v;
    c->cb = 0;
    c->req = req;
    return c;
}

/* generic slot: log the slot index and answer NULL (the exe treats NULL as "absent" and skips) */
#define NULL_SLOT(n) \
    static void *slot_null_##n(void *a, void *b, void *c) \
    { \
        (void)a; (void)b; (void)c; \
        pvlog("inst vtable slot %d -> NULL", n); \
        return 0; \
    }
NULL_SLOT(0) NULL_SLOT(1) NULL_SLOT(2) NULL_SLOT(3) NULL_SLOT(5) NULL_SLOT(6)
NULL_SLOT(7) NULL_SLOT(8) NULL_SLOT(9) NULL_SLOT(10) NULL_SLOT(11) NULL_SLOT(12)
NULL_SLOT(13) NULL_SLOT(14) NULL_SLOT(15)

#define HNULL_SLOT(n) \
    static void *hslot_null_##n(void *a, void *b, void *c) \
    { \
        (void)a; (void)b; (void)c; \
        pvlog("handle vtable slot %d -> NULL", n); \
        return 0; \
    }
HNULL_SLOT(1) HNULL_SLOT(2) HNULL_SLOT(3)

/* The SDK instance the exe polls: vtable filled in DllMain, slot 4 = createCall. */
static void *g_inst_vt[16];
typedef struct { void *vt; } Inst;
static Inst g_inst = { g_inst_vt };

__declspec(dllexport) void *GetSDKInstance(void)
{
    pvlog("GetSDKInstance");
    return &g_inst;
}

__declspec(dllexport) void DestroyDefaultSDKInstance(void)
{
    pvlog("DestroyDefaultSDKInstance");
}

__declspec(dllexport) int SetPgosEventHandlerBool(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    pvlog("SetPgosEventHandlerBool");
    return 0;
}

__declspec(dllexport) int SetPgosEventHandlerOut(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    pvlog("SetPgosEventHandlerOut");
    return 0;
}

__declspec(dllexport) int SetPgosEventHandlerVoid(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    pvlog("SetPgosEventHandlerVoid");
    return 0;
}

__declspec(dllexport) int SendPgosClientApiCall(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    pvlog("SendPgosClientApiCall");
    return 0;
}

__declspec(dllexport) int FinishPgosSyncClientApiCall(void *a, void *b, void *c)
{
    (void)a; (void)b; (void)c;
    pvlog("FinishPgosSyncClientApiCall");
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
        void *hslot[4] = { (void *)h_attach, hslot_null_1, hslot_null_2, hslot_null_3 };
        for (int i = 0; i < 4; i++) g_handle_vt[i] = hslot[i];
        pvlog("loaded milestone-1");
    }
    return TRUE;
}