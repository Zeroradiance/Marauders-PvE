-- Tests for cache.all (mods/PvEDirector/Scripts/cache.lua): the menu's widget lists are searched for once and then
-- kept current by the game's own construction event. Run from the repo root:  lua scripts/test_cache.lua

local scans, world, notify = {}, {}, nil

local function class(name, super)
    return { GetFName = function() return { ToString = function() return name end } end,
             GetSuperStruct = function() return super end, IsValid = function() return true end }
end

local Widget = class("Widget")
local Button = class("Button", Widget)
local GameButton = class("GameButton_C", Button)
local Menu = class("SIGIS_MenuMain_C", class("UserWidget", Widget))

local function object(cls) return { dead = false, GetClass = function() return cls end } end

local function derives(cls, name)
    while cls do
        if cls.GetFName():ToString() == name then return true end
        cls = cls.GetSuperStruct()
    end
    return false
end

function FindAllOf(name)
    scans[name] = (scans[name] or 0) + 1
    local out = {}
    for _, o in ipairs(world) do
        if not o.dead and derives(o:GetClass(), name) then out[#out + 1] = o end
    end
    return #out > 0 and out or nil
end

function FindFirstOf(name) return (FindAllOf(name) or {})[1] end

function NotifyOnNewObject(path, fn)
    assert(path == "/Script/UMG.Widget", "watched " .. path)
    assert(not notify, "watched twice")
    notify = fn
end

local function spawn(cls)
    local o = object(cls)
    world[#world + 1] = o
    if notify then notify(o) end
    return o
end

local now = 100
os.clock = function() return now end

local Cache = dofile("mods/PvEDirector/Scripts/cache.lua")
Cache.init(function(o) return o ~= nil and not o.dead end)

local function same(got, want, what)
    assert(#got == #want, ("%s: %d objects, wanted %d"):format(what, #got, #want))
    for i = 1, #want do assert(got[i] == want[i], what .. ": wrong object " .. i) end
end

local a = spawn(Button)
same(Cache.all("Button"), { a }, "first look")
same(Cache.all("Button"), { a }, "second look")
assert(scans.Button == 1, "searched again for a list it has")

local b = spawn(GameButton) -- a subclass, made after the list
same(Cache.all("Button"), { a, b }, "new widget")
assert(scans.Button == 1, "searched again for a new widget")

a.dead = true
same(Cache.all("Button"), { b }, "destroyed widget")

-- a class that isn't there yet: not searched for on every call, and seen as soon as it is made
same(Cache.all("SIGIS_MenuMain_C"), {}, "absent")
same(Cache.all("SIGIS_MenuMain_C"), {}, "still absent")
assert(scans.SIGIS_MenuMain_C == 1, "searched again at once for an absent class")
local m = spawn(Menu)
same(Cache.all("SIGIS_MenuMain_C"), { m }, "made later")
same(Cache.all("/Script/SIGISPlugin.SIGIS_MenuMain_C"), { m }, "by full path")
assert(scans.SIGIS_MenuMain_C == 1)

-- an empty list is searched again after a while, in case the event missed something
m.dead = true
local quiet = object(Menu)
world[#world + 1] = quiet -- made without an event
same(Cache.all("SIGIS_MenuMain_C"), {}, "before the retry")
now = now + 31
same(Cache.all("SIGIS_MenuMain_C"), { quiet }, "after the retry")

-- nobody asking while thousands of widgets are made (a raid): the lists are searched afresh, not fed a backlog
for _ = 1, 5000 do spawn(Widget) end
local c = spawn(Button)
same(Cache.all("Button"), { b, c }, "after a flood")
assert(scans.Button == 2, "one fresh search after a flood, got " .. scans.Button)

print("cache: ok")
