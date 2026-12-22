-- How often the downed Capital Ship location is on the map (#612).
--
-- A space map's MainWorldNodeManager (RaidWorldProcManager) rolls each of its node spots (NodePoint_C) from a weighted
-- table when it loads. The side spots of Space_Solo_02 and Space_Beta roll from tables that include the Capital Ship
-- (NodePoint_Solo_Table_02: 10 of 255 on 9 spots, about 3 raids in 10; NodePoint_Beta_Table_01: 5 of 215 on 9 spots,
-- about 1 in 5). It is a unique location: however many spots roll it, the map gets one.
--
-- The tables are loaded again with every map, so the weight is written when the map's node manager is created
-- (NotifyOnNewObject): after its tables are loaded, before the spots roll (they roll later, in its TimedSpawning).
-- pve_loot_weight (native/pvepatch.c) reads and writes a row's Weighting. Spots that roll the Capital Ship once it's
-- placed stay empty, so a high setting also means fewer decorations, minefields and Mini Mines on those maps.
--
-- A raid condition sets this too (Spawns:CAPITAL_LOCATION), but conditions are applied on the map's first frame, after
-- the roll: so the value used here is the picked condition's when it has one (conditions.lua M.value).
local M = {}
local X -- log, project, conditions

local CFG = {
    CAPITAL_LOCATION = 1, -- x the game's weight for the Capital Ship on node spots (0 = never, 1 = the game's own)
}
M.CFG = CFG

local KEY = "Spawns:CAPITAL_LOCATION"
local ROW = "CapitalShip"
local weight -- pve_loot_weight(table, row name index, weight or -1) -> weight before, -1 if no such row
local base = {} -- table full name -> the game's own weight, read the first time the table is seen

local function setting()
    local v = X.conditions and X.conditions.value(KEY)
    if v == nil then v = CFG.CAPITAL_LOCATION end
    return math.max(0, tonumber(v) or 1)
end

-- The node tables loaded now that have a Capital Ship row: LootList tables under NodeSystem/NodePointTables.
local function tables()
    local out = {}
    for _, t in ipairs(FindAllOf("DataTable") or {}) do
        if t:IsValid() then
            local name = t:GetFullName()
            if name:find("/NodeSystem/NodePointTables/", 1, true) then
                local rs = t.RowStruct
                if rs and rs:IsValid() and rs:GetFName():ToString() == "LootList" then out[#out + 1] = { t = t, name = name } end
            end
        end
    end
    return out
end

local function onManager()
    local mult = setting()
    local row = FName(ROW):GetComparisonIndex()
    local done = {}
    for _, e in ipairs(tables()) do
        local at = math.tointeger(e.t:GetAddress())
        local was = at and weight(at, row, -1) or -1
        if was >= 0 then
            if base[e.name] == nil then base[e.name] = was end
            local w = math.floor(base[e.name] * mult + 0.5)
            if w ~= was then weight(at, row, w) end
            done[#done + 1] = ("%s %d -> %d"):format(e.name:match("[^.]+$"), base[e.name], w)
        end
    end
    if #done > 0 and mult ~= 1 then X.log(("capital ship location: x%g (%s)"):format(mult, table.concat(done, ", "))) end
end

function M.init(ctx)
    X = ctx
    weight = package.loadlib(X.project .. "native/pvepatch.dll", "pve_loot_weight")
    if not weight then X.log("capital ship location: pvepatch.dll has no pve_loot_weight, odds stay the game's") return end
    local ok, err = pcall(NotifyOnNewObject, "/Script/RaidGame.RaidWorldProcManager", function()
        local okm, errm = pcall(onManager)
        if not okm then X.log("capital ship location: " .. tostring(errm)) end
    end)
    if not ok then X.log("capital ship location: can't watch the node manager: " .. tostring(err)) end
end

return M
