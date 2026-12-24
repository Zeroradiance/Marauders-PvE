// The name-to-address list: every reflected native function with its address relative to the exe.
#pragma once
#include <string>

namespace pve
{
    // Once, and only if <project>/bridge/dump_functions.txt exists: writes <project>/bridge/functions.tsv.
    // `dll_dir` holds pveproject.txt.
    void dump_functions_if_asked(const std::wstring& dll_dir);
}
