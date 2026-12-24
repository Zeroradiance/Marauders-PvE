/* The interface between the C++ bridge (main.dll) and the Rust mod (pve_mod.dll). Plain C: no C++ types cross it.
   Mirrored in crates/pve-mod/src/abi.rs. Any change raises PVE_ABI_VERSION. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#define PVE_ABI_VERSION 1u

typedef uintptr_t PveObj; /* 0 = none; valid only during the event that is running */
typedef struct { const char* ptr; size_t len; } PveStr; /* UTF-8, not NUL-terminated */

enum { PVE_NONE = 0, PVE_OBJ = 1, PVE_BOOL = 2, PVE_INT = 3, PVE_FLOAT = 4, PVE_STR = 5 };
typedef struct {
    uint32_t kind;
    uint32_t pad;
    union { PveObj obj; int64_t i; double f; PveStr str; } v; /* booleans travel in i */
} PveValue;

enum { PVE_OK = 0, PVE_NO_OBJECT = 1, PVE_NO_FUNCTION = 2, PVE_ARG_COUNT = 3, PVE_ARG_TYPE = 4, PVE_RET_TYPE = 5 };

typedef struct {
    uint32_t version;
    void (*log)(PveStr line);
    PveObj (*find_object)(PveStr path);
    int32_t (*call)(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret);
    uint32_t (*watch)(PveStr class_name, PveStr function_name); /* 0 = failed; only during init */
} PveApi;

/* exported by pve_mod.dll */
typedef int32_t (*PveModInit)(const PveApi* api, PveStr dll_dir); /* 0 = running */
typedef void (*PveModEvent)(uint32_t watch_id, PveObj self);

#ifdef __cplusplus
static_assert(sizeof(PveValue) == 24, "PveValue layout");
#endif
