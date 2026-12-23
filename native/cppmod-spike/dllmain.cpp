// Native-door observation spike v3 (hangar lane, MASTER-PLAN item 11).
// v2 proved the ship shop never issues a server call offline (zero ship RPCs
// in the whole session; the page sits in its empty default state). The exe
// string table then named the feed: the server pushes the rotating shop
// inventory via ClientShowShopInventory / Client_AddShopItem, the client's
// native GetAvailbleShipsToBuy returns the local cache member
// CurrentShipsAvailible, and buys go through BuyShipFromShipShop. All of
// these are native UFunctions on the RaidGame module — bodies inside the exe,
// not in the kismet shards — so their reflection metadata (param names +
// types, class property/function tables) is the last missing piece for the
// Rust backend to seed the shop + owned ships in the shape the game parses.
//
// Trigger: create bridge/dump_ships.txt (self-consuming). The dump fires on
// the next ProcessEvent pre-callback and writes SPIKE3 lines to UE4SS.log.
// (The path is this dev rig's repo bridge dir; the game process is a native
// Linux process under Proton, so an absolute unix path opens directly.)
//
// Rides the ProcessEvent detour the loader ALREADY installs at startup
// (UnrealInitializer.cpp:485 — HookProcessEvent() must NOT be called again;
// it has no double-install guard). The shipped DLL does NOT export
// Hook::Register*Callback (Lua binds them internally), but it DOES export the
// callback vectors as data symbols with std::function elements at this
// vintage (UE4SS v3.0.1 Beta #0 d935b5b, confirmed against the export table),
// which differs from uf master's raw-pointer declarations — so we declare the
// exported members with the shipped types. Pre-define the framework Hooks.hpp
// include guard to skip their (drifted) declaration; the pinned UEPseudo
// commit is no longer publicly fetchable, so master + guard is the closest
// safe source for the remaining headers.
#ifndef RC_UNREAL_HOOKS_HPP
#define RC_UNREAL_HOOKS_HPP
#endif

#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>
#include <Unreal/UObject.hpp>
#include <Unreal/UObjectGlobals.hpp>
#include <Unreal/UFunction.hpp>
#include <Unreal/UClass.hpp>
#include <Unreal/UStruct.hpp>
#include <Unreal/FProperty.hpp>

#include <cstdio>
#include <fstream>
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

// ---------------------------------------------------------------------------
// v2 observation (kept): log every Ship-related call + raw out-param peek.
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// v3 reflection dump (ship feed shape).
// ---------------------------------------------------------------------------

static auto cpp_type_of(FProperty* prop) -> std::wstring {
    if (prop == nullptr) { return L"<null>"; }
    auto type = prop->GetCPPType();
    // FString::operator* yields the const TCHAR* view (no public GetData).
    return std::wstring(*type);
}

static auto dump_params(UFunction* fn, const wchar_t* tag) -> void {
    if (fn == nullptr) {
        std::wstring miss = L"SPIKE3 MISS ufunc " + std::wstring(tag);
        Output::send<LogLevel::Verbose>(miss);
        return;
    }
    std::wstring line = L"SPIKE3 FUNC " + fn->GetFullName() + L" [" + std::wstring(tag) + L"]";
    fn->ForEachProperty([&line](FProperty* p) -> LoopAction {
        line += L" | param=" + p->GetFullName() + L" type=" + cpp_type_of(p);
        return LoopAction::Continue;
    });
    Output::send<LogLevel::Verbose>(line);
}

static auto dump_class(UClass* cls, const wchar_t* tag, bool with_functions) -> void {
    if (cls == nullptr) {
        std::wstring miss = L"SPIKE3 MISS class " + std::wstring(tag);
        Output::send<LogLevel::Verbose>(miss);
        return;
    }
    std::wstring line = L"SPIKE3 CLASS " + cls->GetFullName() + L" [" + std::wstring(tag) + L"]";
    cls->ForEachProperty([&line](FProperty* p) -> LoopAction {
        line += L" " + p->GetFullName() + L"=" + cpp_type_of(p) + L";";
        return LoopAction::Continue;
    });
    Output::send<LogLevel::Verbose>(line);
    std::wstring chain = L"SPIKE3 CLASSCHAIN " + std::wstring(tag) + L":";
    cls->ForEachPropertyInChain([&chain](FProperty* p) -> LoopAction {
        std::wstring name = p->GetFullName();
        if (name.find(L"Ship") != std::wstring::npos || name.find(L"ship") != std::wstring::npos) {
            chain += L" " + name + L"=" + cpp_type_of(p) + L";";
        }
        return LoopAction::Continue;
    });
    Output::send<LogLevel::Verbose>(chain);
    if (with_functions) {
        std::wstring fl = L"SPIKE3 FUNCTIONS " + std::wstring(tag) + L":";
        cls->ForEachFunction([&fl](UFunction* f) -> LoopAction {
            fl += L" " + f->GetFullName();
            fl += L";";
            return LoopAction::Continue;
        });
        Output::send<LogLevel::Verbose>(fl);
    }
}

static void run_ship_dump(UObject* context) {
    Output::send<LogLevel::Verbose>(L"SPIKE3: dump begin\n");
    // 1. MenuPlayerController_C: property table, inherited ship members, and
    //    the full native function list (locates the Client_ RPC owners).
    auto* pc = UObjectGlobals::StaticFindObject<UClass*>(
        nullptr, nullptr, L"/Script/RaidGame.MenuPlayerController_C", true);
    dump_class(pc, L"MenuPlayerController_C", true);
    // 2. Param shapes of the ship-feed natives + the push/buy RPCs, tried on
    //    the controller first (the miss lines say where they don't live).
    const std::wstring pcpath = L"/Script/RaidGame.MenuPlayerController_C.";
    const wchar_t* targets[] = {
        L"GetShips",
        L"GetAvailbleShipsToBuy",
        L"GetActiveShipID",
        L"BuyShipFromShipShop",
        L"Client_AddShopItem",
        L"ClientShowShopInventory",
        L"Client_AddItem",
    };
    for (const wchar_t* name : targets) {
        auto* fn = UObjectGlobals::StaticFindObject<UFunction*>(
            nullptr, nullptr, (pcpath + name).c_str(), true);
        dump_params(fn, name);
    }
    // 3. GameInstance class via the outer chain (server pushes may live there).
    UObject* cur = context;
    for (int i = 0; cur != nullptr && i < 40; ++i) {
        auto* cls = cur->GetClass();
        if (cls != nullptr && cls->GetFullName().find(L"GameInstance") != std::wstring::npos) {
            dump_class(cls, L"GameInstance", true);
            break;
        }
        cur = cur->GetOuter();
    }
    Output::send<LogLevel::Verbose>(L"SPIKE3: dump end\n");
}

static bool g_dump_done = false;

static auto maybe_run_dump(UObject* context) -> bool {
    if (g_dump_done) { return false; }
    static const char* kFlag =
        "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/dump_ships.txt";
    std::ifstream flag(kFlag);
    if (!flag.good()) { return false; }
    g_dump_done = true;
    std::remove(kFlag);
    run_ship_dump(context);
    return true;
}

// ---------------------------------------------------------------------------
// ProcessEvent callbacks.
// ---------------------------------------------------------------------------

static auto on_process_event_pre(UObject* context, UFunction* func, void* params) -> void {
    (void)params;
    if (maybe_run_dump(context)) { return; }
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
        ModVersion = STR("0.3");
        ModDescription = STR("ship feed reflection dump");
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
        Output::send<LogLevel::Verbose>(L"SPIKE3: observation callbacks registered\n");
    }
};

#define PVE_SPIKE_API __declspec(dllexport)
extern "C" {
PVE_SPIKE_API CppUserModBase* start_mod() { return new PveNativeSpike(); }
PVE_SPIKE_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}