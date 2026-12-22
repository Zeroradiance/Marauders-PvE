-- pveregion.lua: the lobby's REGION PREFERENCE page, filled by the mod.
-- Vanilla: clicking REGION opens the game's own page (Crew_MatchmakingTypeSelect_Widget) and lists the
-- matchmaking regions. The rows are made from the ping list the PGOS SDK (pgos_client.dll
-- CRegionLatencyMgr) fetches; offline the PGOS handshake stalls at /auth, the list stays empty and the
-- page opens as a black overlay (user report, 2026-12-22). The save path is the game's own —
-- SetAndSaveRegionSelect, and the crew-data refresh that rewrites the REGION box — so the mod only fills
-- the list and hands each click to the game's functions. Rows are the game's own row widget
-- (SIGIS_MatchmakingRegion_Subwidget_C), tagged so mappick's pressed hook and this one each ignore the
-- other's rows. Region names are the game's own MatchmakingRegionToPrettyName mapping (kismet disasm
-- 268430): 0 USA EAST, 1 USA WEST, 2 USA SOUTH, 3 EU CENTRAL, 4 ASIA NORTH, 5 ASIA SOUTH.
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

local ROWCLASS = "/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C"
local PRESSED = "/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C:"
    .. "BndEvt__SIGIS_MatchmakingRegion_Subwidget_Btn_MatchmakingSetting_K2Node_ComponentBoundEvent_1_OnButtonPressedEvent__DelegateSignature"
local NAMES = {
    [0] = "USA EAST", [1] = "USA WEST", [2] = "USA SOUTH",
    [3] = "EU CENTRAL", [4] = "ASIA NORTH", [5] = "ASIA SOUTH",
}

-- nil here would kill every tick at "now >= hookAt" (run41 trace: attempt to compare nil with number)
local lastPress, hookAt, hookedAddr = 0, 0, nil

local function setText(t, s)
    if t and t:IsValid() and t:GetText():ToString() ~= s then t:SetText(FText(s)) end
end

-- One row: the game's widget, our name, no ping line and no bad-ping warnings (offline every ping is 999).
local function dress(b, i)
    setText(b.Txt_RegionName, NAMES[i])
    pcall(function() b:SetToolTipText(FText(NAMES[i])) end)
    local btn = b.Btn_MatchmakingSetting
    if btn and btn:IsValid() and not btn:GetIsEnabled() then btn:SetIsEnabled(true) end
    if not b:GetIsEnabled() then b:SetIsEnabled(true) end
    local row = b.Txt_PingValue and b.Txt_PingValue:IsValid() and b.Txt_PingValue:GetParent()
    if row and row:IsValid() then
        for c = 0, row:GetChildrenCount() - 1 do
            local t = row:GetChildAt(c)
            if t and t:IsValid() then setText(t, "") end
        end
    end
    for _, k in ipairs({ "SizeBox_RegionWarning_Left", "SizeBox_RegionWarning_Left_1", "Border_BadPingArea" }) do
        local x = b[k]
        if x and x:IsValid() and x.Visibility ~= 1 then x:SetVisibility(1) end -- Collapsed
    end
end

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
-- FindAllOf scans are expensive; per-frame they burned CPU (user-reported). 2 Hz is plenty for
-- fills/hooks; the row-press hook is event-driven and unaffected.
local tickNext = 0
local function collectPages()
    local pages, seen = {}, {}
    local ovCount, varCount = 0, 0
    for _, ov in ipairs(FindAllOf("SIGIS_MainOverlay_C") or {}) do
        if ov:IsValid() then
            ovCount = ovCount + 1
            for _, spec in ipairs(PAGE_CLASSES) do
                local ok, p = pcall(function() return ov[spec.var] end)
                if ok and p and p:IsValid() then
                    varCount = varCount + 1
                    seen[p:GetFullName()] = true
                    pages[#pages + 1] = { page = p, spec = spec }
                end
            end
        end
    end
    for _, spec in ipairs(PAGE_CLASSES) do
        for _, list in ipairs({ FindAllOf(spec.class) or {}, FindAllOf("/Script/SIGISPlugin." .. spec.class) or {} }) do
            for _, p in ipairs(list) do
                local ok, name = pcall(function() return p:GetFullName() end)
                if p:IsValid() and not (ok and name and seen[name]) then
                    if ok and name then seen[name] = true end
                    pages[#pages + 1] = { page = p, spec = spec }
                end
            end
        end
    end
    if not diagDone then
        diagDone = true
        X.log(("pveregion diag: mainOverlay=%d overlayPageVars=%d"):format(ovCount, varCount))
        trace(("collect: overlays=%d overlayPageVars=%d pages=%d"):format(ovCount, varCount, #pages))
    end
    return pages
end

local function fill(box)
    local pc = require("cache").menuPc()
    local wbl = StaticFindObject("/Script/UMG.Default__WidgetBlueprintLibrary")
    local rowClass = StaticFindObject(ROWCLASS)
    if not (pc and pc:IsValid() and wbl and box and box:IsValid() and rowClass) then return false end
    for i = 0, 5 do
        local ok, b = pcall(function() return wbl:Create(pc, rowClass, pc) end)
        if not ok or not (b and b:IsValid()) then return false end
        b.pvregion = i
        box:AddChild(b)
        dress(b, i)
    end
    return true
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
    for _, w in ipairs(FindAllOf("SIGIS_MenuMain_C") or {}) do
        local okN, n = pcall(function() return w:GetFullName() end)
        if okN and n:find("Transient", 1, true) then
            pcall(function() w:New_RefreshCrewInfo_OldSystem() end)
            break
        end
    end
    X.log(("pveregion: picked %s (region %d, save ok=%s%s)"):format(NAMES[i], i, tostring(okS),
        okS and "" or (" " .. tostring(eS))))
end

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
    for _, w in ipairs(FindAllOf("SIGIS_MenuMain_C") or {}) do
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

-- Every tick in the lobby (from main.lua): hook the row's pressed event once, and fill the page when it
-- is open (or merely present) with no rows in it.
local function tickBody()
    local now = os.clock()
    if now < tickNext then return end
    tickNext = now + 0.5
    pcall(probeTick)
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
    for _, h in ipairs(collectPages()) do
        local vis = false
        pcall(function() vis = h.page:IsVisible() end)
        if not vis then
            visStart[h.spec.box] = nil
        else
            visStart[h.spec.box] = visStart[h.spec.box] or now
            local box = h.page[h.spec.box]
            local n = 0
            pcall(function() n = (box and box:IsValid()) and box:GetChildrenCount() or 0 end)
            -- Vanilla parity: the game makes its own rows from our backend's ping list once the page
            -- opens (run42: game rows AND mod rows both showed = duplicates). So only rescue the
            -- black-page case: visible and still empty 3s after open, then fill.
            if n == 0 and now - visStart[h.spec.box] > 3 and fill(box) then
                X.log("pveregion: region page filled (6 rows, " .. h.spec.class .. ")")
                trace("filled 6 rows into " .. h.spec.class .. " box " .. h.spec.box)
            end
        end
    end
end

function M.tick()
    local ok, err = pcall(tickBody)
    if not ok then trace("tick error: " .. tostring(err)) end
end

return M