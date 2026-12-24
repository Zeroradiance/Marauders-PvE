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

#include <cctype>
#include <cstdarg>
#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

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

// ---- v7: user-configurable toggle keys ----
// The launcher's dev-tools section writes config/overlay_keys.json; the mod
// reads it once on first render. Fail-safe: missing/bad file = defaults.
struct KeyBind {
    ImGuiKey mod = ImGuiKey_None;
    ImGuiKey key = ImGuiKey_None;
    std::string mod_name;
    std::string key_name;
};

static ImGuiKey key_from_name(const std::string& s) {
    if (s == "shift") return ImGuiKey_LeftShift;
    if (s == "ctrl" || s == "control") return ImGuiKey_LeftCtrl;
    if (s == "alt") return ImGuiKey_LeftAlt;
    if (s == "tab") return ImGuiKey_Tab;
    if (s == "backslash" || s == "\\") return ImGuiKey_Backslash;
    if (s == "space") return ImGuiKey_Space;
    if (s == "enter" || s == "return") return ImGuiKey_Enter;
    if (s == "home") return ImGuiKey_Home;
    if (s == "end") return ImGuiKey_End;
    if (s == "pageup") return ImGuiKey_PageUp;
    if (s == "pagedown") return ImGuiKey_PageDown;
    if (s == "insert") return ImGuiKey_Insert;
    if (s == "delete") return ImGuiKey_Delete;
    if (s.size() == 1) {
        char c = s[0];
        if (c >= 'a' && c <= 'z') return static_cast<ImGuiKey>(ImGuiKey_A + (c - 'a'));
        if (c >= '0' && c <= '9') return static_cast<ImGuiKey>(ImGuiKey_0 + (c - '0'));
    }
    if (s.size() >= 2 && (s[0] == 'F' || s[0] == 'f')) {
        int n = 0;
        bool ok = true;
        for (size_t i = 1; i < s.size(); i++) {
            if (!std::isdigit(static_cast<unsigned char>(s[i]))) { ok = false; break; }
            n = n * 10 + (s[i] - '0');
        }
        if (ok && n >= 1 && n <= 12) return static_cast<ImGuiKey>(ImGuiKey_F1 + (n - 1));
    }
    return ImGuiKey_None;
}

// JSON-lite: flat file with two string-array fields; no parser dependency.
static std::vector<std::string> json_str_array(const std::string& body, const char* field) {
    std::vector<std::string> out;
    size_t p = body.find(field);
    if (p == std::string::npos) return out;
    p = body.find('[', p);
    if (p == std::string::npos) return out;
    size_t q = body.find(']', p);
    if (q == std::string::npos) return out;
    for (size_t i = p + 1; i < q;) {
        size_t a = body.find('"', i);
        if (a == std::string::npos || a > q) break;
        size_t b = body.find('"', a + 1);
        if (b == std::string::npos || b > q) break;
        out.push_back(body.substr(a + 1, b - a - 1));
        i = b + 1;
    }
    return out;
}

static KeyBind g_primary;
static KeyBind g_secondary;
static bool g_keys_loaded = false;

static void load_keys() {
    g_keys_loaded = true;
    std::ifstream f("/home/zeroradiance/Projects/marauders/Marauders-PvE/config/overlay_keys.json");
    std::stringstream ss;
    ss << f.rdbuf();
    std::string body = ss.str();
    std::vector<std::string> pri = json_str_array(body, "\"overlay_primary\"");
    std::vector<std::string> sec = json_str_array(body, "\"overlay_secondary\"");
    if (pri.size() >= 2) {
        g_primary.mod = key_from_name(pri[0]);
        g_primary.key = key_from_name(pri[1]);
        g_primary.mod_name = pri[0];
        g_primary.key_name = pri[1];
    }
    if (sec.size() >= 1) {
        g_secondary.key = key_from_name(sec[0]);
        g_secondary.key_name = sec[0];
    }
    if (g_primary.key == ImGuiKey_None) {
        g_primary.mod = ImGuiKey_LeftShift;
        g_primary.key = ImGuiKey_Tab;
        g_primary.mod_name = "shift";
        g_primary.key_name = "tab";
    }
    if (g_secondary.key == ImGuiKey_None) {
        g_secondary.key = ImGuiKey_Backslash;
        g_secondary.key_name = "backslash";
    }
    olog("PVEOVL: keys loaded primary=%s+%s secondary=%s\n", g_primary.mod_name.c_str(),
         g_primary.key_name.c_str(), g_secondary.key_name.c_str());
}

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
        if (!g_keys_loaded) load_keys();

        // Our copy of imgui has no context until this: any ImGui call before it crashes the game.
        PVE_OV_ENABLE_IMGUI();

        // Key state from the SAME imgui backend that receives the focused window's
        // keys. ROOT CAUSE of "SHIFT+TAB does nothing": opening the DebuggingGUI
        // window moves keyboard focus to it, and GetAsyncKeyState on the game
        // surface then sees nothing — the presses land on the overlay window.
        // ImGui io reflects the focused (overlay) window, so read it here.
        bool mod_down = g_primary.mod != ImGuiKey_None && ImGui::IsKeyDown(g_primary.mod);
        bool key_down = g_primary.key != ImGuiKey_None && ImGui::IsKeyDown(g_primary.key);
        bool sec_down = g_secondary.key != ImGuiKey_None && ImGui::IsKeyDown(g_secondary.key);
        bool tab_edge = mod_down && key_down && !g_tab_prev_down;
        bool bs_edge = sec_down && !g_bs_prev_down;
        if (tab_edge || bs_edge) {
            DWORD now = GetTickCount();
            if (now - g_last_toggle > 400) {
                g_last_toggle = now;
                g_show = !g_show;
                std::string combo = g_primary.mod_name + "+" + g_primary.key_name;
                olog("PVEOVL: %s -> show=%d\n",
                     tab_edge ? combo.c_str() : g_secondary.key_name.c_str(), (int)g_show);
            }
        }
        g_tab_prev_down = mod_down && key_down;
        g_bs_prev_down = sec_down;

        ImGui::Text("Marauders PvE overlay vehicle up (native C++)");
        std::string combo = g_primary.mod_name + "+" + g_primary.key_name;
        if (g_show) {
            ImGui::TextColored(ImVec4(0.4f, 0.9f, 0.6f, 1.0f), "Marauders PvE - self-hosted");
            ImGui::Separator();
            ImGui::Text("%s (or %s) shows / hides this panel", combo.c_str(),
                        g_secondary.key_name.c_str());
            ImGui::Text("carrier: UE4SS overlay (register_tab)");
        } else {
            std::string msg = "OVERLAY HIDDEN - press " + combo + " or " + g_secondary.key_name + " to show";
            ImGui::TextColored(ImVec4(0.95f, 0.75f, 0.2f, 1.0f), "%s", msg.c_str());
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