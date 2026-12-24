-- Upscaling and sharpness (#628): engine console variables, set from features.lua (F10 > Features, the launcher's
-- SETTINGS). Players found the game's resolution scale blurry, even at 4K: below 100 % it upscales with a plain
-- spatial filter after TAA, and TAA itself has no sharpening. UE 4.26 has TAAU (temporal upsampling) and a
-- tonemapper sharpen built in, so no third-party files are needed for these.
--   TAAU         1 = r.TemporalAA.Upsampling 1: the game's resolution scale upsamples inside TAA (cleaner, sharper
--                below 100 %; no change at 100 %). 0 = the game's own.
--   SHARPEN      r.Tonemapper.Sharpen 0-2 (0 = the game's: none).
--   RENDER_SCALE 0 = the game's own resolution scale (its Settings slider); 50-100 = r.ScreenPercentage, which then
--                overrides that slider (console values outrank the game's settings until the game restarts).
--   MOTION_BLUR  1 = the game's, 0 = r.MotionBlurQuality 0.
--   UNLIMITED_FPS 1 = t.MaxFPS 0. The game's Settings stop at 144 and it writes its cap back at start and whenever
--                video settings are applied, so this one is checked against the live value and sent again.
-- Tested in game (2026-12-05, Space_Alpha, 1600x900): at 67 % the game's spatial upscale left speckles on thin
-- highlights; TAAU at 67 % was clean; sharpen 0.8 visibly crisped native 100 %.
-- Values are compared once a second and only changes are sent. A setting turned back to the game's own gets the value
-- the game had before we first changed it.
local M = {}
local Features = require("features")

local orig = {} -- cvar -> the game's value before we first set it
local set = {}  -- cvar -> the value we last set
local nextAt = 0

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- The values wanted now: cvar -> number, or false for "the game's own".
local function wanted()
    local scale = tonumber(Features.RENDER_SCALE) or 0
    return {
        ["r.TemporalAA.Upsampling"] = (tonumber(Features.TAAU) or 1) >= 1 and 1 or false,
        ["r.Tonemapper.Sharpen"] = (tonumber(Features.SHARPEN) or 0) > 0 and clamp(tonumber(Features.SHARPEN), 0, 2) or false,
        ["r.ScreenPercentage"] = scale > 0 and clamp(scale, 50, 100) or false,
        ["r.MotionBlurQuality"] = (tonumber(Features.MOTION_BLUR) or 1) < 1 and 0 or false,
        ["t.MaxFPS"] = (tonumber(Features.UNLIMITED_FPS) or 0) >= 1 and 0 or false,
    }
end

-- ctx: whatever the director's tick runs on (a controller, or the lobby's widget); log: main's log.
function M.tick(ctx, log)
    local now = os.clock()
    if now < nextAt then return end
    nextAt = now + 1
    local k = StaticFindObject("/Script/Engine.Default__KismetSystemLibrary")
    local gs = StaticFindObject("/Script/Engine.Default__GameplayStatics")
    if not (k and k:IsValid() and gs and gs:IsValid()) then return end
    local pc = gs:GetPlayerController(ctx, 0) -- the local player's, as the console command's world context
    if not (pc and pc:IsValid()) then return end
    for name, v in pairs(wanted()) do
        local target = v
        if v == false then target = orig[name] end -- back to the game's own (nil: never changed)
        if name == "t.MaxFPS" and v ~= false and set[name] == target
            and k:GetConsoleVariableFloatValue(name) ~= target then
            set[name] = nil -- the game put its own cap back
        end
        if target ~= nil and set[name] ~= target then
            if orig[name] == nil then
                local ok, cur = pcall(function() return k:GetConsoleVariableFloatValue(name) end)
                orig[name] = ok and cur or 0
            end
            k:ExecuteConsoleCommand(pc, ("%s %s"):format(name, tostring(target)), pc)
            set[name] = target
            if v == false then set[name], orig[name] = nil, nil end
            log(("upscale: %s %s%s"):format(name, tostring(target), v == false and " (the game's own again)" or ""))
        end
    end
end

return M
