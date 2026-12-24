-- pveregion.lua: the lobby's REGION PREFERENCE page. WATCH-ONLY.
-- Vanilla: clicking REGION opens the game's own page (Crew_MatchmakingTypeSelect_Widget) and lists the
-- matchmaking regions; the rows are the game's own picker buttons, and upstream's mappick.lua dresses
-- them with the map names (SOLO 1..5, DELTA) + RANDOM/CONDITION — that is the single list.
-- run59 trace: the game's rows DO build offline, ~25-27s after open (the dll's auth state never
-- settles; the wire shows /auth/authentication retries), then replace the box. The 25s rescue fill
-- this file used to keep wrote region-name rows (USA EAST.. = the "vanilla servers" in the user's
-- eyes) and was then replaced by the game's map-dressed rows = the double-list flash. The fill is
-- GONE (run59); this module only keeps the REGION button clickable and hands a row press to the
-- game's own chain. Region names are the game's own MatchmakingRegionToPrettyName mapping
-- (kismet disasm 268430): 0 USA EAST, 1 USA WEST, 2 USA SOUTH, 3 EU CENTRAL, 4 ASIA NORTH, 5 ASIA SOUTH.
local Cache = require("cache") -- the menu's widget lists, without a search of every object each time
local M = {}
local X

-- Disk-level trace: run40 proved tick runs (probe hooks fire) yet dies silently inside a pcall that
-- main.lua swallows, so errors never reach UE4SS.log. Trace writes straight to the repo instead.
local function trace(s)
    if not X or not X.project then return end
    local f = io.open(X.project .. "bridge/region_trace.txt", "a")
    if not f then return end
    f:write(os.date("!%H:%M:%S"), " ", s, "\n")
    f:close()
end

local PRESSED = "/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C:"
    .. "BndEvt__SIGIS_MatchmakingRegion_Subwidget_Btn_MatchmakingSetting_K2Node_ComponentBoundEvent_1_OnButtonPressedEvent__DelegateSignature"
local NAMES = {
    [0] = "USA EAST", [1] = "USA WEST", [2] = "USA SOUTH",
    [3] = "EU CENTRAL", [4] = "ASIA NORTH", [5] = "ASIA SOUTH",
}

-- nil here would kill every tick at "now >= hookAt" (run41 trace: attempt to compare nil with number)
local lastPress, hookAt, hookedAddr = 0, 0, nil

-- The two pages the game can open for region picking (the disasm has both row-creation graphs).
-- kismet 426614/422889: the pages are CHILD WIDGETS of SIGIS_MainOverlay (instance variables there,
-- toggled with SetVisibility by SwitchToMatchMakingSettings) -- they are never AddToViewport'd, which
-- is why the viewport probe stayed silent and why FindAllOf on the class alone found nothing in run38.
-- So take the handles from the overlay's own variables first, FindAllOf as fallback.
local PAGE_CLASSES = {
    { class = "SIGIS_MatchmakingSettings_Widget_C", var = "SIGIS_MatchmakingSettings_Widget", box = "VerticalBox_MatchmakingRegionList" },
    { class = "Crew_MatchmakingTypeSelect_Widget_C", var = "Crew_MatchmakingTypeSelect_Widget", box = "WrapBox_RegionList" },
}

local diagDone = false
local visStart = {}
local autoOpenDone = false
local clusterDone = false
-- FindAllOf scans are expensive; per-frame they burned CPU (user-reported). 2 Hz is plenty for
-- fills/hooks; the row-press hook is event-driven and unaffected.
local tickNext = 0
local function collectPages()
    local pages, seen = {}, {}
    local ovCount, varCount = 0, 0
    local firstOv = nil
    for _, ov in ipairs(Cache.all("SIGIS_MainOverlay_C") or {}) do
        if ov:IsValid() then
            ovCount = ovCount + 1
            if not firstOv then firstOv = ov end
            for _, spec in ipairs(PAGE_CLASSES) do
                local ok, p = pcall(function() return ov[spec.var] end)
                if ok and p and p:IsValid() then
                    varCount = varCount + 1
                    seen[p:GetFullName()] = true
                    pages[#pages + 1] = { page = p, spec = spec, ov = ov, var = spec.var }
                end
            end
        end
    end
    for _, spec in ipairs(PAGE_CLASSES) do
        for _, list in ipairs({ Cache.all(spec.class) }) do
            for _, p in ipairs(list) do
                local ok, name = pcall(function() return p:GetFullName() end)
                if p:IsValid() and not (ok and name and seen[name]) then
                    if ok and name then seen[name] = true end
                    pages[#pages + 1] = { page = p, spec = spec, ov = firstOv }
                end
            end
        end
    end
    if not diagDone then
        diagDone = true
        local names = {}
        for _, h in ipairs(pages) do
            names[#names + 1] = (h.var or "findall") .. ":" .. h.spec.class
        end
        X.log(("pveregion diag: mainOverlay=%d overlayPageVars=%d"):format(ovCount, varCount))
        trace(("collect: overlays=%d overlayPageVars=%d pages=%d [%s]")
            :format(ovCount, varCount, #pages, table.concat(names, ", ")))
    end
    return pages
end

-- Page handles live on the overlay for the whole session; re-scan only every 5 s (the per-tick
-- FindAllOf starved the game thread while the page was building = the "slow to pop up" feel).
local cachedPages, cacheAt = nil, 0
local function pagesNow(now)
    if cachedPages and now < cacheAt then return cachedPages end
    cacheAt = now + 5
    cachedPages = collectPages()
    return cachedPages
end

-- One-shot (bridge/cluster_dump): the bottom cluster's slot label shows the game's fallback
-- "GUILD" offline while vanilla shows the crew name (docs/shot-vanilla-play-tab-bottom.png).
-- Walk the overlay tree for the cluster's TextBlocks (text+path) so the real widget can be
-- targeted with SetText next run.
local function clusterTick()
    local f = io.open(X.project .. "bridge/cluster_dump", "r")
    if not f then return end
    f:close()
    if clusterDone then return end
    clusterDone = true
    local ov = nil
    for _, h in ipairs(pagesNow(os.clock())) do
        if h.ov then ov = h.ov break end
    end
    if not ov then trace("cluster: no overlay") return end
    local function walk(w, depth, path)
        if depth > 7 then return end
        local n = 0
        pcall(function() n = w:GetChildrenCount() end)
        for i = 1, n do
            local ok, c = pcall(function() return w:GetChildAt(i - 1) end)
            if ok and c and X.valid(c) then
                local okC, cls = pcall(function() return c:GetClass():GetName() end)
                if okC and cls == "TextBlock" then
                    local txt = "?"
                    pcall(function()
                        local t = c:GetText()
                        txt = type(t) == "string" and t or tostring(t)
                    end)
                    if txt:find("GUILD") or txt:find("MODE") or txt:find("REGION") or txt:find("START") then
                        trace(("cluster text=%s at %s"):format(txt, path .. "/" .. i))
                    end
                end
                walk(c, depth + 1, path .. "/" .. i)
            end
        end
    end
    walk(ov, 0, "ov")
    trace("cluster: walk done")
end

-- A click on one of our rows: the game's own chain. MatchMakingSettingChanged(AWS_Region) is the
-- page's row-press handler (it broadcasts the pick that saves and closes); SetAndSaveRegionSelect is
-- the game instance's own save; New_RefreshCrewInfo_OldSystem is the game's REGION-box writer.
local function onPressed(ctx)
    local now = os.clock()
    if now - lastPress < 0.5 then return end -- (one click, however many hooks see it)
    local ok, w = pcall(function() return ctx:get() end)
    if not ok or not (w and w:IsValid()) or not w.pvregion then return end
    lastPress = now
    local i = w.pvregion
    local gi = FindFirstOf("SIGISGameInstancePGOS")
    local okS, eS = pcall(function() return gi and gi:SetAndSaveRegionSelect(i) end)
    for _, h in ipairs(collectPages()) do
        pcall(function() h.page:MatchMakingSettingChanged(i) end)
    end
    for _, w in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local okN, n = pcall(function() return w:GetFullName() end)
        if okN and n:find("Transient", 1, true) then
            pcall(function() w:New_RefreshCrewInfo_OldSystem() end)
            break
        end
    end
    X.log(("pveregion: picked %s (region %d, save ok=%s%s)"):format(NAMES[i], i, tostring(okS),
        okS and "" or (" " .. tostring(eS))))
end

local w0 = os.time()

function M.init(ctx)
    X = ctx
end

-- The game's own idle/captain-state calls leave the REGION button disabled offline (run33 probe: a click
-- with enabled=false did nothing), so keep it clickable -- the same thing mappick does for its picker
-- rows. Checked once a second, not per frame.
local btnNext = 0
local function keepRegionButtonClickable()
    local now = os.clock()
    if now < btnNext then return end
    btnNext = now + 1
    for _, w in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local ok, n = pcall(function() return w:GetFullName() end)
        if ok and n:find("Transient", 1, true) then
            local btn = w.Btn_RegionSelect
            if btn and btn:IsValid() then
                local okE, en = pcall(function() return btn:GetIsEnabled() end)
                if okE and not en then
                    pcall(function() btn:SetIsEnabled(true) end)
                    X.log("pveregion: REGION button re-enabled (the game's idle handler disabled it)")
                end
            end
            break
        end
    end
end

-- Early settle (Fika pattern, user-sanctioned 2026-12-23: the mod triggers the game's OWN writers and
-- the backend answers): splash's crew-refresh triple ran once during the title phase, but the lobby
-- spawns its own MenuMain and its MODE/REGION + crew slots sit at "-" while the lobby waits out the
-- dead nakama realtime socket (~60s). The same triple (the game's own functions) re-fires at the
-- live lobby instance on a 3s beat, 5 tries max, so the cluster settles without the wait. The data
-- behind it is the savegame + the PGOS stand-in's answers: our backend, not a fake. Kill switch:
-- bridge/early_settle_off.
local settleNext, settleDone, settleTries = 0, false, 0
local function settleTick()
    if settleDone or os.time() - w0 < 20 then return end
    local f = io.open(X.project .. "bridge/early_settle_off", "r")
    if f then f:close() return end
    local now = os.clock()
    if now < settleNext then return end
    settleNext = now + 3
    settleTries = settleTries + 1
    if settleTries > 5 then
        settleDone = true
        trace("settle: 5 tries spent, stopping")
        return
    end
    for _, w in ipairs(Cache.all("SIGIS_MenuMain_C") or {}) do
        local okN, n = pcall(function() return w:GetFullName() end)
        if okN and n:find("Transient", 1, true) then
            local ok1, e1 = pcall(function() return w:FORCE_CrewDataUpdate_NoCaptainCheck() end)
            local ok2, e2 = pcall(function() return w:PGOS_RefreshMyCurrentCrewInfo() end)
            local ok3, e3 = pcall(function() return w:New_RefreshCrewInfo_OldSystem() end)
            trace(("settle try %d: ok=%s,%s,%s%s"):format(settleTries, tostring(ok1), tostring(ok2),
                tostring(ok3), (ok1 and ok2 and ok3) and "" or (" " .. tostring(e1 or e2 or e3))))
            break
        end
    end
end

-- Chrome settle (Fika pattern, user-sanctioned 2026-12-23: the mod writes the game's OWN widget
-- fields from our backend's data). The cluster writers only settle when the PGOS flow runs and the
-- wire lane is closed (slice31 §3i), so the stand-in's display state (bridge/chrome_state.json,
-- written by pgos-standin) feeds the game's own TextBlocks: value rows (safety net — live probes
-- show them settling on this build), the GUILD bar label (Crews_isFreebooter_SubWidget,
-- Txt_GuildOrFreebooter, kismet 363032), and collapse of any visible loading spinner under the
-- cluster trees. Kill switch: bridge/chrome_settle_off. Trace: region_trace.txt.
local function readChromeState()
    local f = io.open(X.project .. "bridge/chrome_state.json", "r")
    if not f then return {} end
    local s = f:read("*a")
    f:close()
    local t = {}
    t.guild = s:match('"guild_label"%s*:%s*"([^"]*)"')
    t.mode = s:match('"mode"%s*:%s*"([^"]*)"')
    t.region = tonumber(s:match('"region"%s*:%s*(%d+)'))
    return t
end

local function widgetText(v)
    local ok, t = pcall(function()
        local ft = v:GetText()
        return ft:ToString()
    end)
    return ok and t or nil
end

-- Collapse any visible loading/throbber/spinner widget under a cluster root (the bottom-UI spinner
-- the user keeps seeing). Children API is exposed (live probe run66: getChildrenCount userdata).
local function sweepLoading(w, depth)
    if depth > 6 then return end
    local n = 0
    pcall(function() n = w:GetChildrenCount() end)
    for i = 0, n - 1 do
        local c = nil
        pcall(function() c = w:GetChildAt(i) end)
        if c and c:IsValid() then
            local nm, cn = "", ""
            pcall(function() nm = c:GetName():ToString() end)
            pcall(function() cn = c:GetClass():GetFName():ToString() end)
            if nm:find("Loading", 1, true) or nm:find("Throb", 1, true) or nm:find("Spin", 1, true)
                or cn:find("Throb", 1, true) then
                local vis = false
                pcall(function() vis = c:IsVisible() end)
                if vis then
                    pcall(function() c:SetVisibility(4) end)
                    trace("settle: collapsed loading widget " .. nm .. "/" .. cn)
                end
            end
            sweepLoading(c, depth + 1)
        end
    end
end

-- Gate at w0+60 (run67 crash: AV inside UE4SS 43 s after start, at lobby entry — widget churn
-- window). No child-walk sweeps and no native ubergraph calls from Lua here: pcall does not
-- protect against a native access violation on a half-destroyed widget, only direct field reads
-- on the two known cluster instances and the isFreebooter label.
local chromeNext, chromeTries, chromeDone = 0, 0, false
local function chromeSettleTick()
    if chromeDone or os.time() - w0 < 60 then return end
    -- OPT-IN (run67/run68: two lobby-entry AVs aligned with the first settle beat; pcall does not
    -- catch native violations). Touch bridge/chrome_settle_on to arm; default is off.
    local f = io.open(X.project .. "bridge/chrome_settle_on", "r")
    if not f then return end
    f:close()
    local now = os.clock()
    if now < chromeNext then return end
    chromeNext = now + 4
    chromeTries = chromeTries + 1
    if chromeTries > 60 then
        chromeDone = true
        trace("chrome settle: 60 tries spent, stopping")
        return
    end
    local st = readChromeState()
    local wantMode = st.mode or "STANDARD MODE"
    local wantRegion = NAMES[(st.region or 0) + 1] or NAMES[1]
    local wantGuild = st.guild or "FREEBOOTER"
    for _, w in ipairs(FindAllOf("MM_LaunchToMatchMain_C") or {}) do
        local ok, n = pcall(function() return w:GetFullName() end)
        if ok and n and n:find("Transient", 1, true) then
            local cur = widgetText(w.Txt_ModeTypeMessage)
            if cur ~= wantMode and (cur == "-" or cur == "" or cur == nil) then
                local okr = pcall(function() w.Txt_ModeTypeMessage:SetText(wantMode) end)
                trace(("settle mode: %s -> %s ok=%s"):format(tostring(cur), wantMode, tostring(okr)))
            end
            cur = widgetText(w.Txt_REGION)
            if cur ~= wantRegion and (cur == "-" or cur == "" or cur == nil) then
                local okr = pcall(function() w.Txt_REGION:SetText(wantRegion) end)
                trace(("settle region: %s -> %s ok=%s"):format(tostring(cur), wantRegion, tostring(okr)))
            end
        end
    end
    for _, cls in ipairs({ "Crews_isFreebooter_SubWidget_C", "Crew_LaunchToMatchBtn_SubWidget_C" }) do
        for _, w in ipairs(Cache.all(cls) or {}) do
            local ok, n = pcall(function() return w:GetFullName() end)
            if ok and n and n:find("Transient", 1, true) then
                if cls == "Crews_isFreebooter_SubWidget_C" then
                    local v = w.Txt_GuildOrFreebooter
                    if v and v:IsValid() then
                        local cur = widgetText(v)
                        if cur ~= wantGuild then
                            local okr = pcall(function() v:SetText(wantGuild) end)
                            trace(("settle guild label: %s -> %s ok=%s"):format(tostring(cur), wantGuild, tostring(okr)))
                        end
                    end
                end
            end
        end
    end
end

-- Region page accelerator: the page's rows build ~25-27 s after open (async guild-list callback,
-- run59). First try the game's own settle entry point once per open; if the box is still empty
-- 1.5 s in, prefill it with the game's own row widget class from our backend region names. When
-- the game's rows arrive they replace ours (tagged rows removed), so the list never doubles.
local prefillSeen = {}
local function regionPrefill(now)
    -- OPT-IN (run67/run68: two lobby-entry AVs aligned with the first settle beat; pcall does not
    -- catch native violations). Touch bridge/chrome_settle_on to arm; default is off.
    local f = io.open(X.project .. "bridge/chrome_settle_on", "r")
    if not f then return end
    f:close()
    for _, h in ipairs(pagesNow(now)) do
        if h.spec.class == "Crew_MatchmakingTypeSelect_Widget_C" then
            local vis, flag = false, nil
            pcall(function() vis = h.page:IsVisible() end)
            if h.ov then pcall(function() flag = h.ov.b_ismatchmakingSettingsOpen end) end
            if flag ~= true and not vis then
                prefillSeen[h.spec.class] = nil
            else
                local box = h.page[h.spec.box]
                local okB = false
                pcall(function() okB = (box ~= nil) and box:IsValid() end)
                if okB then
                    local n = 0
                    pcall(function() n = box:GetChildrenCount() end)
                    local tagged, game = 0, 0
                    for i = 0, n - 1 do
                        local c = nil
                        pcall(function() c = box:GetChildAt(i) end)
                        if c and c:IsValid() then
                            if c.pvregion then tagged = tagged + 1 else game = game + 1 end
                        end
                    end
                    if tagged > 0 and game > 0 then
                        for i = n - 1, 0, -1 do
                            local c = nil
                            pcall(function() c = box:GetChildAt(i) end)
                            if c and c.pvregion then
                                pcall(function() box:RemoveChildFromContainer(c) end)
                            end
                        end
                        trace("prefill: game rows arrived; removed our " .. tagged)
                    elseif n == 0 then
                        local okN, key = pcall(function() return h.page:GetFullName() end)
                        key = key or "crewpage"
                        if not prefillSeen[key] then
                            prefillSeen[key] = now + 1.5
                            trace("prefill: opened, box empty; rows at +1.5s")
                        elseif now >= prefillSeen[key] and os.time() - w0 > 70 then
                            prefillSeen[key] = nil
                            local ok, err = pcall(function()
                                local pc = FindFirstOf("MainPlayerController_C")
                                if not pc then
                                    pc = StaticFindObject("/Script/Engine.Default__GameplayStatics")
                                        :GetPlayerController(nil, 0)
                                end
                                local cls = StaticFindObject("/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/"
                                    .. "SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C")
                                local wbl = StaticFindObject("/Script/UMG.Default__WidgetBlueprintLibrary")
                                for i = 0, 5 do
                                    local row = wbl:Create(pc, cls, pc)
                                    if row and row:IsValid() then
                                        pcall(function() row.pvregion = i end)
                                        local tr = row.Txt_RegionName
                                        if tr and tr:IsValid() then
                                            tr:SetText(NAMES[i + 1])
                                        end
                                        box:AddChild(row)
                                    end
                                end
                            end)
                            trace(("prefill: built rows ok=%s%s"):format(tostring(ok), ok and "" or (" " .. tostring(err))))
                        end
                    end
                end
            end
        end
    end
end

-- Diagnostic (run34/37: the page opens black and FindAllOf on the class the disasm names finds
-- nothing; a UserWidget:Construct hook never fires for subclasses): while bridge/region_probe
-- exists, log every widget class that calls AddToViewport, so a REGION click reveals the real page
-- class instead of a guessed one. AddToViewport is a native UFunction, so subclass instances hit it.
local probeHooked, probeSeen = false, {}
local function probeTick()
    local f = io.open(X.project .. "bridge/region_probe", "r")
    if not f then return end
    f:close()
    if probeHooked then return end
    probeHooked = true
    local ok = pcall(RegisterHook, "/Script/UMG.UserWidget:AddToViewport", function(ctx)
        local ok2, w = pcall(function() return ctx:get() end)
        if ok2 and w and w:IsValid() then
            local c = tostring(w:GetClass():GetFName():ToString())
            if not probeSeen[c] then
                probeSeen[c] = true
                X.log("pveregion probe viewport: " .. c)
            end
        end
    end)
    X.log("pveregion probe: AddToViewport hook ok=" .. tostring(ok))
end

-- One-shot on-demand widget dump: create bridge/region_dump while the region page is open and the
-- next tick traces every collected page (names, visibility, screen geometry, children, our rows) to
-- disk and deletes the file. run45 lesson: the open page is the type-select page (DELTA/RANDOM tiles)
-- and our filled rows never appeared on screen -- we need geometry evidence, not more gates.
local function dumpTick()
    local f = io.open(X.project .. "bridge/region_dump", "r")
    if not f then return end
    f:close()
    os.remove(X.project .. "bridge/region_dump")
    local function geo(w)
        local s = "geo?"
        pcall(function()
            local g = w:GetCachedGeometry()
            if g then
                local p, sz = g:GetAbsolutePosition(), g:GetAbsoluteSize()
                s = ("pos=%d,%d size=%dx%d"):format(p.X, p.Y, sz.X, sz.Y)
            end
        end)
        return s
    end
    for _, h in ipairs(collectPages()) do
        local ok, name = pcall(function() return h.page:GetFullName() end)
        local vis = false
        pcall(function() vis = h.page:IsVisible() end)
        trace(("dump page %s vis=%s %s"):format(tostring(name), tostring(vis), geo(h.page)))
        local okC, n = pcall(function() return h.page:GetChildrenCount() end)
        if okC then
            for i = 0, math.min(n - 1, 11) do
                local ok2, c = pcall(function() return h.page:GetChildAt(i) end)
                if ok2 and c and c:IsValid() then
                    local cname = "?"
                    pcall(function() cname = c:GetName():ToString() end)
                    trace("  child " .. cname .. " " .. geo(c))
                end
            end
        end
        local box = h.page[h.spec.box]
        if box and box:IsValid() then
            local bn = 0
            pcall(function() bn = box:GetChildrenCount() end)
            trace("  box " .. h.spec.box .. " n=" .. bn)
            for i = 0, math.min(bn - 1, 7) do
                local ok3, c = pcall(function() return box:GetChildAt(i) end)
                if ok3 and c and c:IsValid() then
                    local cname = "?"
                    pcall(function() cname = c:GetName():ToString() end)
                    trace("    row " .. cname .. " pv=" .. tostring(c.pvregion) .. " " .. geo(c))
                end
            end
        end
    end
    -- which page instances the overlay actually holds, and which is visible on screen
    for _, ov in ipairs(Cache.all("SIGIS_MainOverlay_C") or {}) do
        if ov:IsValid() then
            local okV, n = pcall(function() return ov:GetChildrenCount() end)
            trace("overlay children n=" .. tostring(n))
            if okV then
                for i = 0, math.min(n - 1, 19) do
                    local ok2, c = pcall(function() return ov:GetChildAt(i) end)
                    if ok2 and c and c:IsValid() then
                        local cname = "?"
                        pcall(function() cname = c:GetName():ToString() end)
                        local cv = "?"
                        pcall(function() cv = tostring(c:IsVisible()) end)
                        trace("  ovchild " .. cname .. " vis=" .. cv)
                    end
                end
            end
        end
    end
end

-- Every tick in the lobby (from main.lua): hook the row's pressed event once, and fill the page when it
-- is open (or merely present) with no rows in it.
local function tickBody()
    local now = os.clock()
    if now < tickNext then return end
    tickNext = now + 0.5
    pcall(probeTick)
    pcall(dumpTick)
    pcall(clusterTick)
    pcall(settleTick)
    pcall(chromeSettleTick)
    pcall(regionPrefill, now)
    keepRegionButtonClickable()
    if now >= hookAt then
        hookAt = now + 2
        local fn = StaticFindObject(PRESSED)
        if fn and fn:IsValid() and fn:GetAddress() ~= hookedAddr then
            local ok = pcall(RegisterHook, PRESSED, function(ctx)
                local ok2, err = pcall(onPressed, ctx)
                if not ok2 then X.log("pveregion: press failed: " .. tostring(err)) end
            end)
            if ok then hookedAddr = fn:GetAddress() end
        end
    end
    for _, h in ipairs(pagesNow(now)) do
        -- run48 dump: the visible region list lives on the Crew page; the two Settings widgets are
        -- hidden decoys (their boxes took my 6-row fills = the phantom "marauders pve list" that
        -- swapped with the game's list). Only the Crew page is ever a fill target.
        if h.spec.class ~= "Crew_MatchmakingTypeSelect_Widget_C" then
            -- decoy: watch-only, never fill
        else
        -- run43 lesson: IsVisible() stayed false on the page the user actually saw, so the old gate
        -- never filled. The game's own open flag (SIGIS_MainOverlay b_ismatchmakingSettingsOpen,
        -- kismet 426611) is the truth for "region page is open"; IsVisible is just a backup.
        local vis, flag = false, nil
        pcall(function() vis = h.page:IsVisible() end)
        if h.ov then pcall(function() flag = h.ov.b_ismatchmakingSettingsOpen end) end
        local box = h.page[h.spec.box]
        local boxOk = false
        pcall(function() boxOk = (box ~= nil) and box:IsValid() end)
        local n = 0
        pcall(function() n = boxOk and box:GetChildrenCount() or 0 end)
        local open = (flag == true) or vis
        -- per-instance key: class name collides across the real page and hidden duplicates, which
        -- made the two fight over visStart and spammed the trace every tick.
        local okN, key = pcall(function() return h.page:GetFullName() end)
        if not okN then key = h.spec.class end
        local st = visStart[key]
        if st and (st.vis ~= vis or st.flag ~= flag or st.n ~= n or st.boxOk ~= boxOk) then
            trace(("state %s changed: vis=%s flag=%s n=%d boxOk=%s")
                :format(h.spec.class, tostring(vis), tostring(flag), n, tostring(boxOk)))
        end
        if not open then
            visStart[key] = nil
        else
            if not st then visStart[key] = { t = now } end
            st = visStart[key]
            st.vis, st.flag, st.n, st.boxOk = vis, flag, n, boxOk
            -- No rescue fill (run59): the game's own rows DO build ~25-27s after open and replace the
            -- box; our old region-name fill was the "vanilla servers" list in the user's eyes and the
            -- double-list flash. The single list is the game's rows dressed by mappick.lua. Watch-only.
        end
        end -- close decoy if/else
    end
    -- Verification driver, OFF by default: run55 showed SetVisibility(4) alone reproduces the
    -- black-page state (modal dim, page never renders — the game's toggle also runs
    -- RunMatchmakingAndRegionSelect etc.), so it must never fire unbidden. touch
    -- bridge/region_autoopen to enable the one-shot open for instrumented runs.
    if not autoOpenDone and os.time() - w0 > 30 and io.open(X.project .. "bridge/region_autoopen") then
        for _, h in ipairs(pagesNow(now)) do
            if h.spec.class == "Crew_MatchmakingTypeSelect_Widget_C" then
                local ok = pcall(function() h.page:SetVisibility(4) end)
                trace(("auto-open crew page for verification: SetVisibility(4) ok=%s"):format(tostring(ok)))
                autoOpenDone = true
                break
            end
        end
    end
end

function M.tick()
    local ok, err = pcall(tickBody)
    if not ok then trace("tick error: " .. tostring(err)) end
end

return M