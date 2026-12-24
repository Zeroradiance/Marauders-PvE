// The object and call half of the bridge (pve_abi.h).
#pragma once
#include <string>

#include <pve_abi.h>

namespace pve
{
    std::wstring widen(PveStr text);
    void log_line(const std::wstring& line);
    PveObj find_object(PveStr path);
    int32_t call(PveObj self, PveStr function, const PveValue* args, size_t n, PveValue* ret);
}
