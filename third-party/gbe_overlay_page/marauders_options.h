#pragma once

// Marauders PvE options page (docs/INGAME-OVERLAY-PLAN.md): the one in-game settings
// surface behind the overlay keybind, retiring the mod's scattered F8-F11 menus.
// Contract: hosts UI only — writes the SAME config/*.txt + bridge/* files the mod's
// Lua already reads, resolved through the mod's own generated pveproject.lua root.
namespace marauders_options {

// Renders the page. Called from the overlay main window while it is open.
void Render();

} // namespace marauders_options