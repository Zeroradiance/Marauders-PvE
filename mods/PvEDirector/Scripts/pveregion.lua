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

local ROWCLASS = "/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C"
local PRESSED = "/SIGISPlugin/Widgets/MainMenu/MatchmakingSettings/SIGIS_MatchmakingRegion_Subwidget.SIGIS_MatchmakingRegion_Subwidget_C:"
    .. "BndEvt__SIGIS_MatchmakingRegion_Subwidget_Btn_MatchmakingSetting_K2Node_ComponentBoundEvent_1_OnButtonPressedEvent__DelegateSignature"
local NAMES = {
    [0] = "USA EAST", [1] = "USA WEST", [2] = "USA SOUTH",
    [3] = "EU CENTRAL", [4] = "ASIA NORTH", [5] = "ASIA SOUTH",
}

local filled, lastPress, hookAt, hookedAddr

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

local function fill(page)
    local pc = require("cache").menuPc()
    local wbl = StaticFindObject("/Script/UMG.Default__WidgetBlueprintLibrary")
    local rowClass = StaticFindObject(ROWCLASS)
    local box = page.WrapBox_RegionList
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

-- A click on one of our rows: the game's save, the game's close, the game's box writer.
local function onPressed(ctx)
    local now = os.clock()
    if now - lastPress < 0.5 then return end -- (one click, however many hooks see it)
    local ok, w = pcall(function() return ctx:get() end)
    if not ok or not (w and w:IsValid()) or not w.pvregion then return end
    lastPress = now
    local i = w.pvregion
    local gi = FindFirstOf("SIGISGameInstancePGOS")
    local okS, eS = pcall(function() return gi and gi:SetAndSaveRegionSelect(i) end)
    for _, sel in ipairs(FindAllOf("Crew_MatchmakingTypeSelect_Widget_C") or {}) do
        if sel:IsValid() then pcall(function() sel:FORCE_CLOSE_MatchmakingAndRegionSelect() end) end
    end
    for _, w in ipairs(FindAllOf("SIGIS_MenuMain_C") or {}) do
        local okN, n = pcall(function() return w:GetFullName() end)
        if okN and n:find("Transient", 1, true) then
            pcall(function() w:New_RefreshCrewInfo_OldSystem() end)
            break
        end
    end
    filled = false
    X.log(("pveregion: picked %s (region %d, save ok=%s%s)"):format(NAMES[i], i, tostring(okS),
        okS and "" or (" " .. tostring(eS))))
end

function M.init(ctx)
    X = ctx
end

-- Every tick in the lobby (from main.lua): hook the row's pressed event once, and fill the page when it
-- is open (or merely present) with no rows in it.
function M.tick()
    local now = os.clock()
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
    local any = false
    for _, page in ipairs(FindAllOf("Crew_MatchmakingTypeSelect_Widget_C") or {}) do
        if page:IsValid() then
            any = true
            if not filled then
                local box = page.WrapBox_RegionList
                local n = 0
                pcall(function() n = (box and box:IsValid()) and box:GetChildrenCount() or 0 end)
                if n == 0 then
                    if fill(page) then
                        filled = true
                        X.log("pveregion: region page filled (6 rows)")
                    end
                end
            end
        end
    end
    if not any then filled = false end -- (a raid took the page down; the next lobby refills)
end

return M