-- Tests for upscale.lua's "Unlimited frame rate" setting (mods/PvEDirector/Scripts/upscale.lua). Run from the repo
-- root:  lua scripts/test_upscale.lua
local Features = { TAAU = 0, SHARPEN = 0, RENDER_SCALE = 0, MOTION_BLUR = 1, UNLIMITED_FPS = 1 }
package.loaded.features = Features

local cvars, sent, now = { ["t.MaxFPS"] = 144 }, {}, 0
os.clock = function() return now end

local function valid(t) t.IsValid = function() return true end return t end
local kismet = valid({
    GetConsoleVariableFloatValue = function(_, name) return cvars[name] or 0 end,
    ExecuteConsoleCommand = function(_, _, cmd)
        local name, v = cmd:match("^(%S+) (%S+)$")
        cvars[name] = tonumber(v)
        sent[#sent + 1] = cmd
    end,
})
local statics = valid({ GetPlayerController = function() return valid({}) end })
function StaticFindObject(path) return path:find("Kismet") and kismet or statics end

package.path = "mods/PvEDirector/Scripts/?.lua;" .. package.path
local function fresh()
    package.loaded.upscale = nil
    sent = {}
    return require("upscale")
end
local function tick(U) now = now + 2; U.tick({}, function() end) end

local U = fresh()
tick(U)
assert(cvars["t.MaxFPS"] == 0, "on: the cap is removed")

cvars["t.MaxFPS"] = 144 -- the game applies its own settings again
tick(U)
assert(cvars["t.MaxFPS"] == 0, "on: removed again after the game puts its cap back")

local n = #sent
tick(U)
assert(#sent == n, "on and already unlimited: nothing sent")

Features.UNLIMITED_FPS = 0
tick(U)
assert(cvars["t.MaxFPS"] == 144, "off: the game's cap returns")
cvars["t.MaxFPS"] = 60 -- the player picks another cap in the game's settings
tick(U)
assert(cvars["t.MaxFPS"] == 60, "off: the game's cap is left alone")

U = fresh()
tick(U)
assert(#sent == 0, "off from the start: nothing sent")

print("upscale: ok")
