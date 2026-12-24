/* The interface between the C++ bridge (main.dll) and the Rust mod (pve_mod.dll). Plain C: no C++ types cross it.
   Mirrored in crates/pve-mod/src/abi.rs. Any change raises PVE_ABI_VERSION. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#define PVE_ABI_VERSION 2u

typedef uintptr_t PveObj; /* 0 = none; valid only during the event that is running */
typedef struct { const char* ptr; size_t len; } PveStr; /* UTF-8, not NUL-terminated */

/* VEC2: two floats packed in v.i, x in the low half. PROP: v.prop names a property whose value is copied, structs
   included. A text property takes and returns STR; byte and enum properties take INT. */
enum { PVE_NONE = 0, PVE_OBJ = 1, PVE_BOOL = 2, PVE_INT = 3, PVE_FLOAT = 4, PVE_STR = 5, PVE_VEC2 = 6, PVE_PROP = 7 };
typedef struct { PveObj obj; PveStr path; } PveProp;
typedef struct {
    uint32_t kind;
    uint32_t pad;
    union { PveObj obj; int64_t i; double f; PveStr str; const PveProp* prop; } v; /* booleans travel in i */
} PveValue;

enum { PVE_OK = 0, PVE_NO_OBJECT = 1, PVE_NO_FUNCTION = 2, PVE_ARG_COUNT = 3, PVE_ARG_TYPE = 4, PVE_RET_TYPE = 5 };

typedef struct {
    uint32_t version;
    void (*log)(PveStr line);
    PveObj (*find_object)(PveStr path);
    int32_t (*call)(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret);
    uint32_t (*watch)(PveStr class_name, PveStr function_name); /* 0 = failed; only during init */
    /* `path` may step through structs and objects ("Slot.Padding.Left"). A returned string lives until the next call */
    int32_t (*get)(PveObj self, PveStr path, PveValue* ret);
    int32_t (*set)(PveObj self, PveStr name, const PveValue* value);
    int32_t (*name)(PveObj self, PveValue* ret);
    uint64_t (*keep)(PveObj self);         /* weak handle, 0 = none */
    PveObj (*resolve)(uint64_t handle);    /* 0 once the object died */
} PveApi;

/* exported by pve_mod.dll */
typedef int32_t (*PveModInit)(const PveApi* api, PveStr dll_dir); /* 0 = running */
typedef void (*PveModEvent)(uint32_t watch_id, PveObj self);

#ifdef __cplusplus
static_assert(sizeof(PveValue) == 24, "PveValue layout");
#endif
