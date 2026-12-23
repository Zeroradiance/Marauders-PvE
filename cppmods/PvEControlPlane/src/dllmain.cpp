// Native UE4SS C++ mod — the control-plane spike (docs/NATIVE-CONTROL-PLANE.md).
// Exports the shape UE4SS loads: start_mod()/uninstall_mod() returning a
// CppUserModBase subclass. Lifecycle events append a line to a log file next to
// the game so "it loaded" is provable without the UE4SS logger.
#include <algorithm>
#include <fstream>
#include <string>

// UE4SS's own headers miss <algorithm>; pulled in above before they load.
#include <Mod/CppUserModBase.hpp>

namespace
{
    void bridge_log(const std::string& line)
    {
        // Best-effort append into the game's working directory; missing folder
        // must never crash the game.
        std::ofstream out("pvecp_native.log", std::ios::app);
        if (!out) { return; }
        out << line << "\n";
    }
}

class PvEControlPlaneMod : public RC::CppUserModBase
{
public:
    PvEControlPlaneMod() : RC::CppUserModBase()
    {
        ModName = STR("PvEControlPlane");
        ModVersion = STR("0.1");
        ModDescription = STR("Native control-plane spike (hello world)");
        ModAuthors = STR("Zeroradiance");
        bridge_log("ctor");
    }

    ~PvEControlPlaneMod() override = default;

    auto on_dll_load(StringViewType dll_name) -> void override
    {
        bridge_log("on_dll_load");
    }

    auto on_program_start() -> void override
    {
        bridge_log("on_program_start");
    }
};

#define PVE_CP_MOD_API __declspec(dllexport)

extern "C"
{
    PVE_CP_MOD_API RC::CppUserModBase* start_mod()
    {
        return new PvEControlPlaneMod();
    }

    PVE_CP_MOD_API void uninstall_mod(RC::CppUserModBase* mod)
    {
        delete mod;
    }
}