-- The splash screen after the intro: the trailer's title in place of the game's logo, and our line in the footer. The
-- logo is pre-rendered by trailer/make_menu_logo.py (the trailer's font isn't in the game), as in loading.lua.
-- Also what a return from a raid needs (S.afterRaid).
local Cache = require("cache") -- the menu's widget lists, without a search of every object each time
local PROJECT = require("pveproject") -- the install folder (".../MaraudersPvE/"), written by scripts/mode.ps1
local S = {}
local X -- context from main.lua: log, valid, lib

local LOGO = PROJECT .. "assets/menu/logo.png"
local LOGO_W, LOGO_H = 460, 107 -- the game's logo box was 410x80; it grows upward, the buttons stay put
local CREDIT = "Marauders is being developed by a small team from the UK. Offline PvE was created via Claude Code and is not affiliated with the original developer and publisher."

function S.init(ctx) X = ctx end

-- True once the live login widget has both. Widgets aren't kept between calls: they go with their world.
function S.apply(pc)
    for _, w in ipairs(Cache.all("SIGIS_LoginWidget_C") or {}) do
        if w:GetFullName():find("/Engine/Transient", 1, true) then -- not the Blueprint's template
            local tex = X.lib("/Script/Engine.Default__KismetRenderingLibrary"):ImportFileAsTexture2D(pc, LOGO)
            if not X.valid(tex) then
                X.log("splash: no logo at " .. LOGO)
                return true
            end
            local logo = w.Border_Logo
            logo:SetBrushFromTexture(tex)
            local box = logo:GetParent()
            box:SetWidthOverride(LOGO_W)
            box:SetHeightOverride(LOGO_H)
            -- not a Blueprint variable, so it's found by its path under the widget
            local path = w:GetFullName():match("^%S+%s+(.+)$")
            StaticFindObject(path .. ".WidgetTree.TextBlock_59"):SetText(FText(CREDIT))
            X.log("splash: logo and credit set")
            return true
        end
    end
    return false
end

-- The title, the login and the lobby are the game's own (crates/pve-mod/src/login.rs sends the two events the title
-- waits for), also after a raid. Two things the return leaves behind are put right here.
local P = {}

local function live(class)
    for _, w in ipairs(FindAllOf(class) or {}) do
        if X.valid(w) and w:GetFullName():find("Transient", 1, true) then return w end
    end
end

-- The game's return to the menu puts the end-match view up, full screen. Offline it has no data and nothing closes it:
-- a black screen over the title (2026-12-25).
local function hideEndMatch()
    for _, w in ipairs(FindAllOf("SIGIS_EndMatch_C") or {}) do
        if X.valid(w) and w:GetFullName():find("Transient", 1, true) then w:SetVisibility(2) end
    end
end

-- The lobby's left side bar stays collapsed after a raid (2026-12-25). Shown once the lobby is up, not on the title.
-- True when done.
local function showSideBar()
    local menu = live("SIGIS_MenuMain_C")
    if not (menu and menu:IsVisible()) then return false end
    local bar = live("PgosNaviBar_BP_C")
    if bar then bar:SetVisibility(4) end -- 4 = the empty part passes clicks through
    return true
end

function S.afterRaid()
    local now = os.clock()
    if now < (P.at or 0) then return end
    P.at = now + 1
    -- MainPlayerController_C in a raid, MenuPlayerController_C at the menu (pve-mod's widgets::in_menu uses it too)
    local pc = X.pc and X.pc()
    if not (pc and X.valid(pc)) then return end
    local class = pc:GetClass():GetFName():ToString()
    if class == "MainPlayerController_C" then
        P.raid, P.hideFrom, P.barDue = true, nil, nil
        return
    end
    if class ~= "MenuPlayerController_C" then return end
    if P.raid then
        P.raid, P.hideFrom, P.barDue = false, now + 3, true
        X.log("splash: back from a raid")
    end
    if P.hideFrom and now >= P.hideFrom then
        hideEndMatch()
        if now >= P.hideFrom + 10 then P.hideFrom = nil end
    end
    if P.barDue and not P.hideFrom and showSideBar() then P.barDue = nil end
end

-- Autonomy flag (bridge/auto_raid.txt): F8 runs the debug menu's "Start a test raid" action
-- directly (the same console command debugactions.lua uses), so the raid flow can be driven
-- keyboard-only on this Wayland session. Inert until the flag file exists. (Flag split
-- 2026-12-23: was auto_play.txt, which is now the self-consuming title-drop flag only.)
if RegisterKeyBind and Key and Key.F8 then
    RegisterKeyBind(Key.F8, function()
        local af = io.open(PROJECT .. "bridge/auto_raid.txt", "r")
        if not af then return end
        af:close()
        local ok, err = pcall(function()
            local pc = require("cache").menuPc()
            if not (pc and X.valid(pc)) then return end
            X.lib("/Script/Engine.Default__KismetSystemLibrary"):ExecuteConsoleCommand(pc,
                "open /Game/Maps/Raids/Spaceport_01?PID=offline1?PNAME=Marauder?CREW=solo1?CPT=1?NUM=1?EOS=offline1?UPN=offline1?psid=1",
                pc)
            X.log("splash: F8 test raid -> Spaceport_01")
        end)
        if not ok then X.log("splash: F8 failed: " .. tostring(err)) end
    end)
end

return S
