-- The splash screen after the intro: the trailer's title in place of the game's logo, and our line in the footer. The
-- logo is pre-rendered by trailer/make_menu_logo.py (the trailer's font isn't in the game), as in loading.lua.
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

-- The title and the login are the game's own (crates/pve-mod/src/login.rs sends the two events it waits for). What is
-- left here re-opens the menu after a raid.
local P = {}
-- The native enter-menu step never runs offline (it is tied to the social handshake). The game's own
-- post-login entry point is the main overlay's AfterLoginOpenMainMenu(), which the native MainHUD calls
-- after login (GetInGameOverlay -> DynamicCast -> AfterLoginOpenMainMenu). Call that on the game's overlay
-- and the menu opens the way the live flow opens it. Only if that fails, fall back to building a copy with
-- WidgetBlueprintLibrary:Create (the crew.lua/missions.lua pattern).
local OVL = "/SIGISPlugin/Widgets/MainMenu/SIGIS_MainOverlay.SIGIS_MainOverlay_C"

-- The bottom-left launch cluster (START MATCHMAKING + MODE/REGION + party slots) is shown by the game's own
-- SIGIS_MenuMain:FirstLoginToMainMenu_ShowMatchmakingArea on first login; offline that never runs, so the
-- cluster stays hidden even though its widgets exist (lobbylabel finds and relabels the launch button).
-- Call the game's own show function, force the area widget and the button visible as backup.
-- Vanilla reference: docs/shot-vanilla-play-tab-0755.png
local function showMatchmakingArea(quiet)
    -- Keep-alive, evidence-based (probe 2026-12-22 14:57 UTC): while the cluster is absent the
    -- transient launch button reads hidden, and the game's own show call is the only restore --
    -- SetMatchmakingState and the team-state delegate are empty stubs in this build, and the PGOS
    -- state callbacks that restore the cluster online never fire offline (Kismet: the show function
    -- is an ubergraph stub; the button's own ChangeMatchmakingState even gates on
    -- PGOS_MatchmakingButtonEnabled). So: cache the handle once, then on each 2 s pass restore
    -- through the game's own show call ONLY when the cached button or its outer chain reads hidden,
    -- with a 3 s cooldown. No unconditional fade replay (that was the flash), no view closing (that
    -- was the REGION/MODE fight), and no FindAllOf sweep per tick (the cached handle killed the
    -- background stutter too).
    if not (P.cbtn and X.valid(P.cbtn)) then
        -- the live instance carries /Engine/Transient (same marker splash.apply uses); a
        -- blueprint-template object's SetVisibility is a no-op on the live tree, and the earlier
        -- cache could pick the template -- the deep dump showed a fully-hidden chain that the
        -- fixups never changed.
        -- Prefer the Captain copy: the hidden-node walk below tracks P.cbtn's chain, and the captain
        -- view switch (below) collapses the Crewmember copy -- caching that one made the keep-alive
        -- read it hidden and show it back, the extra orange strip under the cluster (probe v41b,
        -- 2026-12-22). The Captain copy is the one that stays visible in the captain view.
        local any, captain = nil, nil
        for _, btn in ipairs(Cache.all("Crew_LaunchToMatchBtn_SubWidget_C") or {}) do
            if X.valid(btn) then
                local name = ""
                pcall(function() name = btn:GetFullName() end)
                if name:find("/Engine/Transient", 1, true) then
                    if not captain and name:find("SubWidget_Captain", 1, true) then captain = btn end
                    if not any then any = btn end
                end
            end
        end
        P.cbtn = captain or any
    end
    if not (P.cbtn and X.valid(P.cbtn)) then return end
    -- The hide lives on a PARENT WIDGET in the tree, not on the button's UObject outer chain --
    -- GetOuter skips widget parents entirely (the tree dump and the old walk both proved it), so
    -- the walk uses GetParent and records every hidden node to restore.
    local hidden, w = false, P.cbtn
    local fixups = {}
    for _ = 1, 12 do
        if not (w and X.valid(w)) then break end
        local vis = true
        pcall(function() vis = w:IsVisible() end)
        if not vis then
            hidden = true
            fixups[#fixups + 1] = w
        end
        local parent = nil
        pcall(function() parent = w:GetParent() end)
        if not (parent and X.valid(parent)) then break end
        w = parent
    end
    if P.mmHidden then hidden = true end
    if not hidden then return end
    local now = os.clock()
    if now < (P.reAt2 or 0) then return end
    P.reAt2 = now + 3
    for _, mm in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        if X.valid(mm) then
            pcall(function() return mm:FirstLoginToMainMenu_ShowMatchmakingArea() end)
            break
        end
    end
    for _, h in ipairs(fixups) do
        if X.valid(h) then pcall(function() h:SetVisibility(0) end) end
    end
    -- and the menu widget itself: the deep dump showed the WHOLE chain hidden (even the root
    -- panels that host the drawn top bar), so the live MenuMain's own visibility has to go too.
    for _, mm in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local name = ""
        pcall(function() name = mm:GetFullName() end)
        if X.valid(mm) and name:find("/Engine/Transient", 1, true) then
            pcall(function() mm:SetVisibility(0) end)
        end
    end
    P.mmHidden = nil
    P.restoreCount = (P.restoreCount or 0) + 1
    if P.restoreCount <= 3 then
        X.log(("splash: launch cluster restored via the game's own show call (#%d)"):format(P.restoreCount))
    end
end

-- The game's own social overlay (PgosOverlay_BP): the lobby's left side bar with its gear and door
-- (docs/shot-vanilla-friends-panel-rail.png). It needs the social sign-in, which our server answers;
-- the game's own visibility call builds it. The lobby screen looks the bar up when StartMainMenu
-- builds it and binds the gear and door then, so it has to exist before that.
local function showRailBack()
    local pgos = FindFirstOf("PgosOverlay_BP_C")
    if not X.valid(pgos) then
        local lib = StaticFindObject("/Script/PgosWeaver.Default__PgosBlueprintFunctionLibrary")
        local ok, err = pcall(function() lib:SetOverlayVisibility(true) end)
        X.log(("splash: PGOS social overlay built ok=%s %s"):format(tostring(ok), ok and "" or tostring(err)))
        return
    end
    local vis = true
    pcall(function() vis = pgos:IsVisible() end)
    -- 4 = SelfHitTestInvisible, what the game uses: the empty part of the overlay passes clicks through
    if not vis then pcall(function() pgos:SetVisibility(4) end) end
end

-- Vanilla opens the menu chrome (and with it the lobby's social rail) from the login widget's
-- own success handler: SIGIS_LoginWidget calls SIGIS_MasterMenu:LogInSuccess() (Kismet:
-- mainmenu_kismet_disasm.txt ~69712), which runs on into StartMainMenu. Offline the title is
-- dropped instead of logging in, so that chain never runs and the chrome is never built -- the
-- patches that hid/unhid individual widgets were fighting this gap. Call the vanilla chain's own
-- menu-open step once the lobby is exposed; the social dial lives in the account layer
-- (LogInSuccess), so StartMainMenu alone builds the menu without dialing (which is what flashed
-- the "social service unavailable" toast when Initialise_PGOS_Systems ran it).
local function vanillaMenuOpen()
    if P.menuOpen then return end
    P.menuOpen = true
    showRailBack() -- before StartMainMenu: the lobby screen binds the bar's gear and door as it is built
    for _, mm in ipairs(FindAllOf("SIGIS_MasterMenu_C") or {}) do
        if X.valid(mm) then
            -- LogInSuccess() was tried 2026-12-22 (crash UE4CC-...2963C055): the dial runs on the
            -- account layer and crashes inside nakama-cpp.dll (stack: UE4SS lua -> exe 0x92310f..
            -- -> nakama-cpp +7c2fc). StartMainMenu alone builds the menu without the dial.
            local ok, err = pcall(function() mm:StartMainMenu() end)
            X.log(("splash: MasterMenu StartMainMenu called (the vanilla post-login menu-open) ok=%s %s")
                :format(tostring(ok), ok and "" or tostring(err)))
        end
    end
end


local function showLobby()
    if P.ovShown then return end
    local ov = nil
    local gi = FindFirstOf("SIGIS_ExampleGameInstance_C")
    if X.valid(gi) then
        local ok, o = pcall(function() return gi:GetInGameOverlay() end)
        if ok and X.valid(o) then ov = o end
    end
    if not ov then
        for _, w in ipairs(Cache.all("SIGIS_MainOverlay_C") or {}) do
            local name = X.valid(w) and w:GetFullName():gsub("^%S+ ", "")
            if name and name:find("Transient", 1, true) then ov = w break end
        end
    end
    if ov and X.valid(ov) then
        local ok, err = pcall(function() return ov:AfterLoginOpenMainMenu() end)
        if ok then
            P.ovShown = true
            P.ovObj = ov -- kept for the settings-view close in showMatchmakingArea
            -- identity in the log: the 2026-12-23 black screen survived an ok=true open, so the
            -- next one has to say WHICH instance was opened
            X.log(("splash: AfterLoginOpenMainMenu called on %s (gi %s) -- the game's own menu-open"):format(
                tostring(ov:GetFullName():gsub("^%S+ ", "")),
                tostring(gi and gi:GetFullName():gsub("^%S+ ", "") or "?")))
            vanillaMenuOpen()
            showMatchmakingArea()
            return
        end
        X.log("splash: AfterLoginOpenMainMenu failed: " .. tostring(err) .. " -- building a copy instead")
    end
    local pc = require("cache").menuPc()
    if not (pc and X.valid(pc)) then return end
    local wbl = X.lib("/Script/UMG.Default__WidgetBlueprintLibrary")
    local cls = X.lib(OVL)
    if X.valid(wbl) and X.valid(cls) then
        local ok, w = pcall(function() return wbl:Create(pc, cls, pc) end)
        if ok and X.valid(w) then
            pcall(function() w:SetVisibility(0) end)
            pcall(function() w:AddToViewport(0) end)
            -- a created overlay starts on no page: press LOADOUT's tab (state 1, lobbylabel.lua) through the
            -- overlay's own handler so the gear/character screen is what appears (2 = the trade page)
            local press = pcall(function() return w:CoreMM_Tab_Pressed(1) end)
            local name = w:GetFullName():gsub("^%S+ ", "")
            local play = StaticFindObject(name .. ".WidgetTree.MM_CoreMM_TabBtns_Play")
            X.log(("splash: overlay created+shown, tab-press %s, playTab=%s"):format(
                press and "ok" or "failed", play and "ok" or "missing"))
            P.ovShown = true
            vanillaMenuOpen()
            showMatchmakingArea()
            return
        end
        X.log("splash: overlay create failed: " .. tostring(w))
    end
    -- fallback: the unconstructed instance, better than nothing
    for _, w in ipairs(Cache.all("SIGIS_MainOverlay_C") or {}) do
        local name = X.valid(w) and w:GetFullName():gsub("^%S+ ", "")
        if name and name:find("Transient", 1, true) then
            pcall(function() w:SetVisibility(0) end)
            pcall(function() w:AddToViewport(0) end)
            P.ovShown = true
            X.log("splash: lobby overlay shown by mod (native enter-menu did not run)")
            return
        end
    end
end

-- One-shot post-raid probe (black screen 2026-12-23): the re-open logged ok=true while the overlay
-- and MenuMain both read visible, yet the viewport stayed black. Seconds after the re-open, log the
-- world's UI instances so the next raid says which half is broken (menu chain vs renderer). Once per
-- raid, everything pcall-guarded.
local function reopenProbe()
    local lines = {}
    for _, w in ipairs(Cache.all("SIGIS_MainOverlay_C") or {}) do
        local n, vis = "?", false
        pcall(function() n = w:GetFullName():gsub("^%S+ ", "") vis = w:IsVisible() end)
        lines[#lines + 1] = ("%s visible=%s"):format(n, tostring(vis))
    end
    local mmVis = "none"
    for _, mm in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local n = ""
        pcall(function() n = mm:GetFullName() end)
        if n:find("Transient", 1, true) then
            pcall(function() mmVis = tostring(mm:IsVisible()) end)
            break
        end
    end
    local emVis = "none"
    for _, w in ipairs(FindAllOf("SIGIS_EndMatch_C") or {}) do
        local n = ""
        pcall(function() n = w:GetFullName() end)
        if n:find("Transient", 1, true) then
            pcall(function() emVis = tostring(w:IsVisible()) end)
            break
        end
    end
    X.log(("splash: reopen probe -- overlays[%d]: %s | live MenuMain visible=%s | EndMatch visible=%s"):format(
        #lines, table.concat(lines, ", "), tostring(mmVis), tostring(emVis)))
    -- The game's own return-to-menu (ClientReturnToMainMenuWithTextReason -- the pause menu's Main
    -- Menu and the QUIT tab's raid path) opens the end-match view on the menu overlay. Offline its
    -- data and its close flow never run, so the full-screen widget stays up over the lobby: that is
    -- the black screen (2026-12-23 -- hiding the transient copies live brought the menu back, while
    -- a console-only travel, which never opens EndMatch, rendered fine). Hide them once, here, by
    -- the time the settle + re-open have run; the summary had its moment before the menu settled.
    local hid = 0
    for _, w in ipairs(FindAllOf("SIGIS_EndMatch_C") or {}) do
        local n = ""
        pcall(function() n = w:GetFullName() end)
        if n:find("Transient", 1, true) then
            pcall(function() w:SetVisibility(2) end)
            hid = hid + 1
        end
    end
    if hid > 0 then
        X.log(("splash: reopen probe -- hid %d stuck end-match widget(s) (the return-to-menu left them up)"):format(hid))
    end
end

-- Post-raid black screen (docs/PLAYTEST.md "menu-reload-picks-up-a-dead-world"): after a raid the
-- game travels back to a fresh main-menu world but never re-runs the menu-open chain, so the
-- viewport renders black while mod widgets rebuild onto the dead instance. Once the game's own end
-- screen has been up and then gone, re-run the login's proven menu-open against the new overlay.
function S.postRaidReopen()
    -- 1 Hz guard (this is a cheap class read, but the tick stays throttled like every other pass)
    local now = os.clock()
    if now < (P.prAt or 0) then return end
    P.prAt = now + 1
    -- The player controller's class is the game's own raid/menu discriminator (pve-mod's widgets::in_menu uses it too): MainPlayerController_C
    -- in a raid, MenuPlayerController_C back at the menu. After a raid the game travels to a fresh
    -- menu world but never re-runs the menu-open chain (the black screen), so watch for the flip
    -- raid->menu and re-open once, after a settle like pve-mod's quit SETTLE. No widget scan: the
    -- EndMatch widget pre-exists in a raid-free lobby (run77's title-over-lobby loop came from that).
    local pc = X.pc and X.pc()
    if not (pc and X.valid(pc)) then return end
    local cls = pc:GetClass():GetFName():ToString()
    if cls == "MainPlayerController_C" then
        P.inRaidNow = true
        return
    end
    if cls == "MenuPlayerController_C" then
        -- The countdown must fire from INSIDE this branch: it returns every tick while the
        -- controller is a menu controller, so a reopen check placed after it can never run
        -- (that ordering is why the black screen survived the earlier fix attempts).
        if P.reopenAt and now >= P.reopenAt then
            P.reopenAt = nil
            P.ovShown = false
            P.menuOpen = false
            X.log("splash: post-raid -- re-running the menu-open against the new world")
            showLobby()
            P.reopenProbe = now + 5
            return
        end
        if P.reopenProbe and now >= P.reopenProbe then
            P.reopenProbe = nil
            reopenProbe()
            return
        end
        if P.inRaidNow and not P.reopenAt then
            P.inRaidNow = false
            P.reopenAt = now + 6
            X.log("splash: raid ended (controller back to menu); menu re-open in 6 s settle")
        end
        return
    end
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
