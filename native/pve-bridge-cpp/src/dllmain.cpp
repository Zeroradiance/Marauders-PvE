// The PvE mod's C++ half: a UE4SS mod that loads pve_mod.dll (Rust) and gives it pve_abi.h. All logic is in Rust.
#include <string>
#include <vector>
#include <windows.h>

#include <Mod/CppUserModBase.hpp>
#include <Unreal/Hooks.hpp>
#include <Unreal/NameTypes.hpp>
#include <Unreal/UFunction.hpp>
#include <Unreal/UObject.hpp>

#include "calls.hpp"
#include "dump.hpp"

using namespace RC;
using namespace RC::Unreal;

namespace
{
    struct Watch
    {
        FName class_name;
        FName function_name;
    };
    std::vector<Watch> watches; // ids are index + 1; filled only during pve_mod_init
    PveModEvent on_event = nullptr;
    bool initialising = false;
    std::wstring mod_folder; // where main.dll is

    void api_log(PveStr line) { pve::log_line(pve::widen(line)); }

    uint32_t api_watch(PveStr class_name, PveStr function_name)
    {
        if (!initialising) return 0;
        watches.push_back({FName(pve::widen(class_name).c_str(), FNAME_Add),
                           FName(pve::widen(function_name).c_str(), FNAME_Add)});
        return static_cast<uint32_t>(watches.size());
    }

    const PveApi api{PVE_ABI_VERSION, api_log, pve::find_object, pve::call, api_watch};

    // every ProcessEvent in the game passes here: integer name compares only, no strings, no searches
    void before_process_event(UObject* context, UFunction* function, void*)
    {
        thread_local bool inside = false;
        if (inside || !context || !function) return;
        const FName name = function->GetNamePrivate();
        for (size_t i = 0; i < watches.size(); ++i)
        {
            if (!(watches[i].function_name == name)) continue;
            UObject* owner = function->GetOuterPrivate();
            if (!owner || !(watches[i].class_name == owner->GetNamePrivate())) continue;
            if (context->HasAnyFlags(RF_ClassDefaultObject)) return;
            inside = true;
            static bool dumped = false;
            if (!dumped)
            {
                dumped = true;
                pve::dump_functions_if_asked(mod_folder);
            }
            on_event(static_cast<uint32_t>(i + 1), reinterpret_cast<PveObj>(context));
            inside = false;
            return;
        }
    }

    // the folder main.dll was loaded from
    std::wstring dll_folder()
    {
        HMODULE module = nullptr;
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           reinterpret_cast<LPCWSTR>(&dll_folder), &module);
        std::wstring path(32768, L'\0');
        path.resize(GetModuleFileNameW(module, path.data(), static_cast<DWORD>(path.size())));
        return path.substr(0, path.find_last_of(L"\\/"));
    }

    std::string narrow(const std::wstring& text)
    {
        const int n = WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr);
        std::string out(n, '\0');
        WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), out.data(), n, nullptr, nullptr);
        return out;
    }

    void start_rust()
    {
        mod_folder = dll_folder();
        const std::wstring& folder = mod_folder;
        HMODULE rust = LoadLibraryW((folder + L"\\pve_mod.dll").c_str());
        if (!rust)
        {
            pve::log_line(L"pve_mod.dll is missing or will not load: the mod is off");
            return;
        }
        auto init = reinterpret_cast<PveModInit>(GetProcAddress(rust, "pve_mod_init"));
        on_event = reinterpret_cast<PveModEvent>(GetProcAddress(rust, "pve_mod_event"));
        if (!init || !on_event)
        {
            pve::log_line(L"pve_mod.dll has no pve_mod_init/pve_mod_event: the mod is off");
            return;
        }
        const std::string dir = narrow(folder);
        initialising = true;
        const int32_t status = init(&api, PveStr{dir.data(), dir.size()});
        initialising = false;
        if (status != 0 || watches.empty())
        {
            pve::log_line(L"pve_mod.dll did not start (a stale build?): the mod is off");
            return;
        }
        Hook::RegisterProcessEventPreCallback(before_process_event);
        pve::log_line(L"loaded");
    }
}

class PvEMod : public CppUserModBase
{
  public:
    PvEMod()
    {
        ModName = STR("PvEMod");
        ModVersion = STR("0.1");
        ModDescription = STR("Marauders PvE: the Rust mod");
        ModAuthors = STR("Marauders-PvE");
    }

    auto on_unreal_init() -> void override
    {
        static bool started = false;
        if (!started)
        {
            started = true;
            start_rust();
        }
    }
};

extern "C"
{
    __declspec(dllexport) CppUserModBase* start_mod() { return new PvEMod(); }
    __declspec(dllexport) void uninstall_mod(CppUserModBase* mod) { delete mod; }
}
