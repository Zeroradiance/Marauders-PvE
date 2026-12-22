-- The splash screen after the intro: the trailer's title in place of the game's logo, and our line in the footer. The
-- logo is pre-rendered by trailer/make_menu_logo.py (the trailer's font isn't in the game), as in loading.lua.
local PROJECT = require("pveproject") -- the install folder (".../MaraudersPvE/"), written by scripts/mode.ps1
local S = {}
local X -- context from main.lua: log, valid, lib

local LOGO = PROJECT .. "assets/menu/logo.png"
local LOGO_W, LOGO_H = 460, 107 -- the game's logo box was 410x80; it grows upward, the buttons stay put
local CREDIT = "Marauders is being developed by a small team from the UK. Offline PvE was created via Claude Code and is not affiliated with the original developer and publisher."

function S.init(ctx) X = ctx end

-- True once the live login widget has both. Widgets aren't kept between calls: they go with their world.
function S.apply(pc)
    for _, w in ipairs(FindAllOf("SIGIS_LoginWidget_C") or {}) do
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

-- PLAY before the game's backend login finishes crashes inside nakama-cpp.dll (a null read under the button's handler).
-- The 60 s startup video used to cover that window; with it skipped (config/skip_intro.txt) the splash is up ~6 s
-- before the login. So PLAY stays hidden (layout kept) until the game instance has its Nakama player id. Called every
-- frame from the director's tick; looks at most 4 times a second, and never again once the login is done (it's once
-- per game session).
local G = { done = false, at = 0 }
function S.gatePlay()
    if G.done then return end
    local now = os.clock()
    if now < G.at then return end
    G.at = now + 0.25
    if not X.valid(G.gi) then G.gi = FindFirstOf("SIGIS_ExampleGameInstance_C") end
    if not X.valid(G.login) then
        G.login = nil
        for _, w in ipairs(FindAllOf("SIGIS_LoginWidget_C") or {}) do
            if w:GetFullName():find("/Engine/Transient", 1, true) then G.login = w break end
        end
    end
    local play = G.login and G.login.MM_GenericSmallBtn01_1
    if not X.valid(play) then return end
    local ready = X.valid(G.gi) and #G.gi.NakamaPlayerID:ToString() > 0
    play:SetVisibility(ready and 0 or 2) -- Visible / Hidden
    if ready then
        X.log("splash: PLAY shown, backend login done")
        G.done, G.gi, G.login = true, nil, nil
    end
end

-- The native PLAY handler is a no-op offline: it gates on the platform player id and auth token the no-Steam launcher
-- never provides (CheckCompletlyLoggedInYet in the widget's Kismet graph), and the social (PGOS) overlay it would call
-- is dead by design (its failure panel is PgosOverlay's Error.FailedToConnect). So a click does nothing. The lobby
-- world, its top bar and the mod's lobby hooks are already loaded behind this overlay, so a poll (gamesettings.lua's
-- press/release pattern) drops the overlay ourselves on a real click.
local P = { done = false, down = false, loginPath = nil, dropUntil = 0, at = 0 }
local HIDDEN = 2

local function live(path)
    if not path then return nil end
    local o = StaticFindObject(path)
    if o and o:IsValid() then return o end
end
local function offlineFlag()
    local f = io.open(PROJECT .. "bridge/offline_backend", "r")
    if f then f:close() return true end
    return false
end

-- The native enter-menu step (spawn the lobby character + show the main overlay) never runs when the social
-- handshake stalls or is skipped -- it is tied to the PGOS connection, not to the title click. The overlay object
-- itself exists from world load (gamesettings.lua and outfits.lua reach it the same way), so while the title is
-- dropping, show it ourselves: the top bar and menus appear even when the native step did not run.
local function showLobby()
    if P.ovShown then return end
    for _, w in ipairs(FindAllOf("SIGIS_MainOverlay_C") or {}) do
        local name = X.valid(w) and w:GetFullName():gsub("^%S+ ", "")
        if name and name:find("Transient", 1, true) then
            pcall(function() w:SetVisibility(0) end)
            pcall(function() w:AddToViewport(0) end)
            -- the instance was never natively constructed (enter-menu skipped), so its brushes and
            -- textures were never set up: run Construct so the lobby art gets built, not a white box
            local ok, err = pcall(function() w:NativeConstruct() end)
            P.ovShown = true
            X.log("splash: lobby overlay shown by mod (construct " .. (ok and "ok" or tostring(err)) .. ")")
            local tab = StaticFindObject(name .. ".WidgetTree.MM_CoreMM_TabBtns_1")
            local pg = FindFirstOf("PgosOverlay_BP_C")
            X.log(("splash: diag tab=%s pgosVis=%s"):format(
                (tab and tab:IsValid()) and "ok" or "missing",
                pg and tostring(pg:GetVisibility()) or "none"))
            return
        end
    end
end

function S.clickPlay()
    if P.done then return end
    local now = os.clock()
    if now < P.at then return end
    P.at = now + 0.1
    local login = live(P.loginPath)
    if not login then
        for _, w in ipairs(FindAllOf("SIGIS_LoginWidget_C") or {}) do
            if w:GetFullName():find("/Engine/Transient", 1, true) then login = w break end
        end
    end
    if not (login and X.valid(login)) then return end
    if P.dropUntil > 0 then
        -- the widget's own Tick may put the title back: keep dropping it for a few seconds after the click
        if now >= P.dropUntil then P.done = true return end
        if login:IsVisible() then pcall(function() login:SetVisibility(HIDDEN) end) end
        local pgos = FindFirstOf("PgosOverlay_BP_C")
        if X.valid(pgos) then pcall(function() pgos:SetVisibility(HIDDEN) end) end
        showLobby()
        return
    end
    if not login:IsVisible() then return end
    local play = login.MM_GenericSmallBtn01_1
    local inner = X.valid(play) and play.Btn_Main
    if not X.valid(inner) then return end
    local down = inner:IsPressed()
    local click = P.down and not down
    P.down = down
    if not click or not offlineFlag() then return end
    P.loginPath = login:GetFullName():gsub("^%S+ ", "")
    P.dropUntil = now + 30 -- long: the title and the social overlay both re-show themselves after a little while
    X.log("splash: PLAY pressed -- offline, title dropped, lobby exposed")
end

return S
