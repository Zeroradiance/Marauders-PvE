-- The splash screen after the intro: the trailer's title in place of the game's logo, and our line in the footer. The
-- logo is pre-rendered by trailer/make_menu_logo.py (the trailer's font isn't in the game), as in loading.lua.
local Cache = require("cache") -- the menu's widget lists, without a search of every object each time
local PROJECT = require("pveproject") -- the install folder (".../MaraudersPvE/"), written by scripts/mode.ps1
local S = {}
local X -- context from main.lua: log, valid, lib

local LOGO = PROJECT .. "assets/menu/logo.png"
local LOGO_W, LOGO_H = 460, 107 -- the game's logo box was 410x80; it grows upward, the buttons stay put
local CREDIT = "Marauders is being developed by a small team from the UK. Offline PvE was created via Claude Code and is not affiliated with the original developer and publisher."

-- Title-screen bar after a raid (user report 2026-12-23): the return-to-menu leaves the game's tab
-- bar (MM_CoreMM_TabBtns) up over the bare title screen, and offline the menu page never comes back
-- (the hybrid: bar over splash, no page). The boot menu-open reaches the real page state -- bar over
-- the page is vanilla and is never touched -- so the hybrid is only ever the post-raid state: clean
-- it there (reopenProbe), once per reopen. Template copies (path /SIGISPlugin/) are never touched.
local function collapseTitleBar()
    local n = 0
    for _, w in ipairs(Cache.all("MM_CoreMM_TabBtns_C") or {}) do
        local full = ""
        pcall(function() full = w:GetFullName() end)
        if full:find("/SIGISPlugin/", 1, true) or not X.valid(w) then
            -- template or dead: never touch
        else
            local vis = true
            pcall(function() vis = w:IsVisible() end)
            if vis then
                pcall(function() w:SetVisibility(1) end)
                n = n + 1
            end
        end
    end
    if n > 0 then
        X.log(("splash: collapsed %d tab-bar cop%s left over the title screen by the return-to-menu"):format(
            n, n == 1 and "y" or "ies"))
    end
end

-- Mirror of collapseTitleBar for the page state: the vanilla lobby shows this bar over the menu
-- page, but the reopen's collapse leaves it down, so a page that comes back after a raid would
-- lose its tab row. The keep-alive (which only runs with the title down) calls this; the title
-- state stays clean via collapseTitleBar.
local function showTitleBar()
    local n = 0
    for _, w in ipairs(Cache.all("MM_CoreMM_TabBtns_C") or {}) do
        local full = ""
        pcall(function() full = w:GetFullName() end)
        if full:find("/SIGISPlugin/", 1, true) or not X.valid(w) then
            -- template or dead: never touch
        else
            -- PRESTIGE is owned by the game's own data gate (kismet ~423120: collapsed below
            -- player level 50 via GetPlayersLevel/CalculatePlayersLevelFromXP); re-showing it
            -- against that writer was the blink the user saw 2026-12-23. Single writer: the
            -- level gate decides; the profile seeding (backend playerstats TotalXP) is what
            -- makes the game show it. Everything else keeps the keep-alive re-show.
            -- Keyed on the widget name: tostring(GetText()) yields "FText: <ptr>", so a label
            -- read can never match — the name suffix is what the census proved reliable.
            if full:find("TabBtns_Prestige", 1, true) then
                -- skipped on purpose
            else
                local vis = false
                pcall(function() vis = w:IsVisible() end)
                if not vis then
                    pcall(function() w:SetVisibility(0) end)
                    n = n + 1
                end
            end
        end
    end
    if n > 0 then
        X.log(("splash: re-showed %d tab-bar cop%s for the menu page"):format(
            n, n == 1 and "y" or "ies"))
    end
end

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

-- PLAY before the game's backend login finishes crashes inside nakama-cpp.dll (a null read under the button's handler).
-- The 60 s startup video used to cover that window; with it skipped (config/skip_intro.txt) the splash is up ~6 s
-- before the login. So PLAY stays hidden (layout kept) until the game instance has its Nakama player id. Called every
-- frame from the director's tick; looks at most once a second, and never again once the login is done, the raid world
-- is up, or two minutes have passed (the startup crash window is long gone by then).
local G = { done = false, at = 0, start = 0 }
function S.gatePlay()
    if G.done then return end
    local now = os.clock()
    if G.start == 0 then G.start = now end
    -- The gate only means something while the menu is on screen. Offline the session never sets
    -- NakamaPlayerID, so with no stop condition the login-widget scan (FindAllOf, ~63 ms a call)
    -- ran for the whole session, raid included — a third of GameThread and fps 5 (profile.txt,
    -- boot-21). Stop when the world is not MainMenu, or two minutes in.
    if now - G.start > 120 then G.done = true return end
    if X.valid(G.gi) then
        local okw, world = pcall(function() return G.gi:GetWorld() end)
        if okw and X.valid(world) and not world:GetFullName():find("/Maps/MainMenu", 1, true) then
            G.done = true return
        end
    end
    if now < G.at then return end
    G.at = now + 1
    if not X.valid(G.gi) then G.gi = FindFirstOf("SIGIS_ExampleGameInstance_C") end
    if not X.valid(G.login) then
        G.login = nil
        for _, w in ipairs(Cache.all("SIGIS_LoginWidget_C") or {}) do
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

-- The live lobby carries the PGOS social rail on its left edge (profile/friends/chat/mail icons,
-- cog+exit at the bottom: docs/shot-vanilla-friends-panel-rail.png). Offline it either stays down
-- or is never built at all: the drop window below hides it, and offline the game never
-- constructs it (the PGOS handshake gates that). Show it back through the game's own visibility
-- call when hidden; when absent, ask the game's Initialise_PGOS_Systems first and build the widget
-- as a fallback; logs which state it found so a bare run says what happened.
local function showRailBack(quiet)
    local pgos = FindFirstOf("PgosOverlay_BP_C")
    if X.valid(pgos) then
        local vis = true
        pcall(function() vis = pgos:IsVisible() end)
        if not vis then
            pcall(function() pgos:SetVisibility(0) end)
            if not P.railLogged then
                P.railLogged = true
                X.log("splash: PGOS social rail shown back (the live lobby's left icon bar)")
            end
        elseif not P.railLogged then
            P.railLogged = true
            X.log("splash: PGOS social rail already visible")
        end
        return
    end
    -- The widget is absent, not hidden: the game only builds the PGOS overlay when the social
    -- handshake completes, which never happens offline (log 2026-12-22 14:35:40 UTC), and the
    -- overlay's contents come from that service, so forcing it does not help: the game's own
    -- Initialise_PGOS_Systems (60ce491c) dials social and flashes "social service is temporarily
    -- unavailable", and a WidgetBlueprintLibrary:Create copy draws empty (both tried 2026-12-22,
    -- both reverted). The rail returns with the backend's social handshake; until then log once
    -- and leave the game's lobby as the single view.
    if not P.railLogged then
        P.railLogged = true
        X.log("splash: PGOS social rail widget absent offline -- it needs the social handshake; deferred to the backend")
    end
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

-- lobby-open signal for pvesocial: the side rail must only draw once the lobby is exposed,
-- not on the splash/title screen (user 2026-12-23).
S.lobbyOpen = function() return P.menuOpen == true end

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

-- Vanilla parity (user 2026-12-23): the post-raid splash is the bare title; the bottom-left
-- launch cluster lives in the live MenuMain and the social rail in PgosOverlay_BP -- both belong
-- to the menu page. The reopen's own showLobby() re-shows the cluster (FirstLogin... restore path),
-- so collapse the page chrome once here, same shape as collapseTitleBar: live transient copies
-- only, templates under /SIGISPlugin/ never touched. The PLAY-press watch (clickPlay) re-exposes
-- the lobby when the player wants it again.
local function collapseBottomChrome()
    local n = 0
    for _, mm in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local full = ""
        pcall(function() full = mm:GetFullName() end)
        if X.valid(mm) and full:find("/Engine/Transient", 1, true) then
            local vis = true
            pcall(function() vis = mm:IsVisible() end)
            if vis then
                pcall(function() mm:SetVisibility(2) end)
                -- tell showMatchmakingArea the page chrome is down on purpose, so its keep-alive
                -- restores the chain instead of early-returning on a "nothing hidden" walk; the
                -- stale cached button (old world) must not gate the walk either.
                P.mmHidden = true
                P.cbtn = nil
                n = n + 1
            end
        end
    end
    local pgos = FindFirstOf("PgosOverlay_BP_C")
    if X.valid(pgos) then
        local vis = true
        pcall(function() vis = pgos:IsVisible() end)
        if vis then
            pcall(function() pgos:SetVisibility(2) end)
            n = n + 1
        end
    end
    if n > 0 then
        X.log(("splash: collapsed %d lobby chrome cop%s (MenuMain/rail) left over the title by the return-to-menu")
            :format(n, n == 1 and "y" or "ies"))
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
    collapseTitleBar()
    collapseBottomChrome()
end

-- Post-raid black screen (docs/PLAYTEST.md "menu-reload-picks-up-a-dead-world"): after a raid the
-- game travels back to a fresh main-menu world but never re-runs the menu-open chain, so the
-- viewport renders black while mod widgets rebuild onto the dead instance. Once the game's own end
-- screen has been up and then gone, re-run the login's proven menu-open against the new overlay.
function S.postRaidReopen()
    if not P.menuOpen then return end
    -- 1 Hz guard (this is a cheap class read, but the tick stays throttled like every other pass)
    local now = os.clock()
    if now < (P.prAt or 0) then return end
    P.prAt = now + 1
    -- The player controller's class is the game's own raid/menu discriminator (quit.lua): MainPlayerController_C
    -- in a raid, MenuPlayerController_C back at the menu. After a raid the game travels to a fresh
    -- menu world but never re-runs the menu-open chain (the black screen), so watch for the flip
    -- raid->menu and re-open once, after a settle like quit.lua's LEAVE_SETTLE. No widget scan: the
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

-- FindAllOf("SIGIS_LoginWidget_C") costs ~25-60 ms; clickPlay used to rerun it whenever the cached
-- loginPath was stale (10 Hz beat = ~92 scans/10 s, a quarter of GameThread; boot-23 frames line).
-- live(P.loginPath) stays the cheap fast path; full scans are rate-limited to once per 2 s.
local function findLogin()
    local login = live(P.loginPath)
    if login and X.valid(login) then return login end
    local now = os.clock()
    if (P.scanAt or 0) > now then return nil end
    P.scanAt = now + 2
    for _, w in ipairs(Cache.all("SIGIS_LoginWidget_C") or {}) do
        local ok, n = pcall(function() return w:GetFullName() end)
        if ok and n:find("/Engine/Transient", 1, true) then return w end
    end
    return nil
end

-- The title parks itself in the SYSTEM: FAIL / CONNECTION TO BACKEND panel when the native
-- login gate (CheckCompletlyLoggedInYet: platform id + auth token) never completes — offline
-- that gate waits on the PGOS handshake the house backend has not finished yet. The game's own
-- ready-state functions are the parity door: SwitchToLoginState(0) = the normal login border
-- (kismet: state 3 = Border_LogginFailed, state 0 = Border_Login), Set_LoginButtonLook(false) =
-- enabled button + ready look and hides Border_ConnectingToBackend. The widget's Tick can
-- re-park the failure, so this is a 1 Hz write-when-wrong while the failed panel reads up —
-- same shape as the post-done watch below. Vanilla parity: with a real Steam/PGOS the native
-- gate completes and the widget never fails, so this only ever runs behind offlineFlag().
local function unfailLogin(login)
    -- One-shot probe: what does the live widget actually carry? (the run42 gate hid behind a
    -- guessed Border_LogginFailed read that never matched; name what is there instead.)
    if not P.unfailLogged then
        P.unfailLogged = true
        local bf = login.Border_LogginFailed
        local cb = login.Border_ConnectingToBackend
        local okV, vis = pcall(function() return bf ~= nil and bf:IsVisible() end)
        local okV2, vis2 = pcall(function() return cb ~= nil and cb:IsVisible() end)
        X.log(("splash: unfail probe: Border_LogginFailed present=%s visible=%s | Border_ConnectingToBackend present=%s visible=%s"):format(
            tostring(bf ~= nil), tostring(okV and vis), tostring(cb ~= nil), tostring(okV2 and vis2)))
    end
    local okS, eS = pcall(function() return login:SwitchToLoginState(0) end)
    local okB, eB = pcall(function() return login:Set_LoginButtonLook(false) end)
    if okS and okB then
        if not P.unfailDone then
            P.unfailDone = true
            X.log("splash: login widget re-switched to the ready look (game's own SwitchToLoginState(0) + Set_LoginButtonLook(false))")
        end
    elseif not P.unfailErr then
        P.unfailErr = true
        X.log(("splash: unfail calls failed: SwitchToLoginState ok=%s %s | Set_LoginButtonLook ok=%s %s"):format(
            tostring(okS), tostring(eS), tostring(okB), tostring(eB)))
    end
end

-- Shared title-drop: the watcher's real click and the Enter keybind both call this. The Enter
-- path exists because on this Wayland session pointer presses may never reach the splash
-- button widget (a dead physical click left no trace while IsEnabled read true), while the
-- keyboard lands (F8/F9 precedent). Same drop either way.
local function dropNow(cause, want)
    if P.dropUntil > 0 then return end
    -- want = the login widget the caller already holds. findLogin's 2 s scan rate limit
    -- returns nil on the same tick that armed the watch (clickPlay spent it), which
    -- silently ate the drop on run47: the press was caught, the drop returned on a nil.
    local login = want or findLogin()
    if not (login and X.valid(login)) then return end
    P.loginPath = login:GetFullName():gsub("^%S+ ", "")
    P.dropUntil = os.clock() + 30 -- long: the title and the social overlay both re-show themselves after a little while
    X.log("splash: " .. cause .. " -- offline, title dropped, lobby exposed")
end

function S.clickPlay()
    -- Raid: the title/lobby widgets this watcher restores do not exist in a raid world, and its
    -- keep-alive passes are FindAllOf/FindFirstOf full-heap scans (~65 ms each; profile.txt logged
    -- 20 of them per 10 s during raids, 2026-12-24). The raid->menu flip is postRaidReopen's job.
    local rpc = X.pc and X.pc()
    if rpc and X.valid(rpc) and rpc:GetClass():GetFName():ToString() == "MainPlayerController_C" then
        return
    end
    if P.done then
        -- The game's own state handler re-hides the launch cluster a few seconds after the one-shot
        -- show (seen on build 68: area=valid at show time, hidden again ~50 s later). The 2 s pass
        -- is now write-when-hidden only: it restores visibility of links the game hid and otherwise
        -- does nothing -- no fade replay, no view closing -- which is what stopped the bottom UI
        -- flashing every cycle.
        local now0 = os.clock()
        -- Post-raid the game puts the bare title back over the fresh menu world (vanilla's
        -- post-match screen). While that title is up the lobby chrome (bottom launch cluster +
        -- social rail) must stay down -- they belong to the menu page, not the title (user
        -- 2026-12-23: lobby UI over the splash) -- and the PLAY-press watch has to re-arm so
        -- the launch door still works from this title. Returning here also gates the 2 s
        -- keep-alive below, which is what used to restore the cluster over the title.
        local login = findLogin()
        if login and X.valid(login) and login:IsVisible() then
            if not P.titleBackLogged then
                P.titleBackLogged = true
                X.log("splash: bare title back over the post-raid menu -- lobby chrome stays down, PLAY-press watch re-armed")
            end
            P.dropUntil = 0
            P.done = false
            return
        end
        P.titleBackLogged = nil
        -- One-shot, from the Kismet dump (examplebi_kismet_disasm.txt): the GameInstance init
        -- binds RaidHUD.RecommendedRegionReturn and then, with NO saved region, fires the PGOS
        -- recommended-region query; offline that query fails and the game opens its official
        -- REGION PREFERENCE page, which alternates with the cluster. With SG_RegionSettings
        -- populated the init skips the query ("Have region saved already") and the page never
        -- opens. SetAndSaveRegionSelect is the game's own function -- the region buttons call
        -- the same one -- so this is vanilla parity, not a workaround.
        if not P.regionSet then
            P.regionSet = true
            -- F9 probe showed GetOwningPlayerController is not exposed on widgets in this build;
            -- the GameInstance is itself a SIGIS_ExampleGameInstance_C object, so find it direct.
            local mm = FindFirstOf("SIGIS_MenuMain_C")
            local saved = false
            for _, gi in ipairs(FindAllOf("SIGIS_ExampleGameInstance_C") or {}) do
                if X.valid(gi) then
                    local ok = pcall(function() gi:SetAndSaveRegionSelect(0) end)
                    if ok then
                        X.log("splash: SetAndSaveRegionSelect(0) ok -- init skips the PGOS region query next boot")
                        saved = true
                        break
                    end
                end
            end
            if not saved then
                for _, gi in ipairs(FindAllOf("SIGIS_ExampleGameInstance_C") or {}) do
                    if X.valid(gi) then
                        local ok = pcall(function() gi:SaveRegionSetting(0) end)
                        X.log("splash: region-save fallback SaveRegionSetting(0) ok=" .. tostring(ok))
                        if ok then saved = true break end
                    end
                end
            end
            if not saved then X.log("splash: region-save: no working route") end
            -- and close the official region page if it opened while the title was being dropped
            local ok2, err2 = pcall(function()
                if mm and X.valid(mm) then
                    mm:ForceCloseCrew_RegionSelect()
                    X.log("splash: ForceCloseCrew_RegionSelect ok")
                end
                local mmw = FindFirstOf("SIGIS_MatchMaking_C")
                if mmw and X.valid(mmw) and mmw:IsVisible() then
                    mmw:FakeGoBackPress_Matchmaking()
                    X.log("splash: region page was open; FakeGoBackPress_Matchmaking ok")
                end
            end)
            if not ok2 then X.log("splash: region-page close failed: " .. tostring(err2)) end
        end
        if now0 >= (P.reAt or 0) then
            P.reAt = now0 + 2
            showTitleBar()
            showMatchmakingArea(true)
            showRailBack(true)
            -- Offline the PGOS crew/lobby push never arrives, so the game's own crew-data
            -- refresh -- the branch that writes MODE/REGION from the savegame and renders the
            -- crew-slot "+" boxes -- never runs on its own (probe v38, 2026-12-22: calling it
            -- settled the row; docs/shot-v38-crop.png). The entry points are the game's own
            -- functions on MenuMain, same category as SetAndSaveRegionSelect above: the mod
            -- only triggers them. Vanilla-parity end state is the backend answering the
            -- crew queries so the game's own PGOS callback fires (see PORT-PLAN backlog).
            if not P.crewRefreshed then
                local live = nil
                for _, w in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
                    local ok, n = pcall(function() return w:GetFullName() end)
                    if ok and n:find("Transient", 1, true) then live = w break end
                end
                if live then
                    local ok1, e1 = pcall(function() return live:FORCE_CrewDataUpdate_NoCaptainCheck() end)
                    local ok2, e2 = pcall(function() return live:PGOS_RefreshMyCurrentCrewInfo() end)
                    local ok3, e3 = pcall(function() return live:New_RefreshCrewInfo_OldSystem() end)
                    if ok1 and ok2 and ok3 then
                        P.crewRefreshed = true
                        X.log("splash: crew-data refresh called -- MODE/REGION + crew slots settled")
                    else
                        X.log("splash: crew refresh pending ok=" .. tostring(ok1) .. "," ..
                            tostring(ok2) .. "," .. tostring(ok3) .. " " ..
                            tostring(e1 or e2 or e3))
                    end
                end
            end
            -- Vanilla parity: the captain view. PGOS_CrewOrCaptainView is the game's own switch
            -- (Kismet disasm 100599-100690): captain -> Captain launch copy + MODE/REGION visible,
            -- crewmember copy collapsed; crewmember -> the reverse. Offline it never runs, so the
            -- lobby draws BOTH launch-button copies stacked (the extra orange strip under the
            -- cluster is the crewmember copy, probe v41) and the button parks in the ready look.
            -- Pull the triggers once; the game's own logic does the work. ChangeMatchmakingState(0)
            -- is the Captain copy's own idle state (disasm 11571): the START MATCHMAKING border.
            if not P.viewSet then
                local mmLive, captain = nil, nil
                for _, w in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
                    local ok, n = pcall(function() return w:GetFullName() end)
                    if ok and n:find("/Engine/Transient", 1, true) then mmLive = w break end
                end
                for _, w in ipairs(Cache.all("Crew_LaunchToMatchBtn_SubWidget_C") or {}) do
                    local ok, n = pcall(function() return w:GetFullName() end)
                    if ok and n:find("/Engine/Transient", 1, true) and n:find("SubWidget_Captain", 1, true) then
                        captain = w break
                    end
                end
                local okV = false
                if mmLive then okV = pcall(function() return mmLive:PGOS_CrewOrCaptainView(true) end) end
                local okS = false
                if captain then okS = pcall(function() return captain:ChangeMatchmakingState(0) end) end
                -- The MODE/REGION buttons sit disabled offline (probe v43: enabled=false, so a click
                -- opens nothing). The game's own idle handler enables them on the captain path:
                -- PGOS_IsMatchmakingLook(false) -> captain ChangeMatchmakingState(0) +
                -- Btn_ModeTypeSelect/Btn_RegionSelect SetIsEnabled(true) (disasm 101205-101290).
                -- Call it, then re-assert the captain idle state (the function takes the crewmember
                -- path when PGOS_I_Am_Captain is unset), and enable the buttons directly as a logged
                -- fallback if the game's own call left them disabled.
                local okL = false
                if mmLive then okL = pcall(function() return mmLive:PGOS_IsMatchmakingLook(false) end) end
                if captain then pcall(function() return captain:ChangeMatchmakingState(0) end) end
                local enabled = false
                if mmLive and mmLive.Btn_RegionSelect then
                    local okE, e = pcall(function() return mmLive.Btn_RegionSelect:IsEnabled() end)
                    enabled = okE and e or false
                    if not enabled then
                        pcall(function() mmLive.Btn_ModeTypeSelect:SetIsEnabled(true) end)
                        pcall(function() mmLive.Btn_RegionSelect:SetIsEnabled(true) end)
                        X.log("splash: MODE/REGION buttons enabled by hand (the game's idle handler " ..
                            "did not run with me as captain)")
                    end
                end
                if okV and okS then
                    P.viewSet = true
                    X.log("splash: captain view + idle launch state set " ..
                        "(the game's own PGOS_CrewOrCaptainView / ChangeMatchmakingState; " ..
                        "idle-look call " .. tostring(okL) .. ", region btn enabled=" .. tostring(enabled))
                else
                    X.log("splash: view/state pending okView=" .. tostring(okV) .. " okState=" .. tostring(okS))
                end
            end
            -- The one-shot UpdateCurrentMatchmakingState(0) call was REMOVED (2026-12-22 ~15:10):
            -- it parked the menu in a transitional searching state -- MODE/REGION read "-", the
            -- crew-slot "+" icons never rendered, and a spinner arc stayed up (docs/shot-fix-3-crop.png
            -- vs the stable 15:12 shot docs/shot-offline-lobby-region-uswest-stable-1512.png, which
            -- shows USA WEST + rendered slots and predates the call). The game settles on its own
            -- once we stop poking the state machine; the region text is the game's own writer.
        end
        return
    end
    local now = os.clock()
    if now < P.at then return end
    P.at = now + 0.1
    local login = findLogin()
    if not (login and X.valid(login)) then return end
    -- cache the path so findLogin's live() fast path serves dropNow/Enter on any tick
    P.loginPath = login:GetFullName():gsub("^%S+ ", "")
    -- Offline: un-park the SYSTEM: FAIL panel with the game's own ready-state functions (1 Hz,
    -- only while the title is actually on screen).
    if offlineFlag() and now >= (P.ufAt or 0) then
        local okV, lv = pcall(function() return login:IsVisible() end)
        if okV and lv then
            P.ufAt = now + 1
            unfailLogin(login)
        end
    end
    if P.dropUntil > 0 then
        -- the widget's own Tick may put the title back: keep dropping it for a few seconds after the click
        if now >= P.dropUntil then
            P.done = true
            -- post-done watch: the game can put the title back over the live lobby (its own Tick, or
            -- a session-lost kick from the unanswered PGOS hop). 1 Hz re-drop so the lobby stays
            -- visible, and log each catch so we can see what triggers it.
            if now >= (P.rdwAt or 0) then
                P.rdwAt = now + 1
                if login:IsVisible() then
                    pcall(function() login:SetVisibility(HIDDEN) end)
                    X.log("splash: title re-appeared over the lobby -- dropped again (post-done watch)")
                end
            end
            return
        end
        -- The social overlay (PgosOverlay_BP, the live lobby's left icon rail) is kept down only
        -- while the title screen is still up; offline it never re-shows itself, so hiding it for
        -- the whole drop window used to leave the rail missing for good. Once the title is gone
        -- the rail belongs to the lobby: show it back through the game's own visibility call.
        if login:IsVisible() then
            pcall(function() login:SetVisibility(HIDDEN) end)
            local pgos = FindFirstOf("PgosOverlay_BP_C")
            if X.valid(pgos) then pcall(function() pgos:SetVisibility(HIDDEN) end) end
        else
            showRailBack()
        end
        showLobby()
        return
    end
    if not login:IsVisible() then return end
    -- Autonomy flag (bridge/auto_play.txt): drop the title without a physical press. This Wayland
    -- session blocks synthetic pointer warps, so the mod drives the offline flow itself.
    -- SELF-CONSUMING (deleted after firing, 2026-12-23): it used to stay on disk, and launch.lua's
    -- 45 s idle auto-press read the SAME file — it yanked the user into a raid while they were on
    -- the hangar page. The raid driver now lives on bridge/auto_raid.txt (launch.lua + F8), so the
    -- title flag can never arm a raid. Delete the flag to go back to press-only.
    local af = io.open(PROJECT .. "bridge/auto_play.txt", "r")
    if af then
        af:close()
        os.remove(PROJECT .. "bridge/auto_play.txt")
        P.loginPath = login:GetFullName():gsub("^%S+ ", "")
        P.dropUntil = now + 30
        X.log("splash: auto-play (bridge/auto_play.txt, self-consumed) -- title dropped, lobby exposed")
        return
    end
    local play = login.MM_GenericSmallBtn01_1
    -- Offline the widget parks the button disabled in its SYSTEM: FAIL state (the native enable
    -- path needs the Steam platform id that never arrives offline -- disasm: the enable branch
    -- gates on GetPlatformPlayerID != "" and HasAuthToken), so a physical click never edges
    -- IsPressed and the watch below stays silent. Force-enable while offline (same hand-enable
    -- precedent as MODE/REGION above) so a real press can reach the watch.
    if X.valid(play) and offlineFlag() then
        local okE, en = pcall(function() return play:IsEnabled() end)
        if okE and not en then
            pcall(function() play:SetIsEnabled(true) end)
            if not P.enLog then
                P.enLog = true
                X.log("splash: PLAY button disabled by the system-fail state -- enabled for offline click")
            end
        end
    end
    -- One-shot gate diag (2026-12-24): name the exact thing the widget's native PLAY gate
    -- reads offline (disasm: GetPlatformPlayerID != "" AND HasAuthToken, plus its internal
    -- CurrentLoginState) so the fix targets the real gate instead of guesses.
    if not P.gdiag then
        P.gdiag = true
        local function try(fn)
            local ok, v = pcall(fn)
            return ok and tostring(v) or ("ERR:" .. tostring(v))
        end
        X.log("splash: gate diag: platformId=" .. try(function() return login:GetPlatformPlayerID() end) ..
              " hasAuthToken=" .. try(function() return login:HasAuthToken() end) ..
              " state=" .. try(function() return login.CurrentLoginState end))
    end
    -- The ready look swaps the switcher's children, so the visible PLAY may not be the named
    -- child the old watch trusted (a dead physical click left zero trace on it). Collect every
    -- visible button-ish descendant of the login widget once per 2 s and watch IsPressed on
    -- all of them; hover edges log their class name, so the next click is evidence either way:
    -- a hover line proves the pointer lands, a press line fires the drop.
    if not offlineFlag() then return end
    if not P.watch or (P.watchAt or 0) <= os.clock() - 2 then
        P.watchAt = os.clock()
        local okLP, lp = pcall(function()
            return login:GetFullName():match("^%S+%s+(.+)$")
        end)
        lp = (okLP and lp) or ""
        local under, all = {}, {}
        -- UserWidget roots don't expose children (the down-walk armed on 0), so the instances
        -- come from the class census instead: the game's button BP + the raw UMG Button inside
        -- it (disasm: MM_GenericSmallBtn01 binds Btn_Main's OnButtonClicked/Hover events). The
        -- ready look's visible PLAY may be a different instance than the named child.
        for _, cls in ipairs({ "MM_GenericSmallBtn_C", "Button" }) do
            for _, w in ipairs(Cache.all(cls) or {}) do
                if X.valid(w) then
                    local ok, n = pcall(function() return w:GetFullName() end)
                    local path = ok and n and n:gsub("^%S+%s+", "") or nil
                    if path and n:find("/Engine/Transient", 1, true) then
                        local vis = true
                        pcall(function() vis = w:IsVisible() end)
                        if vis then
                            local e = { path = path, cn = n:match("^(%S+)%s+") or cls }
                            all[#all + 1] = e
                            if lp ~= "" and path:sub(1, #lp) == lp then under[#under + 1] = e end
                        end
                    end
                end
            end
        end
        -- The full census (1162 widgets) hung the GameThread at 10 Hz (run44: the log froze
        -- right after armed). The title's own buttons live under the login widget, so prefer
        -- that set; fall back to a capped census only when the prefix match finds nothing.
        local ws = under
        if #ws == 0 then
            ws = {}
            for i = 1, math.min(#all, 60) do ws[i] = all[i] end
        end
        P.watch = ws
        X.log(("splash: press watch armed on %d button(s) (%s)"):format(
            #ws, #under > 0 and "under the login widget" or "capped census"))
    end
    -- Per-pass (10 Hz) is fine now that the set is the few buttons under the login widget —
    -- the run44 hang was the 1162-widget census, not the rate. Short presses need the fast
    -- sampling or they slip between passes.
    for _, c in ipairs(P.watch or {}) do
        local o = live(c.path)
        if o and X.valid(o) then
            local okD, dn = pcall(function() return o:IsPressed() end)
            if okD and dn then
                X.log(("splash: PLAY pressed (%s) -- dropping the title"):format(c.cn))
                dropNow("PLAY pressed", login)
                break
            end
            local okH, hv = pcall(function() return o:IsHovered() end)
            if okH and hv then
                P.hovSeen = P.hovSeen or {}
                if not P.hovSeen[c.path] then
                    P.hovSeen[c.path] = true
                    X.log(("splash: watch: pointer reaches a button (hover on %s ...%s)"):format(
                        c.cn, c.path:sub(-36)))
                end
            end
        end
    end
    -- Beat recorder (run46): one line per second for 3 min while the title is up, naming any
    -- watched button that reads hovered or pressed. The click verdict needs this: hover has
    -- been seen true on Btn_Main but a physical press never has, so the recorder says what
    -- the buttons actually see during a click instead of another silent guess.
    if (P.beats or 0) < 180 and os.clock() >= (P.beatAt or 0) then
        P.beatAt = os.clock() + 1
        P.beats = (P.beats or 0) + 1
        local parts = {}
        for _, c in ipairs(P.watch or {}) do
            local o = live(c.path)
            if o and X.valid(o) then
                local okP, p = pcall(function() return o:IsPressed() end)
                local okH, h = pcall(function() return o:IsHovered() end)
                if (okH and h) or (okP and p) then
                    parts[#parts + 1] = ("%s p=%s h=%s"):format(c.cn, tostring(okP and p), tostring(okH and h))
                end
            end
        end
        X.log(("splash: beat %d: %s"):format(P.beats,
            #parts > 0 and table.concat(parts, " | ") or "no hovered/pressed candidate"))
    end
end

-- Enter = PLAY on the title (2026-12-24): on this Wayland session a physical pointer press on
-- the splash button never edges the watch (the user's dead clicks left no trace while IsEnabled
-- read true), while the keyboard lands. Same drop path as a real click; the log names which
-- door fired.
if RegisterKeyBind and Key and Key.Enter then
    RegisterKeyBind(Key.Enter, function()
        local ok, err = pcall(dropNow, "ENTER pressed")
        if not ok then X.log("splash: Enter drop failed: " .. tostring(err)) end
    end)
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

-- TEMP diagnostic (F9): step-by-step probe of the region-save path, because the one-shot in
-- clickPlay threw "function: 0x..." somewhere and the Lua log can't see which statement.
if RegisterKeyBind and Key and Key.F9 then
    RegisterKeyBind(Key.F9, function()
        local step = "find-mm"
        local ok, err = pcall(function()
            local mm = FindFirstOf("SIGIS_MenuMain_C")
            step = "valid-mm"
            if not (mm and X.valid(mm)) then error("no MenuMain") end
            step = "get-pc"
            local pc = mm:GetOwningPlayerController()
            step = "valid-pc"
            if not (pc and X.valid(pc)) then error("no pc") end
            step = "get-gi"
            local gi = pc:GetGameInstance()
            step = "valid-gi"
            if not (gi and X.valid(gi)) then error("no gi") end
            step = "call-SetAndSaveRegionSelect"
            gi:SetAndSaveRegionSelect(0)
            step = "done"
        end)
        X.log(("probe: SetAndSaveRegionSelect stopped at %s ok=%s err=%s"):format(step, tostring(ok), tostring(err)))
        local ok2, err2 = pcall(function()
            local mm = FindFirstOf("SIGIS_MenuMain_C")
            local pc = mm:GetOwningPlayerController()
            local gi = pc:GetGameInstance()
            gi:SaveRegionSetting(0)
            gi:SwitchAWSRegion(0)
        end)
        X.log(("probe: SaveRegionSetting+SwitchAWSRegion ok=%s err=%s"):format(tostring(ok2), tostring(err2)))
        local ok3, err3 = pcall(function()
            local mm = FindFirstOf("SIGIS_MenuMain_C")
            return mm:IsMatchMakingView()
        end)
        X.log(("probe: IsMatchMakingView ok=%s ret=%s err=%s"):format(tostring(ok3), tostring(err3), tostring(ok3 and "" or err3)))
    end)
end

return S
