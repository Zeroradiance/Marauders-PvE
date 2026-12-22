-- One map census for object scans. FindAllOf walks every object (30-100 ms on a space map), and rivals.lua's station
-- survey, minimap.lua's survey and playareas.lua's scans looked for the same classes within seconds of each other.
-- Here each class is scanned once per world and the list kept (keyed by main.lua's raid.world, the world's name and
-- address, so a new world starts empty and nothing freed with the old one is ever read).
--   all(cls)          the kept list (scanned on first use), valid() objects only
--   all(cls, maxAge)  the same, scanned again when the kept list is older than maxAge seconds (actors that stream in
--                     later: a caller that used to rescan keeps doing so, at most every maxAge s)
--   refresh(cls)      a fresh scan now, kept for the others
-- Watched classes (WATCH) are scanned once per world and then kept current by NotifyOnNewObject, so all() never scans
-- them again whatever maxAge says. Their rescans were the regular 43-50 ms hitches every 10-20 s in raids (frame log,
-- 2026-12-05, #336): ship interiors (levelprops' hum, space, minimap, rivals) and mines (defuse, missions).
-- NotifyOnNewObject only resolves classes that are loaded when it's registered, so these are native classes (their
-- Blueprint subclasses included: verified across map loads, notified = FindAllOf counts). Callers that want one
-- Blueprint class filter by name (nameOf).
-- Native census (#664, native/pvefast.dll, Rust): pve_count(class name index) walks GUObjectArray directly (no wrappers)
-- and returns how many live instances of the class there are (subclasses included) and a fingerprint of that set. A
-- scan is skipped when the class has no instances, or when its set hasn't changed since the kept list was made. The
-- first non-empty scan of each class (once a session) is checked against FindAllOf; a mismatch turns the native path off for
-- that class (logged), so a wrong offset costs a scan, never a missed object.
local M = {}
M.FRESH = 3
M.NATIVE = true -- false: FindAllOf every time, as before -- seconds a scan is shared by the setup surveys before the next look scans again

local WATCH = {
    RaidSpaceshipInside = "/Script/RaidGame.RaidSpaceshipInside", -- FrigateInside_* and the rest
    RaidSubNodeActor = "/Script/RaidGame.RaidSubNodeActor",       -- space mines (Small_/Nuclear_NodeMine_C), turrets
    RaidRepActor = "/Script/RaidGame.RaidRepActor",               -- station mines (MineStaticActor_C)
    RaidWeapon = "/Script/RaidGame.RaidWeapon",                   -- every gun (space.lua hides the pod's: 4 scans of ~60 ms each per flight)
}

local valid, log -- main.lua's valid and log (M.init)
local raid -- main.lua's per-raid table (M.setRaid)
local kept = { world = false }
local names = setmetatable({}, { __mode = "k" }) -- object -> its class name (nameOf)

function M.init(ctx)
    valid, log = ctx.valid, ctx.log
    for cls, path in pairs(WATCH) do
        -- (appends only to the current world's list once it exists: a new world's objects are in its first scan)
        local ok, err = pcall(NotifyOnNewObject, path, function(o)
            local e = kept[cls]
            if e then e.list[#e.list + 1] = o end
        end)
        if not ok then
            WATCH[cls] = nil -- scanned as before
            if ctx.log then ctx.log("census: can't watch " .. cls .. ": " .. tostring(err)) end
        end
    end
end
function M.setRaid(r) raid = r end

local function forWorld()
    local w = raid and raid.world
    if kept.world ~= w then kept = { world = w } end
    return kept
end

local function alive(list)
    local out = {}
    for _, o in ipairs(list) do
        if valid(o) then out[#out + 1] = o end
    end
    return out
end

local fast -- pve_count, or false when the DLL didn't load
local nameIdx, distrust, checked = {}, {}, {}
M.stats = { native = 0, skipped = 0, scans = 0 }

-- (count, fingerprint) of cls's live instances, or nil when the native path is off for it.
local function count(cls)
    if not M.NATIVE or distrust[cls] then return nil end
    if fast == nil then
        fast = package.loadlib(require("pveproject") .. "native/pvefast.dll", "pve_count") or false
        if not fast and log then log("census: native/pvefast.dll didn't load; FindAllOf as before") end
    end
    if not fast then return nil end
    local idx = nameIdx[cls]
    if not idx then
        local ok, i = pcall(function() return FName(cls):GetComparisonIndex() end)
        idx = ok and type(i) == "number" and i > 0 and i or false
        nameIdx[cls] = idx
    end
    if not idx then return nil end
    local n, sig = fast(idx)
    if not n or n < 0 then return nil end
    M.stats.native = M.stats.native + 1
    return n, sig
end

-- false only when the native census says there is no live instance of cls (then FindFirstOf/FindAllOf would walk
-- every object for nothing); true otherwise, the native path off included. For lookups of something usually absent.
function M.any(cls)
    local n = count(cls)
    if n == 0 then M.stats.skipped = M.stats.skipped + 1 return false end
    return true
end

local function scan(cls, n)
    M.stats.scans = M.stats.scans + 1
    local list = FindAllOf(cls) or {}
    local k = forWorld()
    if n and not checked[cls] then
        checked[cls] = k.world
        if #list ~= n then
            distrust[cls] = true
            if log then log(("census: native count for %s was %d, FindAllOf %d: native off for it"):format(cls, n, #list)) end
        end
    end
    return list
end

function M.refresh(cls)
    local n, sig = count(cls)
    local e = forWorld()[cls]
    if n == 0 or (e and sig and e.sig == sig) then -- none, or the same set as the kept list: no scan
        M.stats.skipped = M.stats.skipped + 1
        if n == 0 then e = { list = {} } end
        e.at, e.sig = os.clock(), sig
        forWorld()[cls] = e
        return alive(e.list)
    end
    local list = scan(cls, n)
    forWorld()[cls] = { at = os.clock(), list = list, sig = sig }
    return alive(list)
end

function M.all(cls, maxAge)
    local e = forWorld()[cls]
    if not e then return M.refresh(cls) end
    if WATCH[cls] then
        e.list = alive(e.list) -- (drops the freed ones as it goes)
        local out = {}
        for i, o in ipairs(e.list) do out[i] = o end
        return out
    end
    if maxAge and os.clock() - e.at >= maxAge then return M.refresh(cls) end
    return alive(e.list)
end

-- The class name of a valid object ("Small_NodeMine_C"), remembered per object.
function M.nameOf(o)
    local n = names[o]
    if not n then
        n = o:GetClass():GetFName():ToString()
        names[o] = n
    end
    return n
end

-- The valid objects of one class found through a watched parent: of("RaidSubNodeActor", "Small_NodeMine_C").
function M.of(parent, cls)
    local out = {}
    for _, o in ipairs(M.all(parent)) do
        if M.nameOf(o) == cls then out[#out + 1] = o end
    end
    return out
end

return M
