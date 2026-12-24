// Options-page UI door test (2026-12-24, v2). v1 drew a floating ImGui window from
// on_update() on the program-loop thread; that tripped imgui's g.WithinFrameScope
// assert (imgui.cpp: the UE4SS DX11 GUI backend owns the shared context's frame
// lifecycle on its own render thread, so a Begin/End from any other thread lands
// outside the frame scope). v2 uses the shipped, sanctioned C++-mod UI mechanism:
// register_tab() — the DebuggingGUI calls the render function inside its own frame,
// on the correct thread, so the page rides the UE4SS window as a tab.
// The options-page contract is door-agnostic: same config/*.txt + bridge/* writes.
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
        ImGuiMemFreeFunc free_func{};                                                                                                                      \
        void* user_data{};                                                                                                                                \
        RC::UE4SSProgram::get_current_imgui_allocator_functions(&alloc_func, &free_func, &user_data);                                                    \
        ImGui::SetAllocatorFunctions(alloc_func, free_func, user_data);                                                                                  \
    }

class PveOptionsDoor : public CppUserModBase {
public:
    PveOptionsDoor() : CppUserModBase() {
        ModName = STR("PveOptionsDoor");
        ModVersion = STR("0.2");
        ModDescription = STR("options-page UI door test (tab mechanism)");
    }

    auto on_unreal_init() -> void override {
        PVE_DOOR_ENABLE_IMGUI();
        // The DebuggingGUI renders registered tabs inside its own imgui frame on the
        // GUI thread (GUI/GUITab.hpp: RenderFunctionType = void (*)(CppUserModBase*)).
        register_tab(L"PvE Options", &render_page);
        std::wstring line = L"DOOR: PveOptionsDoor up, tab registered";
        Output::send<LogLevel::Verbose>(line);
    }

private:
    // Runs inside the DebuggingGUI frame: context + frame scope already correct.
    static void render_page(CppUserModBase* self) {
        (void)self;
        static const char* kFlag =
            "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoptions_door.txt";
        static bool flag_checked = false;
        static bool enabled = false;
        if (!flag_checked) {
            std::ifstream f(kFlag);
            enabled = f.good();
            flag_checked = true;
            std::wstring line = enabled
                ? L"DOOR: flag present, drawing tab page"
                : L"DOOR: flag absent, idle";
            Output::send<LogLevel::Verbose>(line);
        }
        if (!enabled) { return; }

        PVE_DOOR_ENABLE_IMGUI();
        // Widgets go straight into the tab window the DebuggingGUI owns.
        ImGui::Text("door test v2 (tab)");
        if (ImGui::Button("write proof")) {
            std::ofstream proof(
                "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoptions_door_proof.txt");
            if (proof.is_open()) { proof << "clicked\n"; }
        }
    }
};

#define PVE_DOOR_API __declspec(dllexport)
extern "C" {
PVE_DOOR_API CppUserModBase* start_mod() { return new PveOptionsDoor(); }
PVE_DOOR_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}