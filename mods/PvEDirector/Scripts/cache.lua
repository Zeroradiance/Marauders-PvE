-- Objects many modules look up again and again, found once and kept while valid (main.lua's valid: pve_alive first).
-- A FindFirstOf walks every object in the game: the lobby helpers asked for the menu's player controller every frame
-- (~600 scans and ~7 s of every 10 s in a tester's frames: log, build 23), and two space-map helpers asked for the
-- world twice a second (#336).
local M = {}
local valid = function() return false end
local MISS_WAIT = 2 -- s before looking again after finding nothing (there's no menu controller in a raid)
local kept, missAt = {}, {}

function M.init(v) valid = v end

local function find(cls)
    local o = kept[cls]
    if valid(o) then return o end
    kept[cls] = nil
    local now = os.clock()
    if missAt[cls] and now - missAt[cls] < MISS_WAIT then return nil end
    o = FindFirstOf(cls)
    if valid(o) then kept[cls], missAt[cls] = o, nil return o end
    missAt[cls] = now
    return nil
end

-- Every instance of a widget class (and of classes derived from it), for the lists the menu asks for again and again.
-- A FindAllOf is a walk of every object (25-30 ms): the menu's lists added up to a 135-180 ms freeze every second or
-- so (profile.txt, 2026-12-24). Searched once, then kept current by the game's own construction event.
local EMPTY_WAIT = 30 -- s before searching again for a list that's empty, in case the event missed one
local BACKLOG = 4000 -- widgets made with nobody asking (a raid): past this, search afresh next time
local lists, supers = {}, {}
local made, watching, overflow = {}, nil, false

-- The callback does no more than note the widget: it's sorted on the next ask.
local function watch()
    watching = pcall(NotifyOnNewObject, "/Script/UMG.Widget", function(o)
        if overflow then return end
        made[#made + 1] = o
        if #made > BACKLOG then made, overflow = {}, true end
    end)
end

-- The names of a widget's class and its parents.
local function namesOf(o)
    local c = o:GetClass()
    local own = c:GetFName():ToString()
    local names = supers[own]
    if names then return names end
    names = {}
    while c and c:IsValid() do
        names[#names + 1] = c:GetFName():ToString()
        c = c:GetSuperStruct()
    end
    supers[own] = names
    return names
end

local function sortNew()
    if overflow then lists, overflow = {}, false end
    local new = made
    made = {}
    if not next(lists) then return end
    for _, o in ipairs(new) do
        if valid(o) then
            local ok, names = pcall(namesOf, o)
            for _, name in ipairs(ok and names or {}) do
                local l = lists[name]
                if l then l.items[#l.items + 1] = o end
            end
        end
    end
end

-- `cls` as FindAllOf takes it: a short name, or a full "/Script/Module.Name" path.
function M.all(cls)
    if watching == nil then watch() end
    if not watching then return FindAllOf(cls) or {} end
    sortNew()
    local name = cls:match("[^.]+$")
    local l = lists[name]
    local live = {}
    if l then
        for _, o in ipairs(l.items) do
            if valid(o) then live[#live + 1] = o end
        end
        l.items = live
        if #live > 0 or os.clock() - l.at < EMPTY_WAIT then return { table.unpack(live) } end
    end
    live = FindAllOf(cls) or {}
    lists[name] = { items = live, at = os.clock() }
    return { table.unpack(live) }
end

function M.menuPc() return find("MenuPlayerController_C") end

function M.world() return find("World") end

-- Your raid controller and the game instance (a FindFirstOf of either was 30-60 ms, several times a minute: players'
-- frames: lines, build 40, #336).
function M.raidPc() return find("MainPlayerController_C") end

function M.gameInstance() return find("SIGIS_ExampleGameInstance_C") end

return M
