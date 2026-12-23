// Native-door proof-of-concept: the smallest CppUserModBase mod that touches a
// live UE object from native code. If UE4SS loads this and the log shows the
// object name, the object-bound Lua glue has a native destination.
// API vintage pinned to the shipped loader: UE4SS v3.0.1 Beta #0 (d935b5b) —
// on_unreal_init is a virtual override at that vintage (no register_* hook).
#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/UObjectGlobals.hpp>
#include <Unreal/UObject.hpp>

using namespace RC;
using namespace RC::Unreal;

class PveNativeSpike : public CppUserModBase {
public:
    PveNativeSpike() : CppUserModBase() {
        ModName = STR("PveNativeSpike");
        ModVersion = STR("0.1");
        ModDescription = STR("native door proof-of-concept");
    }

    auto on_unreal_init() -> void override {
        auto* obj = UObjectGlobals::StaticFindObject<UObject*>(nullptr, nullptr, L"/Script/CoreUObject.Object");
        // Pre-formatted + argless send: MSVC 14.52 consteval rejects std::format(wstring_view, args)
        std::wstring line = L"SPIKE: object name = " + (obj ? obj->GetFullName() : std::wstring(L"<null>"));
        Output::send<LogLevel::Verbose>(line);
    }
};

#define PVE_SPIKE_API __declspec(dllexport)
extern "C" {
PVE_SPIKE_API CppUserModBase* start_mod() { return new PveNativeSpike(); }
PVE_SPIKE_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}