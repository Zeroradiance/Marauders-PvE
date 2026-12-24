// The object and call half of the bridge (pve_abi.h).
#pragma once
#include <string>

#include <pve_abi.h>

namespace pve
{
    std::wstring widen(PveStr text);
    std::string narrow(const std::wstring& text); // UTF-8
    void log_line(const std::wstring& line);
    PveObj find_object(PveStr path);
    int32_t call(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret);
    int32_t get(PveObj self, PveStr path, PveValue* ret);
    int32_t set(PveObj self, PveStr name, const PveValue* value);
    int32_t name(PveObj self, PveValue* ret);
    uint64_t keep(PveObj self);
    PveObj resolve(uint64_t handle);
}
