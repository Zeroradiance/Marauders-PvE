// Marauders PvE options page — see marauders_options.h for the contract.
// File formats mirrored from mods/PvEDirector/Scripts/tuning.lua + splash.lua:
//   config/raid_length.txt / gate_time.txt / female_share.txt : one line, one value
//   config/skip_intro.txt : presence = skip the splash
//   bridge/auto_raid.txt : one-shot flag, the mod consumes and removes it
//   config/ai_tuning.txt : "id=value" lines (deltas over the code defaults)
// The project's imgui is the C API inside namespace ImGui (no C++ ComboBox wrapper):
// use Combo, like the rest of the overlay.
#include "marauders_options.h"

#include "InGameOverlay/ImGui/imgui.h"
#include "json/json.hpp"

#include <windows.h>

#include <cstdlib>
#include <fstream>
#include <string>
#include <vector>

namespace {

std::string g_project; // wine path with trailing backslash; "" until resolved
bool g_project_tried = false;
bool g_schema_tried = false;
nlohmann::json g_schema = nlohmann::json::object();

std::string utf8_from_wide(const std::wstring &w) {
    if (w.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    if (n <= 0) return {};
    std::string s((size_t)n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), s.data(), n, nullptr, nullptr);
    return s;
}

std::wstring wide_from_utf8(const std::string &s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    if (n <= 0) return {};
    std::wstring w((size_t)n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

// The mod's own root: the generated pveproject.lua next to the mod's scripts, in the
// host exe's Mods dir. Same source tuning.lua's PROJECT comes from — no hardcoding.
void resolve_project() {
    if (g_project_tried) return;
    g_project_tried = true;
    wchar_t exe[MAX_PATH];
    if (!GetModuleFileNameW(nullptr, exe, MAX_PATH)) return;
    std::wstring dir(exe);
    const size_t slash = dir.find_last_of(L"\\/");
    if (slash == std::wstring::npos) return;
    dir.resize(slash);
    // wine paths in this install are ASCII; CRT streams take the UTF-8 byte path
    std::ifstream f(utf8_from_wide(dir) + "/Mods/PvEDirector/Scripts/pveproject.lua");
    if (!f) return;
    std::string text((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
    const size_t q1 = text.find('"');
    if (q1 == std::string::npos) return;
    const size_t q2 = text.rfind('"');
    if (q2 <= q1) return;
    g_project = text.substr(q1 + 1, q2 - q1 - 1);
    if (!g_project.empty() && g_project.back() != '\\' && g_project.back() != '/') g_project += '\\';
}

std::string project_path(const std::string &rel) {
    return g_project + rel;
}

void write_line(const std::string &rel, const std::string &v) {
    std::ofstream f(project_path(rel));
    if (f) f << v << "\n";
}

std::string read_line(const std::string &rel) {
    std::ifstream f(project_path(rel));
    std::string line;
    if (f && std::getline(f, line)) {
        while (!line.empty() && (line.back() == '\r' || line.back() == '\n')) line.pop_back();
    }
    return line;
}

bool file_exists(const std::string &rel) {
    std::wstring w = wide_from_utf8(project_path(rel));
    const DWORD attr = GetFileAttributesW(w.c_str());
    return attr != INVALID_FILE_ATTRIBUTES && !(attr & FILE_ATTRIBUTE_DIRECTORY);
}

void remove_file(const std::string &rel) {
    std::wstring w = wide_from_utf8(project_path(rel));
    DeleteFileW(w.c_str());
}

const char *const LENGTHS[] = {"default", "15", "30", "45", "60", "90", "120", "none"};
const char *const GATES[] = {"default", "instant", "5", "10", "15"};

int idx_of(const char *const *list, size_t n, const std::string &v) {
    for (size_t i = 0; i < n; ++i)
        if (v == list[i]) return (int)i;
    return 0;
}

int g_length_idx = -1;
int g_gate_idx = -1;
int g_female = -1;
int g_preset_idx = 0;

void load_cached() {
    if (g_length_idx >= 0) return;
    g_length_idx = idx_of(LENGTHS, sizeof(LENGTHS) / sizeof(LENGTHS[0]), read_line("config/raid_length.txt"));
    g_gate_idx = idx_of(GATES, sizeof(GATES) / sizeof(GATES[0]), read_line("config/gate_time.txt"));
    const std::string fs = read_line("config/female_share.txt");
    g_female = fs.empty() ? 35 : atoi(fs.c_str());
    if (g_female < 0) g_female = 0;
    if (g_female > 100) g_female = 100;
}

void load_schema() {
    if (g_schema_tried) return;
    g_schema_tried = true;
    std::ifstream f(project_path("config/settings_schema.json"));
    if (!f) return;
    try {
        f >> g_schema;
    } catch (const std::exception &) {
        g_schema = nlohmann::json::object();
    }
}

std::vector<std::string> preset_names() {
    std::vector<std::string> names;
    if (!g_schema.contains("presets") || !g_schema["presets"].is_array()) return names;
    for (const auto &p : g_schema["presets"]) {
        if (p.contains("name") && p["name"].is_string()) names.push_back(p["name"].get<std::string>());
    }
    return names;
}

// Applying a schema preset = writing its value map as id=value lines; the mod's
// load() lets every saved id override the code default, so an empty map = all defaults.
void apply_preset(const std::string &name) {
    std::ofstream f(project_path("config/ai_tuning.txt"));
    if (!f) return;
    for (const auto &p : g_schema["presets"]) {
        if (!p.contains("name") || p["name"] != name) continue;
        if (!p.contains("values") || !p["values"].is_object()) continue;
        for (auto it = p["values"].begin(); it != p["values"].end(); ++it) {
            if (it.value().is_number()) f << it.key() << "=" << it.value().get<double>() << "\n";
        }
    }
}

} // namespace

namespace marauders_options {

void Render() {
    resolve_project();
    load_cached();

    ImGui::SetNextWindowPos(ImVec2(48, 48), ImGuiCond_FirstUseEver);
    ImGui::SetNextWindowSize(ImVec2(420, 0), ImGuiCond_FirstUseEver);
    if (!ImGui::Begin("Marauders PvE Options", nullptr, 0)) {
        ImGui::End();
        return;
    }

    if (g_project.empty()) {
        ImGui::TextColored(ImVec4(1, 0.6f, 0.2f, 1), "Can't find the mod's pveproject.lua next to the game exe;");
        ImGui::TextWrapped("launch through the MaraudersPvE launcher so the project root is written, then re-open this page.");
        ImGui::End();
        return;
    }
    ImGui::TextDisabled("%s", g_project.c_str());
    ImGui::Separator();

    if (ImGui::CollapsingHeader("Raid conditions", ImGuiTreeNodeFlags_DefaultOpen)) {
        ImGui::Text("Raid length");
        if (ImGui::Combo("##raid_length", &g_length_idx, LENGTHS, (int)(sizeof(LENGTHS) / sizeof(LENGTHS[0]))))
            write_line("config/raid_length.txt", LENGTHS[g_length_idx]);
        ImGui::Text("Gate time");
        if (ImGui::Combo("##gate_time", &g_gate_idx, GATES, (int)(sizeof(GATES) / sizeof(GATES[0]))))
            write_line("config/gate_time.txt", GATES[g_gate_idx]);
        ImGui::Text("Female share: %d%%", g_female);
        if (ImGui::SliderInt("##female_share", &g_female, 0, 100))
            write_line("config/female_share.txt", std::to_string(g_female));
        ImGui::TextDisabled("Takes effect next raid (the mod reads these at raid start).");

        bool skip = file_exists("config/skip_intro.txt");
        if (ImGui::Checkbox("Skip the intro splash", &skip)) {
            if (skip) {
                write_line("config/skip_intro.txt", "1");
            } else {
                remove_file("config/skip_intro.txt");
            }
        }
        if (ImGui::Button("Arm auto-raid (one-shot)")) write_line("bridge/auto_raid.txt", "1");
        ImGui::TextDisabled("Auto-raid fires once at the splash, then the flag is consumed.");
    }

    if (ImGui::CollapsingHeader("AI tuning presets", ImGuiTreeNodeFlags_DefaultOpen)) {
        load_schema();
        const std::vector<std::string> names = preset_names();
        if (names.empty()) {
            ImGui::TextDisabled("No presets in config/settings_schema.json yet.");
        } else {
            if (g_preset_idx >= (int)names.size()) g_preset_idx = 0;
            std::vector<const char *> items;
            items.reserve(names.size());
            for (const auto &n : names) items.push_back(n.c_str());
            ImGui::Combo("##preset", &g_preset_idx, items.data(), (int)items.size());
            ImGui::SameLine();
            if (ImGui::Button("Apply preset")) apply_preset(names[g_preset_idx]);
            ImGui::TextDisabled("Writes config/ai_tuning.txt (id=value); only changed ids differ from the code defaults.");
        }
    }

    ImGui::End();
}

} // namespace marauders_options