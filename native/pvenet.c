/*
 * pvenet.dll: the game's WinHTTP traffic (nakama-cpp and anything else that imports winhttp.dll) - logging, and
 * redirecting Nakama to the local stand-in backend. Loaded from the PvEBridge with package.loadlib(path, "*") when
 * bridge/capture_on or bridge/offline_backend exists:
 *   capture_on       log every request (below)
 *   offline_backend  WinHttpConnect to *.nakamacloud.io goes to 127.0.0.1:7350 instead (backend/nakama_standin.py;
 *                    env PVE_standinPort picks another port: a co-op joiner's own stand-in, scripts/launch-joiner.ps1),
 *                    and every other WinHTTP host too, as /_ext/<host>/<path> (Sentry: nothing reaches a live service),
 *                    as plain HTTP: WINHTTP_FLAG_SECURE is dropped and certificate options on those requests skipped;
 *                    and DNS lookups of anything but local names fail (see "offline: no live hosts").
 *
 * It rewrites the WinHTTP entries in every loaded module's import table to wrappers that call the real
 * function and record what passed through: host, verb, path, request headers (Authorization masked), request
 * body, status code, response headers and body. WinHTTP does TLS itself, so everything here is plain text.
 * Async requests (WINHTTP_FLAG_ASYNC) deliver their data through the status callback, which is wrapped too.
 * Logging modifies nothing. One JSON object per finished request goes to capture/winhttp-<time>.jsonl;
 * capture/pvenet.log says which modules were hooked.
 */
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <winhttp.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
#include <psapi.h>
#include "pvecommon.h"

/* The project folder: this DLL is <project>\native\pvenet.dll. Logs go to <project>\capture\, flags are in
   <project>\bridge\. */
static char project[MAX_PATH];
/* <project><rel> into out; 0 (out empty) if it doesn't fit, so a cut-off path is never opened. */
static int at(char *out, size_t n, const char *rel) {
    int w = snprintf(out, n, "%s%s", project, rel);
    if (w < 0 || (size_t)w >= n) { out[0] = 0; return 0; }
    return 1;
}
#define STANDIN_HOST L"127.0.0.1"
#define STANDIN_PORT_DEFAULT 7350
#define RESCAN_MS 3000            /* modules load later (nakama-cpp on demand): re-scan import tables this often */
#define MAX_MODULES 1024
#define HOST_LEN 256
#define EXT_LEN 128               /* the live host of an /_ext/ redirect */
#define PATH_LEN 2048             /* a rewritten /_ext/<host>/<path> request path */
static INTERNET_PORT standinPort = STANDIN_PORT_DEFAULT; /* env PVE_standinPort overrides it, read in start() */
/* bridge\backend.txt: "host:port" the game is pointed at when offline; default 127.0.0.1:7350. Lets a LAN or
   domain-hosted backend replace the localhost stand-in without rebuilding. Read once in start(). */
static char backendHost[HOST_LEN] = "127.0.0.1";
static wchar_t backendHostW[HOST_LEN] = L"127.0.0.1";

/* lock guards reqs/conns/cbs, the Bufs in them and the two log files: the wrappers run on any game or WinHTTP thread. */
static CRITICAL_SECTION lock;
static FILE *out, *dbg;
static int offline; /* written once in start() before any hook is installed, read-only after */

/* One line in capture/pvenet.log. */
static void logf_(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
static void logf_(const char *fmt, ...) {
    EnterCriticalSection(&lock);
    if (dbg) { va_list ap; va_start(ap, fmt); vfprintf(dbg, fmt, ap); va_end(ap); fflush(dbg); }
    LeaveCriticalSection(&lock);
}

/* ---- growable byte buffer ------------------------------------------------------------------------ */
/* Out of memory drops the bytes (the log entry comes out short) instead of crashing the game. */
typedef struct { char *p; size_t n, cap; } Buf;
static void put(Buf *b, const void *d, size_t n) {
    if (b->n + n + 1 > b->cap) {
        size_t c = b->cap ? b->cap * 2 : 256;
        while (c < b->n + n + 1) c *= 2;
        char *np = realloc(b->p, c);
        if (!np) return;
        b->p = np; b->cap = c;
    }
    memcpy(b->p + b->n, d, n); b->n += n; b->p[b->n] = 0;
}
static void puts_(Buf *b, const char *s) { put(b, s, strlen(s)); }
static void wput(Buf *b, const wchar_t *w, int len) { /* UTF-16 -> UTF-8 */
    if (!w) return;
    if (len < 0) len = (int)wcslen(w);
    int n = WideCharToMultiByte(CP_UTF8, 0, w, len, NULL, 0, NULL, NULL);
    if (n <= 0) return;
    char *tmp = malloc((size_t)n);
    if (!tmp) return;
    if (WideCharToMultiByte(CP_UTF8, 0, w, len, tmp, n, NULL, NULL) == n) put(b, tmp, (size_t)n);
    free(tmp);
}
/* JSON string; bytes outside printable ASCII except valid UTF-8 are written as \u00XX (one per byte). */
static void jstr(Buf *b, const char *s, size_t n) {
    puts_(b, "\"");
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        char e[8];
        if (c == '"' || c == '\\') { e[0] = '\\'; e[1] = (char)c; put(b, e, 2); }
        else if (c == '\n') puts_(b, "\\n");
        else if (c == '\r') puts_(b, "\\r");
        else if (c == '\t') puts_(b, "\\t");
        else if (c < 0x20 || c == 0x7f) { snprintf(e, sizeof e, "\\u%04x", c); puts_(b, e); }
        else if (c >= 0x80) {
            int len = c >= 0xf0 ? 4 : c >= 0xe0 ? 3 : c >= 0xc0 ? 2 : 0, ok = len && i + (size_t)len <= n;
            for (int k = 1; ok && k < len; k++) ok = ((unsigned char)s[i + k] & 0xc0) == 0x80;
            if (ok) { put(b, s + i, (size_t)len); i += (size_t)len - 1; }
            else { snprintf(e, sizeof e, "\\u%04x", c); puts_(b, e); }
        } else put(b, (char *)&c, 1);
    }
    puts_(b, "\"");
}

/* ---- per-handle state ---------------------------------------------------------------------------- */
typedef struct Req {
    HINTERNET h; struct Req *next;
    char host[HOST_LEN]; int port; char verb[16];
    Buf path, reqHead, reqBody, respBody;
    DWORD status; Buf respHead;
    LPVOID readBuf; double start;
    HINTERNET conn, sess;
    int local; /* sent to the stand-in backend */
} Req;
/* ext: the live host a non-Nakama connection was meant for (offline it goes to the stand-in as /_ext/<host>/<path>) */
typedef struct Conn { HINTERNET h; struct Conn *next; char host[HOST_LEN]; int port; HINTERNET sess; int local; wchar_t ext[EXT_LEN]; } Conn;
typedef struct Cb { HINTERNET h; struct Cb *next; WINHTTP_STATUS_CALLBACK fn; } Cb;
static Req *reqs; static Conn *conns; static Cb *cbs;
static int seq;

static Req *findReq(HINTERNET h) { for (Req *r = reqs; r; r = r->next) if (r->h == h) return r; return NULL; }
static Conn *findConn(HINTERNET h) { for (Conn *c = conns; c; c = c->next) if (c->h == h) return c; return NULL; }

static double now(void) { FILETIME f; GetSystemTimeAsFileTime(&f); return ((((ULONGLONG)f.dwHighDateTime << 32) | f.dwLowDateTime) / 1e7) - 11644473600.0; }

/* Masks the value of Authorization headers (keeps the scheme word). */
static void maskAuth(Buf *b) {
    for (char *p = b->p; p && (p = strstr(p, "uthorization:")); ) {
        p += 13;
        while (*p == ' ') p++;
        while (*p && *p != ' ' && *p != '\r' && *p != '\n') p++; /* scheme */
        while (*p && *p != '\r' && *p != '\n') *p++ = '*';
    }
}

static void finish(Req *r) {
    Buf j = {0};
    char tmp[512];
    snprintf(tmp, sizeof tmp, "{\"seq\":%d,\"t\":%.3f,\"ms\":%.0f,\"host\":", ++seq, r->start, (now() - r->start) * 1000);
    puts_(&j, tmp); jstr(&j, r->host, strlen(r->host));
    snprintf(tmp, sizeof tmp, ",\"port\":%d,\"verb\":", r->port); puts_(&j, tmp); jstr(&j, r->verb, strlen(r->verb));
    puts_(&j, ",\"path\":"); jstr(&j, r->path.p ? r->path.p : "", r->path.n);
    maskAuth(&r->reqHead); maskAuth(&r->respHead);
    puts_(&j, ",\"reqHeaders\":"); jstr(&j, r->reqHead.p ? r->reqHead.p : "", r->reqHead.n);
    puts_(&j, ",\"reqBody\":"); jstr(&j, r->reqBody.p ? r->reqBody.p : "", r->reqBody.n);
    snprintf(tmp, sizeof tmp, ",\"status\":%lu,\"respHeaders\":", (unsigned long)r->status); puts_(&j, tmp);
    jstr(&j, r->respHead.p ? r->respHead.p : "", r->respHead.n);
    puts_(&j, ",\"respBody\":"); jstr(&j, r->respBody.p ? r->respBody.p : "", r->respBody.n);
    puts_(&j, "}\n");
    if (out) { fwrite(j.p, 1, j.n, out); fflush(out); }
    free(j.p);
}

static void dropReq(HINTERNET h) {
    for (Req **pp = &reqs; *pp; pp = &(*pp)->next) if ((*pp)->h == h) {
        Req *r = *pp; *pp = r->next;
        finish(r);
        free(r->path.p); free(r->reqHead.p); free(r->reqBody.p); free(r->respBody.p); free(r->respHead.p); free(r);
        return;
    }
}

/* Response status + headers, read with the real API when they become available. */
static BOOL (WINAPI *rQueryHeaders)(HINTERNET, DWORD, LPCWSTR, LPVOID, LPDWORD, LPDWORD);
static void grabHeaders(Req *r) {
    if (!rQueryHeaders) return;
    DWORD st = 0, sz = sizeof st;
    if (rQueryHeaders(r->h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, NULL, &st, &sz, NULL)) r->status = st;
    DWORD len = 0;
    rQueryHeaders(r->h, WINHTTP_QUERY_RAW_HEADERS_CRLF, NULL, NULL, &len, NULL);
    if (len) {
        wchar_t *w = malloc(len + 2);
        if (w && rQueryHeaders(r->h, WINHTTP_QUERY_RAW_HEADERS_CRLF, NULL, w, &len, NULL)) wput(&r->respHead, w, (int)(len / 2));
        free(w);
    }
}

/* ---- wrappers ------------------------------------------------------------------------------------ */
static HINTERNET (WINAPI *rConnect)(HINTERNET, LPCWSTR, INTERNET_PORT, DWORD);
static HINTERNET WINAPI hConnect(HINTERNET s, LPCWSTR server, INTERNET_PORT port, DWORD res) {
    /* Offline, every WinHTTP host goes to the stand-in: Nakama as itself, anything else (Sentry's crash and session
       reports, seen 2026-11-18) under /_ext/<host>/, so it's answered and logged locally instead of reaching the
       live service. Local addresses pass unchanged. */
    int isLocal = server && (!_wcsicmp(server, L"localhost") || !wcscmp(server, L"127.0.0.1") || !wcscmp(server, L"::1"));
    int local = offline && server && !isLocal;
    int nakama = local && wcsstr(server, L"nakamacloud.io");
    HINTERNET h = local ? rConnect(s, backendHostW, standinPort, res) : rConnect(s, server, port, res);
    if (h) {
        Conn *c = calloc(1, sizeof *c);
        if (!c) return h; /* untracked: requests on it go out unrewritten and unlogged */
        c->h = h; c->port = local ? standinPort : port; c->sess = s; c->local = local;
        if (local && !nakama) wcsncpy(c->ext, server, EXT_LEN - 1); /* calloc'd: stays terminated */
        if (local || server) WideCharToMultiByte(CP_UTF8, 0, local ? backendHostW : server, -1, c->host, HOST_LEN - 1, NULL, NULL);
        EnterCriticalSection(&lock); c->next = conns; conns = c; LeaveCriticalSection(&lock);
    }
    return h;
}

static HINTERNET (WINAPI *rOpenRequest)(HINTERNET, LPCWSTR, LPCWSTR, LPCWSTR, LPCWSTR, LPCWSTR *, DWORD);
static HINTERNET WINAPI hOpenRequest(HINTERNET c, LPCWSTR verb, LPCWSTR obj, LPCWSTR ver, LPCWSTR ref, LPCWSTR *types, DWORD fl) {
    EnterCriticalSection(&lock);
    Conn *lc = findConn(c);
    int local = lc && lc->local;
    wchar_t path[PATH_LEN];
    if (lc && lc->ext[0]) { _snwprintf(path, PATH_LEN - 1, L"/_ext/%ls%ls%ls", lc->ext, obj && obj[0] == L'/' ? L"" : L"/", obj ? obj : L"");
                            path[PATH_LEN - 1] = 0; obj = path; }
    LeaveCriticalSection(&lock);
    if (local) fl &= ~WINHTTP_FLAG_SECURE;
    HINTERNET h = rOpenRequest(c, verb, obj, ver, ref, types, fl);
    if (h) {
        Req *r = calloc(1, sizeof *r);
        if (!r) return h; /* untracked: not logged, and its TLS options aren't skipped */
        r->h = h; r->start = now(); r->local = local;
        EnterCriticalSection(&lock);
        Conn *cn = findConn(c);
        r->conn = c;
        if (cn) { memcpy(r->host, cn->host, sizeof r->host); r->port = cn->port; r->sess = cn->sess; }
        WideCharToMultiByte(CP_UTF8, 0, verb ? verb : L"GET", -1, r->verb, sizeof r->verb - 1, NULL, NULL);
        wput(&r->path, obj ? obj : L"/", -1);
        r->next = reqs; reqs = r;
        LeaveCriticalSection(&lock);
    }
    return h;
}

static BOOL (WINAPI *rAddHeaders)(HINTERNET, LPCWSTR, DWORD, DWORD);
static BOOL WINAPI hAddHeaders(HINTERNET h, LPCWSTR hd, DWORD len, DWORD mod) {
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    if (r && hd) { wput(&r->reqHead, hd, len == (DWORD)-1 ? -1 : (int)len); if (r->reqHead.n && r->reqHead.p[r->reqHead.n - 1] != '\n') puts_(&r->reqHead, "\r\n"); }
    LeaveCriticalSection(&lock);
    return rAddHeaders(h, hd, len, mod);
}

static BOOL (WINAPI *rSendRequest)(HINTERNET, LPCWSTR, DWORD, LPVOID, DWORD, DWORD, DWORD_PTR);
static BOOL WINAPI hSendRequest(HINTERNET h, LPCWSTR hd, DWORD hl, LPVOID opt, DWORD ol, DWORD total, DWORD_PTR ctx) {
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    if (r) {
        if (hd && hl) wput(&r->reqHead, hd, hl == (DWORD)-1 ? -1 : (int)hl);
        if (opt && ol) put(&r->reqBody, opt, ol);
    }
    LeaveCriticalSection(&lock);
    return rSendRequest(h, hd, hl, opt, ol, total, ctx);
}

static BOOL (WINAPI *rWriteData)(HINTERNET, LPCVOID, DWORD, LPDWORD);
static BOOL WINAPI hWriteData(HINTERNET h, LPCVOID d, DWORD n, LPDWORD wr) {
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    if (r && d && n) put(&r->reqBody, d, n);
    LeaveCriticalSection(&lock);
    return rWriteData(h, d, n, wr);
}

static BOOL (WINAPI *rReceiveResponse)(HINTERNET, LPVOID);
static BOOL WINAPI hReceiveResponse(HINTERNET h, LPVOID res) {
    BOOL ok = rReceiveResponse(h, res);
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    if (r && ok && !r->status) { /* synchronous handles have headers now; async ones get them in the callback */
        DWORD st = 0, sz = sizeof st;
        if (rQueryHeaders(h, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, NULL, &st, &sz, NULL)) grabHeaders(r);
    }
    LeaveCriticalSection(&lock);
    return ok;
}

static BOOL (WINAPI *rReadData)(HINTERNET, LPVOID, DWORD, LPDWORD);
static BOOL WINAPI hReadData(HINTERNET h, LPVOID buf, DWORD n, LPDWORD rd) {
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    if (r) r->readBuf = buf;
    LeaveCriticalSection(&lock);
    BOOL ok = rReadData(h, buf, n, rd);
    if (ok && rd && *rd) { /* synchronous read */
        EnterCriticalSection(&lock);
        r = findReq(h);
        if (r) put(&r->respBody, buf, *rd);
        LeaveCriticalSection(&lock);
    }
    return ok;
}

static void CALLBACK statusCb(HINTERNET h, DWORD_PTR ctx, DWORD st, LPVOID info, DWORD len) {
    WINHTTP_STATUS_CALLBACK real = NULL;
    EnterCriticalSection(&lock);
    Req *r = findReq(h);
    Conn *cn = r ? NULL : findConn(h);
    /* A callback set on a session (or connection) is inherited by the handles opened from it. */
    HINTERNET chain[3] = { h, r ? r->conn : cn ? cn->sess : NULL, r ? r->sess : NULL };
    for (int k = 0; k < 3 && !real; k++) if (chain[k]) for (Cb *c = cbs; c; c = c->next) if (c->h == chain[k]) { real = c->fn; break; }
    if (!real && cbs && !cbs->next) real = cbs->fn;
    if (r) {
        if (st == WINHTTP_CALLBACK_STATUS_HEADERS_AVAILABLE) grabHeaders(r);
        else if (st == WINHTTP_CALLBACK_STATUS_READ_COMPLETE && info && len) put(&r->respBody, info, len);
    }
    LeaveCriticalSection(&lock);
    if (real) real(h, ctx, st, info, len);
}

static WINHTTP_STATUS_CALLBACK (WINAPI *rSetCallback)(HINTERNET, WINHTTP_STATUS_CALLBACK, DWORD, DWORD_PTR);
static WINHTTP_STATUS_CALLBACK WINAPI hSetCallback(HINTERNET h, WINHTTP_STATUS_CALLBACK fn, DWORD flags, DWORD_PTR res) {
    if (!fn || fn == (WINHTTP_STATUS_CALLBACK)(LONG_PTR)-1) return rSetCallback(h, fn, flags, res);
    Cb *c = calloc(1, sizeof *c);
    if (!c) return rSetCallback(h, fn, flags, res); /* untracked: async traffic on h isn't logged */
    c->h = h; c->fn = fn;
    EnterCriticalSection(&lock); c->next = cbs; cbs = c; LeaveCriticalSection(&lock);
    rSetCallback(h, statusCb, flags | WINHTTP_CALLBACK_FLAG_HEADERS_AVAILABLE | WINHTTP_CALLBACK_FLAG_READ_COMPLETE, res);
    return NULL;
}

/* Certificate / TLS options make no sense on the plain-HTTP stand-in requests (they'd fail): pretend they worked. */
static BOOL (WINAPI *rSetOption)(HINTERNET, DWORD, LPVOID, DWORD);
static BOOL WINAPI hSetOption(HINTERNET h, DWORD opt, LPVOID buf, DWORD len) {
    if (opt == WINHTTP_OPTION_CLIENT_CERT_CONTEXT || opt == WINHTTP_OPTION_SECURITY_FLAGS
        || opt == WINHTTP_OPTION_SECURE_PROTOCOLS || opt == WINHTTP_OPTION_ENABLE_FEATURE) {
        EnterCriticalSection(&lock);
        Req *r = findReq(h);
        int local = r && r->local;
        LeaveCriticalSection(&lock);
        if (local) return TRUE;
    }
    return rSetOption(h, opt, buf, len);
}

static BOOL (WINAPI *rCloseHandle)(HINTERNET);
static BOOL WINAPI hCloseHandle(HINTERNET h) {
    EnterCriticalSection(&lock);
    dropReq(h);
    LeaveCriticalSection(&lock);
    return rCloseHandle(h);
}

/* ---- offline: no live hosts ----------------------------------------------------------------------- */
/* With offline_backend the game's own modules may only resolve local names: every other DNS lookup fails here
 * (WSAHOST_NOT_FOUND) and is logged with the calling module. That keeps raw-socket clients (Nakama's realtime
 * socket, matchmaking, EOS...) off the live services while mods are loaded. WinHTTP resolves inside winhttp.dll,
 * so the Nakama REST redirect above is unaffected; numeric addresses pass.
 * The one exception is the Nakama host itself: nakamacloud.io names resolve to the configured backend
 * (bridge\backend.txt, default 127.0.0.1:7350), so nakama-cpp's raw realtime socket lands on our server
 * instead of dying on WSAHOST_NOT_FOUND (observed 2026-12-22: login stalled after getbuildinfo with the
 * socket blocked). */
static int localName(const char *n) {
    if (!n || !*n) return 1;
    if (!_stricmp(n, "localhost") || !_stricmp(n, "127.0.0.1") || !strcmp(n, "::1")) return 1;
    for (const char *c = n; *c; c++) if (!strchr("0123456789.:abcdefABCDEF", *c)) return 0; /* numeric v4/v6 */
    return strchr(n, '.') || strchr(n, ':');
}
static void blocked(const char *n, void *ret) {
    char mod[MAX_PATH] = "?"; HMODULE m;
    if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           (LPCSTR)ret, &m)) GetModuleFileNameA(m, mod, sizeof mod);
    const char *base = strrchr(mod, '\\');
    EnterCriticalSection(&lock);
    if (dbg) { time_t t = time(NULL); struct tm *tm = localtime(&t); char ts[16] = "?";
               if (tm) strftime(ts, sizeof ts, "%H:%M:%S", tm);
               fprintf(dbg, "%s blocked lookup %s (from %s)\n", ts, n ? n : "(null)", base ? base + 1 : mod); fflush(dbg); }
    LeaveCriticalSection(&lock);
}
#define NAME_LEN 256 /* a DNS name is at most 253 characters */
static void narrow(const wchar_t *w, char *out, int n) {
    out[0] = 0;
    /* Too long to convert: give it a name that isn't local, so the lookup is still blocked. */
    if (w && !WideCharToMultiByte(CP_UTF8, 0, w, -1, out, n, NULL, NULL)) snprintf(out, (size_t)n, "(unconvertible)");
}

/* The cloud nakama name arrives with the cloud port (443/80). The backend answers on standinPort,
 * so when redirecting nakamacloud.io -> backend, rewrite the service too: nakama-cpp's raw connect
 * goes through an ordinal IAT slot pvenet cannot match (ws-slot-unmatched), so the redirect only
 * lands on our gateway if the resolved sockaddr carries the port we listen on. Non-cloud explicit
 * ports pass through untouched. */
/* The realtime socket is TLS (wss), the REST port is plain. exp11 proved the client speaks a TLS
 * ClientHello (16 03 01 ...) the moment the redirect lands on our port, so the rewritten service
 * points at the TLS relay (socat 7443 -> plain gateway) instead of the REST port. */
static int realtimePort = 7443;
static const char *nakama_svc(const char *svc, char *buf, size_t n) {
    if (svc && svc[0] && strcmp(svc, "443") && strcmp(svc, "80") &&
        strcmp(svc, "https") && strcmp(svc, "http"))
        return svc;
    snprintf(buf, n, "%d", realtimePort);
    return buf;
}
static const wchar_t *nakama_svc_w(const wchar_t *svc, wchar_t *buf, size_t n) {
    char s[16] = "";
    if (svc && !WideCharToMultiByte(CP_UTF8, 0, svc, -1, s, sizeof s, NULL, NULL)) s[0] = 0;
    if (s[0] && strcmp(s, "443") && strcmp(s, "80")) return svc;
    swprintf(buf, n, L"%d", realtimePort);
    return buf;
}

static INT (WSAAPI *rGetAddrInfo)(PCSTR, PCSTR, const ADDRINFOA *, PADDRINFOA *);
static INT WSAAPI hGetAddrInfo(PCSTR node, PCSTR svc, const ADDRINFOA *hints, PADDRINFOA *res) {
    PCSTR nn = node;
    int nag = 0;
    if (offline && !localName(node)) {
        if (strstr(node, "nakamacloud.io")) {
            char mod[MAX_PATH] = ""; HMODULE m;
            if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                   (LPCSTR)__builtin_return_address(0), &m))
                GetModuleFileNameA(m, mod, sizeof mod);
            nn = backendHost; nag = 1; logf_("nakama dns %s -> %s (from %s)\n", node, backendHost, mod[0] ? mod : "?");
        }
        else if (_stricmp(node, backendHost)) {
            blocked(node, __builtin_return_address(0)); WSASetLastError(WSAHOST_NOT_FOUND); return WSAHOST_NOT_FOUND;
        }
    }
    char svcbuf[16];
    const char *nsvc = nag ? nakama_svc(svc, svcbuf, sizeof svcbuf) : svc;
    INT rc = rGetAddrInfo(nn, nsvc, hints, res);
    /* What nakama asked for and what it got: a non-zero rc or a family-mismatched result would make
       its transport abort between resolve and dial (the 2026-12-22 stall pattern). */
    if (nag) logf_("nakama getaddrinfo rc=%d svc=%s->%s hintsfam=%u\n", rc, svc ? svc : "(null)",
                   nsvc ? nsvc : "(null)", hints ? (unsigned)hints->ai_family : 0);
    return rc;
}
static INT (WSAAPI *rGetAddrInfoW)(PCWSTR, PCWSTR, const ADDRINFOW *, PADDRINFOW *);
static INT WSAAPI hGetAddrInfoW(PCWSTR node, PCWSTR svc, const ADDRINFOW *hints, PADDRINFOW *res) {
    char n[NAME_LEN]; narrow(node, n, sizeof n);
    PCWSTR nn = node;
    int nag = 0;
    if (offline && !localName(node ? n : NULL)) {
        if (strstr(n, "nakamacloud.io")) { nn = backendHostW; nag = 1; logf_("nakama dns -> %s\n", backendHost); }
        else {
            blocked(n, __builtin_return_address(0)); WSASetLastError(WSAHOST_NOT_FOUND); return WSAHOST_NOT_FOUND;
        }
    }
    wchar_t svcbuf[16];
    return rGetAddrInfoW(nn, nag ? nakama_svc_w(svc, svcbuf, 16) : svc, hints, res);
}
static INT (WSAAPI *rGetAddrInfoExW)(PCWSTR, PCWSTR, DWORD, LPGUID, const ADDRINFOEXW *, PADDRINFOEXW *,
                                     struct timeval *, LPOVERLAPPED, LPLOOKUPSERVICE_COMPLETION_ROUTINE, LPHANDLE);
static INT WSAAPI hGetAddrInfoExW(PCWSTR node, PCWSTR svc, DWORD ns, LPGUID id, const ADDRINFOEXW *hints,
                                  PADDRINFOEXW *res, struct timeval *to, LPOVERLAPPED ov,
                                  LPLOOKUPSERVICE_COMPLETION_ROUTINE cb, LPHANDLE h) {
    char n[NAME_LEN]; narrow(node, n, sizeof n);
    PCWSTR nn = node;
    int nag = 0;
    if (offline && !localName(node ? n : NULL)) {
        if (strstr(n, "nakamacloud.io")) { nn = backendHostW; nag = 1; logf_("nakama dns -> %s\n", backendHost); }
        else {
            blocked(n, __builtin_return_address(0)); WSASetLastError(WSAHOST_NOT_FOUND); return WSAHOST_NOT_FOUND;
        }
    }
    wchar_t svcbuf[16];
    return rGetAddrInfoExW(nn, nag ? nakama_svc_w(svc, svcbuf, 16) : svc, ns, id, hints, res, to, ov, cb, h);
}
static struct hostent *(WSAAPI *rGetHostByName)(const char *);
static struct hostent *WSAAPI hGetHostByName(const char *name) {
    const char *nn = name;
    if (offline && !localName(name)) {
        if (strstr(name, "nakamacloud.io")) {
            char mod[MAX_PATH] = ""; HMODULE m;
            if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                   (LPCSTR)__builtin_return_address(0), &m))
                GetModuleFileNameA(m, mod, sizeof mod);
            nn = backendHost; logf_("nakama dns %s -> %s (from %s)\n", name, backendHost, mod[0] ? mod : "?");
        }
        else {
            blocked(name, __builtin_return_address(0)); WSASetLastError(WSAHOST_NOT_FOUND); return NULL;
        }
    }
    return rGetHostByName(nn);
}

/* ---- first-bytes capture: what the realtime socket would actually say -------------------------- */
/* run61: nakama resolves marauderea2.us-east1.nakamacloud.io -> backend (rc=0, svc=443) then never
   reaches ANY hooked dial path: its transport stalls between resolve and connect. If it ever writes
   on a socket it holds -- created itself or dialled through the gate -- the first bytes settle TLS
   (16 03 xx ClientHello) vs a plain WS GET vs nothing at all, which decides whether the backend can
   ever complete the realtime lane. Track those sockets; log each one's first send (or first
   failure). Read-only logging; nothing is modified. */
#define MAX_TRACK 64
typedef struct { SOCKET s; int logged; int errored; } Trk;
static Trk trks[MAX_TRACK];
static int trkN;
static void trackSocket(int s) {
    for (int i = 0; i < trkN; i++) if (trks[i].s == s) return;
    if (trkN < MAX_TRACK) { trks[trkN].s = s; trkN++; }
}
static Trk *findTrk(int s) { for (int i = 0; i < trkN; i++) if (trks[i].s == s) return &trks[i]; return NULL; }
static void logFirstBytes(const char *what, int s, const char *buf, int n) {
    if (!buf || n <= 0) return;
    Trk *t = findTrk(s);
    if (!t || t->logged) return;
    t->logged = 1;
    if (n > 64) n = 64;
    char hx[132], as[68];
    for (int i = 0; i < n; i++) {
        sprintf(hx + (size_t)i * 2, "%02x", (unsigned char)buf[i]);
        as[i] = (buf[i] >= 0x20 && buf[i] < 0x7f) ? buf[i] : '.';
    }
    hx[(size_t)n * 2] = 0; as[n] = 0;
    logf_("%s firstbytes s=%lld n=%d hex=%s ascii=%s\n", what, (long long)s, n, hx, as);
}
static int (WSAAPI *rWsaSend)(int, LPWSABUF, DWORD, LPDWORD, DWORD, void *, void *);
static int WSAAPI hWsaSend(int s, LPWSABUF bufs, DWORD nb, LPDWORD sent, DWORD flags, void *ov, void *cr) {
    int rc = rWsaSend(s, bufs, nb, sent, flags, ov, cr);
    if (bufs && nb > 0) logFirstBytes("wsasend", s, (const char *)bufs[0].buf, (int)bufs[0].len);
    Trk *t = findTrk(s);
    if (rc != 0 && t && !t->errored) {
        t->errored = 1;
        logf_("wsasend FAIL s=%lld err=%ld (tracked socket)\n", (long long)s, (long)WSAGetLastError());
    }
    return rc;
}
static int (WSAAPI *rSend)(int, const char *, int, int);
static int WSAAPI hSend(int s, const char *buf, int len, int flags) {
    int rc = rSend(s, buf, len, flags);
    logFirstBytes("send", s, buf, len);
    return rc;
}
static SOCKET (WSAAPI *rWsaSocketW)(int, int, int, void *, unsigned, unsigned);
static SOCKET WSAAPI hWsaSocketW(int af, int type, int proto, void *pi, unsigned grp, unsigned flags) {
    SOCKET s = rWsaSocketW(af, type, proto, pi, grp, flags);
    if (s != INVALID_SOCKET && af == AF_INET) {
        char mod[MAX_PATH] = ""; HMODULE m;
        if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                               (LPCSTR)__builtin_return_address(0), &m)) GetModuleFileNameA(m, mod, sizeof mod);
        if (strstr(mod, "nakama-cpp")) {
            trackSocket(s);
            logf_("nakama socket created s=%lld type=%d (tracked for firstbytes)\n", (long long)s, type);
        }
    }
    return s;
}

/* ---- offline: rewrite the raw-socket port nakama-cpp dials -------------------------------------- */
/* The realtime socket calls connect() with the live cloud's port (443); our backend listens on the
   configured one. The DNS hooks above land the address on the backend; this rewrites the port too.
   Observed 2026-12-22: nakama-cpp.dll has NO connect import (only WSASocketW/WSASend/WSARecv), so the
   dial comes from whichever host module owns the transport — a caller-name filter alone never fired.
   Rule: rewrite any TCP connect aimed at the backend host (whatever the port), plus any dial from
   nakama-cpp itself; log the caller so the next playtest shows who dials. */
static int (WSAAPI *rSocketConnect)(int, const struct sockaddr *, int);
static int (WSAAPI *rWsaConnect)(int, const struct sockaddr *, int, void *, void *, void *, void *);
/* Shared dial gate: log every TCP connect, rewrite cloud-port dials to the backend. `ret` is the
 * caller's return address so the calling module can be named. Returns 1 with `out` filled when the
 * port was rewritten, 0 to pass through untouched, -1 to refuse the dial outright. */
static int gateConnect(int s, const struct sockaddr *sa, int len, LPCSTR ret, struct sockaddr *out) {
    if (!offline || !sa || sa->sa_family != AF_INET || len < (int)sizeof(struct sockaddr_in)) return 0;
    struct sockaddr_in in; memcpy(&in, sa, sizeof in);
    char ip[INET_ADDRSTRLEN] = "";
    inet_ntop(AF_INET, &in.sin_addr, ip, sizeof ip);
    unsigned want = ntohs(in.sin_port);
    char mod[MAX_PATH] = ""; HMODULE m;
    if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, ret, &m))
        GetModuleFileNameA(m, mod, sizeof mod);
    int from_nakama = strstr(mod, "nakama-cpp") != NULL;
    logf_("connect from %s %s:%u\n", mod[0] ? mod : "?", ip, want);
    if (from_nakama || want == (unsigned)standinPort ||
        (!strcmp(ip, backendHost) && (want == 443 || want == 80))) trackSocket(s);
    /* Only the cloud's ports (443/80) or nakama-cpp itself get rewritten; pgos's own loopback
       probes on random ephemeral ports pass through untouched (2026-12-22: rewriting them
       sent them to the backend, which closed them with no bytes, breaking the probe). */
    if (want != (unsigned)standinPort &&
        (from_nakama || (!strcmp(ip, backendHost) && (want == 443 || want == 80)))) {
        logf_("nakama socket connect :%u -> :%u (from %s)\n", want, (unsigned)standinPort, mod[0] ? mod : "?");
        in.sin_port = htons((u_short)standinPort);
        memcpy(out, &in, sizeof in);
        return 1;
    }
    /* Offline promise on the IP side too: the DNS hooks block live names, but a caller that cached
       an address (or resolved through a path the hooks miss) can still dial the live service by
       number. Refuse every non-loopback dial that isn't the configured backend, and name the caller.
       (2026-12-22 external trace: a client resolved the live Nakama host to a number, then connected
       by number, walking past the name block; the trampoline is off by default, so cached connect
       pointers must still be caught by the IAT/GetProcAddress gate this runs in.) */
    if (strcmp(ip, "127.0.0.1") != 0 && strncmp(ip, "127.", 4) != 0 && _stricmp(ip, backendHost)) {
        logf_("blocked connect %s:%u from %s\n", ip, want, mod[0] ? mod : "?");
        return -1;
    }
    return 0;
}
static int WSAAPI hSocketConnect(int s, const struct sockaddr *sa, int len) {
    struct sockaddr_in rw;
    /* 2026-12-22: a dead run showed `call *rSocketConnect` jumping to a scribbled pointer; log the
       value so the next trace says whether the global or the callee is the corrupt one. */
    logf_("dial connect real=%p\n", (void *)rSocketConnect);
    int rc = gateConnect(s, sa, len, (LPCSTR)__builtin_return_address(0), (struct sockaddr *)&rw);
    if (rc == 1) return rSocketConnect(s, (struct sockaddr *)&rw, len);
    if (rc < 0) { WSASetLastError(WSAECONNREFUSED); return SOCKET_ERROR; }
    return rSocketConnect(s, sa, len);
}
static int WSAAPI hWsaConnect(int s, const struct sockaddr *sa, int len, void *cd, void *cd2, void *sq, void *gq) {
    struct sockaddr_in rw;
    logf_("dial WSAConnect real=%p\n", (void *)rWsaConnect);
    int rc = gateConnect(s, sa, len, (LPCSTR)__builtin_return_address(0), (struct sockaddr *)&rw);
    if (rc == 1) return rWsaConnect(s, (struct sockaddr *)&rw, len, cd, cd2, sq, gq);
    if (rc < 0) { WSASetLastError(WSAECONNREFUSED); return SOCKET_ERROR; }
    return rWsaConnect(s, sa, len, cd, cd2, sq, gq);
}

/* ---- exit watcher ------------------------------------------------------------------------------- */
/* The 2026-12-22 dead runs end with exit code 5 and NO wine stderr line: no unhandled-exception
   report, so somebody ends the process deliberately (ExitProcess/TerminateProcess) or crashes in a
   way wine never reports. Hook both, name the calling module, then pass through unchanged. */
static void (WINAPI *rExitProcess)(UINT);
static BOOL (WINAPI *rTerminateProcess)(HANDLE, UINT);
static void logKiller(const char *what, UINT code) {
    void *ret = (void *)__builtin_return_address(0);
    char mod[MAX_PATH] = ""; HMODULE m;
    if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, ret, &m))
        GetModuleBaseNameA(m, NULL, mod, sizeof mod);
    logf_("%s(%u) from %s +0x%llx\n", what, code, mod[0] ? mod : "?", (unsigned long long)(uintptr_t)ret);
}
static void WINAPI hExitProcess(UINT code) {
    logKiller("ExitProcess", code);
    if (rExitProcess) rExitProcess(code);
}
static BOOL WINAPI hTerminateProcess(HANDLE h, UINT code) {
    logKiller("TerminateProcess", code);
    return rTerminateProcess ? rTerminateProcess(h, code) : FALSE;
}

typedef struct { const char *dll, *name; void *hook; void **real; } Hook;
static Hook HOOKS[];
#define WS_ORD_MAX 512
static int wsOrdHook[WS_ORD_MAX]; /* ordinal -> HOOKS index + 1, 0 = none */
/* reverse name map: every ws2_32 export's function address -> its export name. An IAT slot is
   hooked by the NAME OF THE ADDRESS THE LOADER ACTUALLY BOUND into it, so ordinal-number
   disagreements between the Windows link-time table and Wine's export ordinals can't cause
   wrong-function patches (that crash, 2026-12-22) and aliased/ordinal binds still get caught. */
#define WS_NAME_MAX 2048
static ULONG_PTR wsNameAddr[WS_NAME_MAX];
static const char *wsNameStr[WS_NAME_MAX];
static int wsNameN;

/* nakama-cpp resolves connect/getaddrinfo at RUNTIME via GetProcAddress (the strings are in the DLL but
   the imports are not — objdump-proven 2026-12-22), so IAT hooks never see those calls. Hook
   GetProcAddress itself and hand back our wrappers for the names we care about. */
static FARPROC (WINAPI *rGetProcAddress)(HMODULE, LPCSTR);
static FARPROC WINAPI hGetProcAddress(HMODULE h, LPCSTR name) {
    /* The loader hands ordinals as small integers cast to pointers (MAKEINTRESOURCE); only
       real string pointers may be name-compared. Crash 2026-12-22: reading 0x1 in _stricmp. */
    if (offline && name && (size_t)name >= 0x10000) {
        if (!_stricmp(name, "connect") && rSocketConnect) {
            logf_("GetProcAddress(%s) -> hooked\n", name);
            return (FARPROC)hSocketConnect;
        }
        if (!_stricmp(name, "WSAConnect") && rWsaConnect) {
            logf_("GetProcAddress(%s) -> hooked\n", name);
            return (FARPROC)hWsaConnect;
        }
        if (!_stricmp(name, "ExitProcess") && rExitProcess) {
            logf_("GetProcAddress(%s) -> hooked\n", name);
            return (FARPROC)hExitProcess;
        }
        if (!_stricmp(name, "TerminateProcess") && rTerminateProcess) {
            logf_("GetProcAddress(%s) -> hooked\n", name);
            return (FARPROC)hTerminateProcess;
        }
        if (!_stricmp(name, "WSASend") && rWsaSend) return (FARPROC)hWsaSend;
        if (!_stricmp(name, "send") && rSend) return (FARPROC)hSend;
        if (!_stricmp(name, "WSASocketW") && rWsaSocketW) return (FARPROC)hWsaSocketW;
        if (!_stricmp(name, "getaddrinfo") && rGetAddrInfo) return (FARPROC)hGetAddrInfo;
        if (!_stricmp(name, "GetAddrInfoW") && rGetAddrInfoW) return (FARPROC)hGetAddrInfoW;
        if (!_stricmp(name, "GetAddrInfoExW") && rGetAddrInfoExW) return (FARPROC)hGetAddrInfoExW;
        if (!_stricmp(name, "gethostbyname") && rGetHostByName) return (FARPROC)hGetHostByName;
    } else if (offline && name && (size_t)name < 0x10000) {
        /* Ordinal request (MAKEINTRESOURCE cast to a pointer): a runtime ordinal GetProcAddress
           would otherwise hand back the real connect and bypass every hook. */
        size_t ord = (size_t)name;
        if (ord < WS_ORD_MAX && wsOrdHook[ord] > 0) {
            logf_("GetProcAddress(ord %u) -> hooked\n", (unsigned)ord);
            return (FARPROC)HOOKS[wsOrdHook[ord] - 1].hook;
        }
    }
    return rGetProcAddress ? rGetProcAddress(h, name) : NULL;
}

/* ---- import table patching ----------------------------------------------------------------------- */
/* nakama-cpp imports connect by ORDINAL (getaddrinfo by name), so the name-resolved address match
   below can't see it. Build ordinal->hook from ws2_32's own export dir at init so patchModule can
   patch ordinal slots too (crash-proof: only the hooked functions' ordinals are matched). */
static Hook HOOKS[] = {
    { "winhttp.dll", "WinHttpConnect", hConnect, (void **)&rConnect },
    { "winhttp.dll", "WinHttpOpenRequest", hOpenRequest, (void **)&rOpenRequest },
    { "winhttp.dll", "WinHttpAddRequestHeaders", hAddHeaders, (void **)&rAddHeaders },
    { "winhttp.dll", "WinHttpSendRequest", hSendRequest, (void **)&rSendRequest },
    { "winhttp.dll", "WinHttpWriteData", hWriteData, (void **)&rWriteData },
    { "winhttp.dll", "WinHttpReceiveResponse", hReceiveResponse, (void **)&rReceiveResponse },
    { "winhttp.dll", "WinHttpReadData", hReadData, (void **)&rReadData },
    { "winhttp.dll", "WinHttpSetStatusCallback", hSetCallback, (void **)&rSetCallback },
    { "winhttp.dll", "WinHttpCloseHandle", hCloseHandle, (void **)&rCloseHandle },
    { "winhttp.dll", "WinHttpSetOption", hSetOption, (void **)&rSetOption },
    { "ws2_32.dll", "getaddrinfo", hGetAddrInfo, (void **)&rGetAddrInfo },
    { "ws2_32.dll", "GetAddrInfoW", hGetAddrInfoW, (void **)&rGetAddrInfoW },
    { "ws2_32.dll", "GetAddrInfoExW", hGetAddrInfoExW, (void **)&rGetAddrInfoExW },
    { "ws2_32.dll", "gethostbyname", hGetHostByName, (void **)&rGetHostByName },
    { "ws2_32.dll", "connect", hSocketConnect, (void **)&rSocketConnect },
    { "ws2_32.dll", "WSAConnect", hWsaConnect, (void **)&rWsaConnect },
    { "ws2_32.dll", "WSASend", hWsaSend, (void **)&rWsaSend },
    { "ws2_32.dll", "send", hSend, (void **)&rSend },
    { "ws2_32.dll", "WSASocketW", hWsaSocketW, (void **)&rWsaSocketW },
    { "kernel32.dll", "GetProcAddress", hGetProcAddress, (void **)&rGetProcAddress },
    { "kernel32.dll", "ExitProcess", hExitProcess, (void **)&rExitProcess },
    { "kernel32.dll", "TerminateProcess", hTerminateProcess, (void **)&rTerminateProcess },
};
#define NHOOKS (int)PVE_COUNT(HOOKS)

static void mapWsOrdinals(HMODULE ws) {
    if (!ws) return;
    unsigned char *b = (unsigned char *)ws;
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)b;
    if (dos->e_magic != IMAGE_DOS_SIGNATURE) return;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(b + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY ed = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXPORT];
    if (!ed.VirtualAddress) return;
    IMAGE_EXPORT_DIRECTORY *e = (IMAGE_EXPORT_DIRECTORY *)(b + ed.VirtualAddress);
    const DWORD *nameRvas = (const DWORD *)(b + e->AddressOfNames);
    for (DWORD i = 0; i < e->NumberOfNames; i++) {
        const char *name = (const char *)(b + nameRvas[i]);
        WORD ord = ((WORD *)(b + e->AddressOfNameOrdinals))[i];
        if (ord < e->NumberOfFunctions && wsNameN < WS_NAME_MAX) {
            const DWORD *funcRvas = (const DWORD *)(b + e->AddressOfFunctions);
            wsNameAddr[wsNameN] = (ULONG_PTR)(b + funcRvas[ord]);
            wsNameStr[wsNameN] = name;
            wsNameN++;
        }
        if (ord >= WS_ORD_MAX) continue;
        for (int h = 0; h < NHOOKS; h++)
            if (!_stricmp(HOOKS[h].dll, "ws2_32.dll") && !_stricmp(name, HOOKS[h].name)) {
                wsOrdHook[ord] = h + 1;
                logf_("ws ord %u = %s\n", (unsigned)ord, name);
            }
    }
}

static int patchModule(HMODULE m) {
    unsigned char *b = (unsigned char *)m;
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)b;
    if (dos->e_magic != IMAGE_DOS_SIGNATURE) return 0;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(b + dos->e_lfanew);
    IMAGE_DATA_DIRECTORY dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress) return 0;
    int n = 0;
    for (IMAGE_IMPORT_DESCRIPTOR *d = (IMAGE_IMPORT_DESCRIPTOR *)(b + dir.VirtualAddress); d->Name; d++) {
        const char *dll = (char *)(b + d->Name);
        if (_stricmp(dll, "winhttp.dll") && _stricmp(dll, "ws2_32.dll") && _stricmp(dll, "kernel32.dll")) continue;
        if (!d->OriginalFirstThunk) continue;
        IMAGE_THUNK_DATA *names = (IMAGE_THUNK_DATA *)(b + d->OriginalFirstThunk);
        IMAGE_THUNK_DATA *iat = (IMAGE_THUNK_DATA *)(b + d->FirstThunk);
        /* Matched by the resolved address, not the name: ws2_32 is often imported by ordinal. */
        int isWs = _stricmp(dll, "ws2_32.dll") == 0;
        char modp[MAX_PATH] = ""; GetModuleFileNameA(m, modp, sizeof modp);
        int suspect = strstr(modp, "nakama") != NULL || strstr(modp, "RaidGame-Win64-Shipping") != NULL;
        for (; names->u1.AddressOfData; names++, iat++) {
            /* NOTE: no ordinal-slot patching by NUMBER here. The ordinal numbers inside a linked DLL
               refer to the export table of the ws2_32 it was LINKED against (Windows), and Wine's
               ordinal table need not agree — patching by number replaced wrong functions and crashed
               the game at realtime init (2026-12-22). For ws2_32 we instead match the slot by the
               FUNCTION ADDRESS the loader actually bound (identity map from the export table). */
            if (isWs) {
                int hit = 0;
                for (int a = 0; a < wsNameN; a++) if (wsNameAddr[a] == (ULONG_PTR)iat->u1.Function) {
                    hit = 1;
                    for (int h = 0; h < NHOOKS; h++)
                        if (!_stricmp(HOOKS[h].dll, "ws2_32.dll") && !_stricmp(wsNameStr[a], HOOKS[h].name)
                            && (ULONG_PTR)HOOKS[h].hook != (ULONG_PTR)iat->u1.Function) {
                            DWORD prot;
                            if (VirtualProtect(&iat->u1.Function, sizeof(void *), PAGE_READWRITE, &prot)) {
                                iat->u1.Function = (ULONG_PTR)HOOKS[h].hook;
                                VirtualProtect(&iat->u1.Function, sizeof(void *), prot, &prot);
                                n++;
                                logf_("wsname-patched %s\n", HOOKS[h].name);
                            }
                        }
                    break;
                }
                if (!hit && suspect)
                    logf_("ws-slot-unmatched addr=%llx in %s\n", (unsigned long long)iat->u1.Function, modp);
                continue;
            }
            for (int i = 0; i < NHOOKS; i++) if (*HOOKS[i].real && (void *)iat->u1.Function == *HOOKS[i].real) {
                DWORD prot;
                if (!VirtualProtect(&iat->u1.Function, sizeof(void *), PAGE_READWRITE, &prot)) continue;
                iat->u1.Function = (ULONG_PTR)HOOKS[i].hook;
                VirtualProtect(&iat->u1.Function, sizeof(void *), prot, &prot);
                n++;
                logf_("iat-patched %s via %s\n", HOOKS[i].name, dll);
            }
        }
    }
    return n;
}

/* ---- inline trampoline on the real ws2_32 dial functions -------------------------------------- */
/* The 2026-12-22 stall showed nakama resolving the nakama host through our getaddrinfo hook but
   never reaching ANY hooked dial path: a connect pointer cached during module load (before the
   IAT/GetProcAddress hooks were in place) bypasses them all, and the cloud-port dial (443) then
   RSTs invisibly. Patch the REAL functions' first instructions too, so every caller — cached
   pointer or not — lands in the gate. Stolen bytes are replayed from a VirtualAlloc cave so the
   detour can still reach the original. */
static void *trampCave;
static DWORD trampUsed;
/* copyLen MUST be a whole-instruction boundary >= 12 (prologues verified against the on-disk
 * ws2_32.dll with objdump: connect=12, WSAConnect=13 — a 12-byte window there splits the 5-byte
 * lea at +8 and the cave replay died on the first WSAConnect call, 2026-12-22). Overwriting
 * exactly copyLen bytes keeps the instruction at target+copyLen intact for the jmp-back. */
static void *installInlineHook(void *target, void *detour, int copyLen) {
    if (!target || !detour || copyLen < 12 || copyLen > 14) return NULL;
    unsigned char orig[16];
    memcpy(orig, target, (size_t)copyLen);
    DWORD old = 0;
    if (!VirtualProtect(target, 16, PAGE_EXECUTE_READWRITE, &old)) return NULL;
    unsigned char *slot = (unsigned char *)trampCave + trampUsed;
    trampUsed += 32;
    memcpy(slot, orig, (size_t)copyLen);
    int rel = (int)((size_t)((char *)target + copyLen) - (size_t)(slot + copyLen + 5));
    slot[copyLen] = 0xE9; memcpy(slot + copyLen + 1, &rel, 4);
    unsigned char *p = (unsigned char *)target;
    p[0] = 0x48; p[1] = 0xB8; memcpy(p + 2, &detour, 8); p[10] = 0xFF; p[11] = 0xE0;
    for (int i = 12; i < copyLen; i++) p[i] = 0x90;
    VirtualProtect(target, 16, old, &old);
    char hx[64] = "";
    for (int i = 0; i < copyLen; i++) sprintf(hx + strlen(hx), "%02x", orig[i]);
    logf_("tramp %s: target=%p detour=%p slot=%p copyLen=%d stolen=%s\n",
          detour == (void *)hWsaConnect ? "wsa" : "conn", target, detour, slot, copyLen, hx);
    return slot;
}

/* ---- pgos probe: kick PersistentConn::Impl::Start directly --------------------------------------
   Offline the dll's auth -> gate -> Start chain never fires the /auth/get_gme_ticket hop, so the
   social chrome (rail / region list / invites) never settles. Opt-in via bridge\pgos_probe: once
   the SDK singleton (module RVA 0x13195f8) reports initialized (+0x78 == 1) with a non-null
   PersistentConn pair (+0x38), call the dll's own wrapper FUN_1807b37c0 (*pc -> Start(impl,
   from_auth)) and log what we read. Ground truth for whether ticket HTTP + /wsproxy WS work once
   Start is kicked; the stand-in answers those endpoints. */
static int pgos_probe_on = 0;
static HMODULE pgos_mod = NULL;
static int pgos_probe_logged = 0;
static DWORD pgos_probe_at = 0;
static int pgos_probe_done = 0;
static void pgos_probe_tick(void) {
    if (!pgos_probe_on || pgos_probe_done) return;
    if (!pgos_mod) pgos_mod = GetModuleHandleA("pgos_client.dll");
    if (!pgos_mod) return;
    char *base = (char *)pgos_mod;
    unsigned long long sing = *(unsigned long long *)(base + 0x13195f8);
    void *pcp = sing ? *(void **)(sing + 0x38) : NULL;
    void *impl = pcp ? *(void **)pcp : NULL;
    unsigned char init = sing ? *(unsigned char *)(sing + 0x78) : 0;
    if (!pgos_probe_logged && sing) {
        pgos_probe_logged = 1;
        logf_("pgos probe: sing=%llx init=%u pc=%p impl=%p\n", sing, init, pcp, impl);
    }
    if (init && pcp && impl && !pgos_probe_at) pgos_probe_at = GetTickCount() + 15000;
    if (pgos_probe_at && GetTickCount() >= pgos_probe_at) {
        pgos_probe_done = 1;
        /* Stepwise replica of the gate's (FUN_180327d20) success path with per-step logging:
           the monolithic gate call unwound the process (exit 5) with both param_1 variants, so
           the steps pinpoint which setter dies — or whether Start itself is the issue. Session
           struct fields point at static strings so misreads stay safe. */
        unsigned long long holder = *(unsigned long long *)(sing + 8);
        void (*st1)(void *, char) = (void (*)(void *, char))(base + 0x335010);
        void (*st2)(void *) = (void (*)(void *))(base + 0x330cb0);
        void (*st3)(void *, void *) = (void (*)(void *, void *))(base + 0x3309a0);
        void (*st4)(void *) = (void (*)(void *))(base + 0x3305a0);
        void (*st5)(void *, void *) = (void (*)(void *, void *))(base + 0x331ae0);
        void (*st6)(void *) = (void (*)(void *))(base + 0x334aa0);
        void (*st7)(void *) = (void (*)(void *))(base + 0x334a00);
        void (*wrapper)(void **) = (void (*)(void **))(base + 0x7b37c0);
        static const char pool[] = "1000001\0"
                                   "offline-player-ticket-1\0"
                                   "offline-session-1\0"
                                   "offline-ws-ticket-1\0";
        /* offsets: 0, 8, 32, 50 */
        unsigned char sess[0xc8];
        memset(sess, 0, sizeof sess);
        char *s8 = (char *)pool;                       /* +0x08 */
        char *plat = (char *)pool;                    /* +0x48 */
        char *tick = (char *)pool + 8;                /* +0x58 */
        char *sid = (char *)pool + 32;                /* +0x80 */
        char *ws = (char *)pool + 50;                 /* +0xa0 */
        memcpy(sess + 0x08, &s8, 8);
        memcpy(sess + 0x48, &plat, 8);
        memcpy(sess + 0x58, &tick, 8);
        memcpy(sess + 0x80, &sid, 8);
        memcpy(sess + 0xa0, &ws, 8);
        /* LOG-ONLY run (2026-12-22 probe run 4): three step/gate call runs died with exit 5 right
           at the kick; before blaming the calls we need to rule out the game dying on its own at
           this point. Dump the holder's vtable/mutex/flag/0x100 slots and call NOTHING. */
        (void)st1; (void)st2; (void)st3; (void)st4; (void)st5; (void)st6; (void)st7; (void)wrapper;
        (void)sess; (void)s8; (void)plat; (void)tick; (void)sid; (void)ws;
        unsigned long long vt = 0, mtx = 0, flg = 0, s100 = 0;
        memcpy(&vt, (char *)holder + 0x00, 8);
        memcpy(&mtx, (char *)holder + 0x70, 8);
        flg = ((unsigned char *)holder)[0xc0];
        memcpy(&s100, (char *)holder + 0x100, 8);
        logf_("pgos probe: inspect holder=%llx vt=%llx mtx=%llx flag=%u s100=%llx (log-only)\n",
              holder, vt, mtx, flg, s100);
        /* The exe walks GetSDKInstance()'s result as an instance vtable (slot 4 = create api-call,
           see slice31). Dump those slots as dll RVAs — read-only, for the pgosproxy milestone-1 RE. */
        unsigned long long vtbase = *(unsigned long long *)sing;
        logf_("pgos probe: inst vtbl=%llx slots:", vtbase);
        for (int i = 0; i < 16; i++) {
            unsigned long long q = 0;
            memcpy(&q, (char *)vtbase + i * 8, 8);
            logf_(" %llx", q ? q - (unsigned long long)base : 0);
        }
        logf_(" (RVAs)\n");
        logf_("pgos probe: done\n");
    }
}

static DWORD WINAPI start(LPVOID p) {
    (void)p;
    /* A hook whose real function wasn't found stays NULL, and patchModule skips NULL ones. */
    HMODULE wh = LoadLibraryA("winhttp.dll"), ws = LoadLibraryA("ws2_32.dll");
    HMODULE k32 = GetModuleHandleA("kernel32.dll");
    for (int i = 0; i < NHOOKS; i++) {
        HMODULE m = ws;
        if (!_stricmp(HOOKS[i].dll, "winhttp.dll")) m = wh;
        else if (!_stricmp(HOOKS[i].dll, "kernel32.dll")) m = k32;
        *HOOKS[i].real = m ? (void *)GetProcAddress(m, HOOKS[i].name) : NULL;
    }
    if (wh) rQueryHeaders = (void *)GetProcAddress(wh, "WinHttpQueryHeaders");
    HMODULE self = NULL;
    /* Without UNCHANGED_REFCOUNT: the extra reference keeps this DLL loaded while its thread runs. */
    if (!GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, (LPCSTR)start, &self)) return 1;
    if (!pve_project_dir(self, project, sizeof project)) return 1; /* nowhere to read flags from: stay out of the way */
    /* The game's own folder (the one holding RaidGame\), from the exe: ...\RaidGame\Binaries\Win64\<exe>. */
    char game[MAX_PATH] = "";
    DWORD gl = GetModuleFileNameA(NULL, game, sizeof game);
    if (!gl || gl >= sizeof game) return 1;
    for (int up = 0; up < 4; up++) { char *s = strrchr(game, '\\'); if (s) s[up == 3 ? 1 : 0] = 0; }
    size_t gameLen = strlen(game);
    char name[MAX_PATH] = "(off)", flag[MAX_PATH];
    offline = at(flag, sizeof flag, "bridge\\offline_backend") && GetFileAttributesA(flag) != INVALID_FILE_ATTRIBUTES;
    if (at(flag, sizeof flag, "bridge\\capture_on") && GetFileAttributesA(flag) != INVALID_FILE_ATTRIBUTES) {
        time_t t = time(NULL);
        struct tm *tm = localtime(&t);
        char stamp[64];
        if (tm && strftime(stamp, sizeof stamp, "capture\\winhttp-%Y%m%d-%H%M%S.jsonl", tm) && at(name, sizeof name, stamp))
            out = fopen(name, "ab");
    }
    if (at(flag, sizeof flag, "capture\\pvenet.log")) dbg = fopen(flag, "a");
    mapWsOrdinals(ws); /* after dbg is open so the ordinal map lands in pvenet.log */
    /* OFF by default: the trampoline writes an inline jump into the real ws2_32 entries, and the
       Denuvo runtime's integrity scan detects exactly that and ends the game (2026-12-22 playtests:
       every trampoline run died with a silent exit 5, every run without one survived). Enable with
       bridge\tramp_on only on a build where Denuvo is not watching. */
    int tramp_on = at(flag, sizeof flag, "bridge\\tramp_on") && GetFileAttributesA(flag) != INVALID_FILE_ATTRIBUTES;
    pgos_probe_on = at(flag, sizeof flag, "bridge\\pgos_probe") && GetFileAttributesA(flag) != INVALID_FILE_ATTRIBUTES;
    if (pgos_probe_on) logf_("pgos probe enabled\n");
    trampCave = tramp_on ? VirtualAlloc(NULL, 256, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) : NULL;
    if (trampCave && rSocketConnect) {
        void *t = installInlineHook(rSocketConnect, hSocketConnect, 12);
        if (t) { rSocketConnect = (int (WSAAPI *)(int, const struct sockaddr *, int))t; logf_("trampoline connect installed\n"); }
        else logf_("trampoline connect FAILED\n");
    }
    if (trampCave && rWsaConnect) {
        void *t = installInlineHook(rWsaConnect, hWsaConnect, 13);
        if (t) { rWsaConnect = (int (WSAAPI *)(int, const struct sockaddr *, int, void *, void *, void *, void *))t; logf_("trampoline WSAConnect installed\n"); }
        else logf_("trampoline WSAConnect FAILED\n");
    }
    char bpath[MAX_PATH];
    if (at(bpath, sizeof bpath, "bridge\\backend.txt")) {
        FILE *bf = fopen(bpath, "r");
        if (bf) {
            char line[HOST_LEN + 64] = "";
            if (fgets(line, sizeof line, bf)) {
                char *nl = strchr(line, '\n'); if (nl) *nl = 0;
                char *colon = strrchr(line, ':');
                if (colon) { *colon = 0; int p = atoi(colon + 1); if (p > 0 && p < 65536) standinPort = (INTERNET_PORT)p; }
                if (line[0]) {
                    strncpy(backendHost, line, sizeof backendHost - 1);
                    backendHost[sizeof backendHost - 1] = 0;
                    MultiByteToWideChar(CP_UTF8, 0, backendHost, -1, backendHostW, sizeof backendHostW / sizeof backendHostW[0]);
                }
            }
            fclose(bf);
        }
    }
    char portEnv[16];
    DWORD pl = GetEnvironmentVariableA("PVE_standinPort", portEnv, sizeof portEnv);
    if (pl && pl < sizeof portEnv) { int p = atoi(portEnv); if (p > 0 && p < 65536) standinPort = (INTERNET_PORT)p; }
    DWORD rl = GetEnvironmentVariableA("PVE_realtimePort", portEnv, sizeof portEnv);
    if (rl && rl < sizeof portEnv) { int p = atoi(portEnv); if (p > 0 && p < 65536) realtimePort = p; }
    if (offline) logf_("nakama -> backend %s:%u\n", backendHost, (unsigned)standinPort);
    else logf_("nakama -> live\n");
    /* Modules can load later (and the game may load nakama-cpp on demand): re-scan every few seconds. */
    for (int round = 0; ; round++) {
        HMODULE mods[MAX_MODULES]; DWORD need = 0;
        if (EnumProcessModules(GetCurrentProcess(), mods, sizeof mods, &need)) {
            DWORD count = need / sizeof(HMODULE);
            if (count > MAX_MODULES) count = MAX_MODULES; /* need is the full count even when mods was too small */
            for (DWORD i = 0; i < count; i++) {
                if (mods[i] == self || mods[i] == wh || mods[i] == ws) continue;
                /* Only the game's own folder: never touch anti-cheat or other third-party injected modules. */
                char path[MAX_PATH];
                if (!GetModuleFileNameA(mods[i], path, sizeof path)) continue; /* unloaded since EnumProcessModules */
                if (_strnicmp(path, game, gameLen) || strstr(path, "AntiCheat") || strstr(path, "Denuvo")) continue;
                int n = patchModule(mods[i]);
                if (n) logf_("hooked %d winhttp/ws2_32 imports in %s\n", n, path);
            }
        }
        if (round == 0) logf_("logging to %s\n", name);
        pgos_probe_tick();
        Sleep(RESCAN_MS);
    }
    return 0;
}

BOOL WINAPI DllMain(HINSTANCE h, DWORD why, LPVOID r) {
    (void)h; (void)r;
    if (why == DLL_PROCESS_ATTACH) {
        InitializeCriticalSection(&lock);
        HANDLE t = CreateThread(NULL, 0, start, NULL, 0, NULL);
        if (t) CloseHandle(t); /* the thread runs for the life of the process; nothing waits on it */
    }
    return TRUE;
}
