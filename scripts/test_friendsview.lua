-- Tests for mods/PvEDirector/Scripts/friendsview.lua: a friends list stuck on its loading page is handed the game's
-- own "no Steam friends". Run from the repo root:  lua scripts/test_friendsview.lua

local function view(page, dead)
    local v = { dead = dead, given = {} }
    v.PageSwitcher = { GetActiveWidgetIndex = function() return page end }
    v.SetSteamInfos = function(_, infos) v.given[#v.given + 1] = infos end
    return v
end

local views, asked = {}, {}
local now = 100
os.clock = function() return now end

local Friends = dofile("mods/PvEDirector/Scripts/friendsview.lua")
Friends.init(function(cls) asked[#asked + 1] = cls return views end, function(o) return not o.dead end)

local loading, shown, gone = view(1), view(0), view(1, true)
views = { loading, shown, gone }
Friends.tick()
assert(asked[1] == "PgosFriendsPanelFriendsView", "asked for " .. tostring(asked[1]))
assert(#loading.given == 1 and next(loading.given[1]) == nil, "a loading list gets an empty Steam friend list")
assert(#shown.given == 0, "a list that shows is left alone")
assert(#gone.given == 0, "a destroyed view is left alone")

now = 100.1
Friends.tick()
assert(#loading.given == 1, "looked again at once")
now = 101
Friends.tick()
assert(#loading.given == 2, "still loading a second later: handed it again")
print("friendsview: ok")
