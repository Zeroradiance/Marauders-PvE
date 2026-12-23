// Native-door observation spike v2 (hangar lane, MASTER-PLAN item 11).
// Rides the ProcessEvent detour the loader ALREADY installs at startup
// (UnrealInitializer.cpp:485 — HookProcessEvent() must NOT be called again;
// it has no double-install guard). Logs every Ship-related UObject call
// (owner + function) plus a raw out-params hexdump after each call, so when
// the hangar opens we see the game's own GetShips sequence and return shape.
// API vintage pinned to the shipped loader: UE4SS v3.0.1 Beta #0 (d935b5b).
//
// The shipped DLL does NOT export Hook::Register*Callback (Lua binds them
// internally), but it DOES export the callback vectors as data symbols. Their
// element type at this vintage is std::function<void(UObject*,UFunction*,void*)>
// (confirmed against the shipped export table), which differs from what the
// current uf master header claims — so we declare the exported members with
// the shipped types instead of including Hooks.hpp.
// Pre-define the framework Hooks.hpp include guard: its master declares the
// callback vectors with raw function-pointer elements, but the shipped loader
// (d935b5b) holds std::function elements (confirmed against its export table).
// Skipping their declaration and declaring the shipped shape below keeps the
// two from colliding AND keeps our view layout-correct. The pinned UEPseudo
// commit the shipped loader used is no longer publicly fetchable, so master
// with this guard is the closest safe source for the remaining headers.
#ifndef RC_UNREAL_HOOKS_HPP
#define RC_UNREAL_HOOKS_HPP
#endif

#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UObjectGlobals.hpp>
#include <Unreal/UFunction.hpp>

#include <functional>
#include <unordered_map>
#include <vector>

using namespace RC;
using namespace RC::Unreal;

namespace RC::Unreal::Hook {
    struct StaticStorage {
        static __declspec(dllimport) std::vector<std::function<void(UObject*, UFunction*, void*)>> ProcessEventPreCallbacks;
        static __declspec(dllimport) std::vector<std::function<void(UObject*, UFunction*, void*)>> ProcessEventPostCallbacks;
    };
}

// GetFullName once per distinct object, not per ProcessEvent call
// (ProcessEvent fires thousands of times per second; keep the hook thin).
static std::unordered_map<const UFunction*, bool> g_func_interesting{};
static std::unordered_map<const UObject*, bool> g_owner_interesting{};

static auto func_is_ship_related(UFunction* func) -> bool {
    if (func == nullptr) { return false; }
    auto it = g_func_interesting.find(func);
    if (it != g_func_interesting.end()) { return it->second; }
    bool yes = func->GetFullName().find(L"Ship") != std::wstring::npos;
    g_func_interesting.emplace(func, yes);
    return yes;
}

static auto owner_is_ship_widget(UObject* context) -> bool {
    if (context == nullptr) { return false; }
    auto it = g_owner_interesting.find(context);
    if (it != g_owner_interesting.end()) { return it->second; }
    bool yes = context->GetFullName().find(L"ShipManagement") != std::wstring::npos;
    g_owner_interesting.emplace(context, yes);
    return yes;
}

static auto on_process_event_pre(UObject* context, UFunction* func, void* params) -> void {
    (void)params;
    if (!func_is_ship_related(func) && !owner_is_ship_widget(context)) { return; }
    std::wstring line = L"SPIKE2 PRE owner=" + (context ? context->GetFullName() : std::wstring(L"<null>")) + L" func=" + func->GetFullName();
    Output::send<LogLevel::Verbose>(line);
}

static auto on_process_event_post(UObject* context, UFunction* func, void* params) -> void {
    if (params == nullptr) { return; }
    if (!func_is_ship_related(func) && !owner_is_ship_widget(context)) { return; }
    // Raw out-param bytes: the GetShips TArray header + data pointer show up
    // here. Read-only peek, no writes.
    const unsigned char* bytes = static_cast<const unsigned char*>(params);
    static const wchar_t* digits = L"0123456789abcdef";
    std::wstring hex;
    hex.reserve(128);
    for (size_t i = 0; i < 64; ++i) {
        hex.push_back(digits[bytes[i] >> 4]);
        hex.push_back(digits[bytes[i] & 0xF]);
    }
    std::wstring line = L"SPIKE2 POST func=" + func->GetFullName() + L" params=" + hex;
    Output::send<LogLevel::Verbose>(line);
}

class PveNativeSpike : public CppUserModBase {
public:
    PveNativeSpike() : CppUserModBase() {
        ModName = STR("PveNativeSpike");
        ModVersion = STR("0.2");
        ModDescription = STR("native door observation spike");
    }

    auto on_unreal_init() -> void override {
        auto* obj = UObjectGlobals::StaticFindObject<UObject*>(nullptr, nullptr, L"/Script/CoreUObject.Object");
        // Pre-formatted + argless send: MSVC 14.52 consteval rejects std::format(wstring_view, args)
        std::wstring line = L"SPIKE: object name = " + (obj ? obj->GetFullName() : std::wstring(L"<null>"));
        Output::send<LogLevel::Verbose>(line);
        // Push observation callbacks straight into the loader's exported
        // callback vectors; its ProcessEvent detour is already installed.
        Hook::StaticStorage::ProcessEventPreCallbacks.emplace_back(&on_process_event_pre);
        Hook::StaticStorage::ProcessEventPostCallbacks.emplace_back(&on_process_event_post);
        Output::send<LogLevel::Verbose>(L"SPIKE2: observation callbacks registered\n");
    }
};

#define PVE_SPIKE_API __declspec(dllexport)
extern "C" {
PVE_SPIKE_API CppUserModBase* start_mod() { return new PveNativeSpike(); }
PVE_SPIKE_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}