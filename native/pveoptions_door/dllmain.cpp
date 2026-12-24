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
#include <UE4SSProgram.hpp>

#include <cstdio>
#include <fstream>

using namespace RC;

class PveOptionsDoor : public CppUserModBase {
public:
    PveOptionsDoor() : CppUserModBase() {
        ModName = STR("PveOptionsDoor");
        ModVersion = STR("0.1");
        ModDescription = STR("options-page UI door test");
    }

    auto on_unreal_init() -> void override {
        UE4SS_ENABLE_IMGUI();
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

        UE4SS_ENABLE_IMGUI();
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