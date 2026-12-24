// Options-page UI door test (2026-12-24). The GBE overlay door is dead for this
// game: the offline client never loads steamclient64.dll (verdict + proof in
// docs/INGAME-OVERLAY-PLAN.md). This spike proves the UE4SS C++ door can render
// UI instead: a floating ImGui window drawn from on_update() against UE4SS's
// live context via the official UE4SS_ENABLE_IMGUI() macro. imgui v1.89 is
// statically linked into the mod — the exact version the shipped loader's
// internal imgui is built from (UE4SS d935b5b deps/third/CMakeLists.txt
// GIT_TAG v1.89), so the shared-context struct layouts match.
// Gated by bridge/pveoptions_door.txt so the first live boot draws immediately.
#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>
#include <imgui.h>

#include <cstdio>
#include <fstream>

// The shipped UE4SS.dll exports exactly two imgui bridge symbols (verified via
// objdump on tools/ue4ss/UE4SS.dll): get_current_imgui_context and
// get_current_imgui_allocator_functions. UE4SSProgram.hpp declares them but drags
// in CrashDumper.hpp -> polyhook2 headers that CI's shallow checkout lacks, so we
// declare the two statics ourselves with the header's exact signatures
// (references/ue4ss-src-d935b5b/UE4SS/include/UE4SSProgram.hpp:199-203).
namespace RC {
    class UE4SSProgram {
    public:
        static ImGuiContext* get_current_imgui_context();
        static void get_current_imgui_allocator_functions(
            ImGuiMemAllocFunc* alloc_func, ImGuiMemFreeFunc* free_func, void** user_data);
    };
}

// Inline copy of the official UE4SS_ENABLE_IMGUI() macro (same header, lines 30-36).
#define PVE_DOOR_ENABLE_IMGUI()                                                                                                                              \
    {                                                                                                                                                          \
        ImGui::SetCurrentContext(RC::UE4SSProgram::get_current_imgui_context());                                                                            \
        ImGuiMemAllocFunc alloc_func{};                                                                                                                     \
        ImGuiMemFreeFunc free_func{};                                                                                                                     \
        void* user_data{};                                                                                                                                 \
        RC::UE4SSProgram::get_current_imgui_allocator_functions(&alloc_func, &free_func, &user_data);                                                    \
        ImGui::SetAllocatorFunctions(alloc_func, free_func, user_data);                                                                                     \
    }

class PveOptionsDoor : public CppUserModBase {
public:
    PveOptionsDoor() : CppUserModBase() {
        ModName = STR("PveOptionsDoor");
        ModVersion = STR("0.1");
        ModDescription = STR("options-page UI door test");
    }

    auto on_unreal_init() -> void override {
        PVE_DOOR_ENABLE_IMGUI();
        std::wstring line = L"DOOR: PveOptionsDoor up, imgui context shared";
        Output::send<LogLevel::Verbose>(line);
    }

    auto on_update() -> void override {
        static const char* kFlag =
            "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoptions_door.txt";
        static bool flag_checked = false;
        static bool enabled = false;
        if (!flag_checked) {
            std::ifstream f(kFlag);
            enabled = f.good();
            flag_checked = true;
            std::wstring line = enabled
                ? L"DOOR: flag present, drawing floating window"
                : L"DOOR: flag absent, idle";
            Output::send<LogLevel::Verbose>(line);
        }
        if (!enabled) { return; }

        // The program loop ticks ~200 Hz; keep the draw thin.
        static unsigned counter = 0;
        if ((counter++ % 10) != 0) { return; }

        PVE_DOOR_ENABLE_IMGUI();
        if (ImGui::Begin("PvE Options Door", nullptr, ImGuiWindowFlags_AlwaysAutoResize)) {
            ImGui::Text("door test v1");
            if (ImGui::Button("write proof")) {
                std::ofstream proof(
                    "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoptions_door_proof.txt");
                if (proof.is_open()) { proof << "clicked\n"; }
            }
        }
        ImGui::End();
    }
};

#define PVE_DOOR_API __declspec(dllexport)
extern "C" {
PVE_DOOR_API CppUserModBase* start_mod() { return new PveOptionsDoor(); }
PVE_DOOR_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}