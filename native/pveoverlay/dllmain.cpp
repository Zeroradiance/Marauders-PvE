// PveOverlay v4 (CI carrier): native SHIFT+TAB overlay riding UE4SS's own ImGui
// overlay, built by the SAME proven MSVC recipe as PveOptionsDoor
// (.github/workflows/cppmod-options-door.yml). Carrier history: v1 vendored
// ingame_overlay crashed the game during renderer detection under Proton
// (crash_2026_12_24_15_31_36.dmp; upstream Detanup01/gbe_fork#652 is the first
// sign); v2/v3 locally-built llvm-mingw DLLs crashed even idle
// (crash_2026_12_24_15_47_46 / 15_50_58 dumps, identical execute-AV signature)
// while the MSVC-built door mod stayed stable. v4 mirrors the door source
// shape exactly: real UE4SS headers, linked register_tab, widgets-only tab
// drawing (no floating Begin), and SHIFT+TAB via GetAsyncKeyState edge polling
// (no keyboard hook — the hook was cleared by the noop test).
//
// Gate: bridge/pveoverlay_on.txt. Log: bridge/pveoverlay.log + UE4SS console.
#include <windows.h>

#include <Mod/CppUserModBase.hpp>
#include <DynamicOutput/DynamicOutput.hpp>
#include <imgui.h>

#include <cstdarg>
#include <cstdio>
#include <fstream>

// The shipped UE4SS.dll exports exactly two imgui bridge symbols (verified via
// objdump on tools/ue4ss/UE4SS.dll). Declared with the header's exact
// signatures, same as the options door.
namespace RC {
    class UE4SSProgram {
    public:
        static ImGuiContext* get_current_imgui_context();
        static void get_current_imgui_allocator_functions(
            ImGuiMemAllocFunc* alloc_func, ImGuiMemFreeFunc* free_func, void** user_data);
    };
}

// Inline copy of the official UE4SS_ENABLE_IMGUI() macro (same as the door).
#define PVE_OV_ENABLE_IMGUI()                                                                                                                              \
    {                                                                                                                                                      \
        ImGui::SetCurrentContext(RC::UE4SSProgram::get_current_imgui_context());                                                                        \
        ImGuiMemAllocFunc alloc_func{};                                                                                                                 \
        ImGuiMemFreeFunc free_func{};                                                                                                                   \
        void* user_data{};                                                                                                                               \
        RC::UE4SSProgram::get_current_imgui_allocator_functions(&alloc_func, &free_func, &user_data);                                                   \
        ImGui::SetAllocatorFunctions(alloc_func, free_func, user_data);                                                                                 \
    }

static FILE* g_log = nullptr;
static void olog(const char* fmt, ...) {
    if (!g_log) {
        g_log = fopen("/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoverlay.log", "a");
    }
    if (g_log) {
        SYSTEMTIME st{};
        GetLocalTime(&st);
        fprintf(g_log, "[%02d:%02d:%02d] ", st.wHour, st.wMinute, st.wSecond);
        va_list ap;
        va_start(ap, fmt);
        vfprintf(g_log, fmt, ap);
        va_end(ap);
        fflush(g_log);
    }
}

// Toggle keys: SHIFT+TAB (the classic overlay key) AND Backslash as a backup the
// game's own keybinds (TAB = UI focus, F8-F11 = our Lua menus) never touch.
// Edge-polled inside the tab render (GUI thread), debounced.
static bool g_show = true;
static bool g_tab_prev_down = false;
static bool g_bs_prev_down = false;
static DWORD g_last_toggle = 0;

class PveOverlay : public CppUserModBase {
public:
    PveOverlay() : CppUserModBase() {
        ModName = STR("PveOverlay");
        ModVersion = STR("0.4");
        ModDescription = STR("native SHIFT+TAB overlay on the UE4SS overlay surface");
    }

    auto on_unreal_init() -> void override {
        olog("PVEOVL: mod door alive (on_unreal_init)\n");
        // The DebuggingGUI renders registered tabs inside its own imgui frame on
        // the GUI thread (the door's proven mechanism).
        register_tab(L"Marauders Overlay", &render_page);
        std::wstring line = L"PVEOVL: up, tab registered (v4 CI carrier)";
        Output::send<LogLevel::Verbose>(line);
        olog("PVEOVL: tab registered\n");
    }

private:
    // Runs inside the DebuggingGUI frame: context + frame scope already correct.
    // Widgets only — no floating Begin (door-proven shape).
    static void render_page(CppUserModBase* self) {
        (void)self;
        static bool flag_checked = false;
        static bool enabled = false;
        if (!flag_checked) {
            std::ifstream f(
                "/home/zeroradiance/Projects/marauders/Marauders-PvE/bridge/pveoverlay_on.txt");
            enabled = f.good();
            flag_checked = true;
            olog(enabled ? "PVEOVL: gate present, drawing\n" : "PVEOVL: gate absent (idle)\n");
        }
        if (!enabled) return;

        // Key state from the SAME imgui backend that receives the focused window's
        // keys. ROOT CAUSE of "SHIFT+TAB does nothing": opening the DebuggingGUI
        // window moves keyboard focus to it, and GetAsyncKeyState on the game
        // surface then sees nothing — the presses land on the overlay window.
        // ImGui io reflects the focused (overlay) window, so read it here.
        bool shift_down = ImGui::IsKeyDown(ImGuiKey_LeftShift) || ImGui::IsKeyDown(ImGuiKey_RightShift);
        bool tab_down = ImGui::IsKeyDown(ImGuiKey_Tab);
        bool bs_down = ImGui::IsKeyDown(ImGuiKey_Backslash);
        bool tab_edge = shift_down && tab_down && !g_tab_prev_down;
        bool bs_edge = bs_down && !g_bs_prev_down;
        if (tab_edge || bs_edge) {
            DWORD now = GetTickCount();
            if (now - g_last_toggle > 400) {
                g_last_toggle = now;
                g_show = !g_show;
                olog("PVEOVL: %s -> show=%d\n", tab_edge ? "SHIFT+TAB" : "backslash", (int)g_show);
            }
        }
        g_tab_prev_down = shift_down && tab_down;
        g_bs_prev_down = bs_down;

        PVE_OV_ENABLE_IMGUI();
        ImGui::Text("Marauders PvE overlay vehicle up (native C++)");
        if (g_show) {
            ImGui::TextColored(ImVec4(0.4f, 0.9f, 0.6f, 1.0f), "Marauders PvE - self-hosted");
            ImGui::Separator();
            ImGui::Text("SHIFT+TAB (or Backslash) shows / hides this panel");
            ImGui::Text("carrier: UE4SS overlay (register_tab)");
        } else {
            ImGui::TextColored(ImVec4(0.95f, 0.75f, 0.2f, 1.0f),
                               "OVERLAY HIDDEN - press SHIFT+TAB or Backslash to show");
        }
    }
};

#define PVE_OV_API __declspec(dllexport)
extern "C" {
PVE_OV_API CppUserModBase* start_mod() { return new PveOverlay(); }
PVE_OV_API void uninstall_mod(CppUserModBase* mod) { delete mod; }
}

BOOL WINAPI DllMain(HMODULE h, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(h);
        olog("PVEOVL: dll attached\n");
    }
    return TRUE;
}