// Native-door proof-of-concept: the smallest CppUserModBase mod that touches a
// live UE object from native code. If UE4SS loads this and the log shows the
// object name, the object-bound Lua glue has a native destination.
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
        register_on_unreal_init(&on_unreal_init);
    }
};

static auto on_unreal_init(CppModUserBase* self) -> void {
    (void)self;
    auto* obj = UObjectGlobals::StaticFindObject<UObject*>(nullptr, nullptr, STR("/Script/CoreUObject.Object"));
    Output::send<LogLevel::Verbose>(STR("SPIKE: object name = {}\n"), obj ? obj->GetFullName() : FString());
}

#define PVE_SPIKE_API __declspec(dllexport)
extern "C" {
PVE_SPIKE_API CppUserModBase* start_mod() { return new PveNativeSpike(); }
PVE_SPIKE_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}