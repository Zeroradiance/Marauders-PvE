-- First-use hints (#389, the second half after keyhelp.lua's key list): a short line on screen the first time a player
-- reaches a few moments, each once per save. Seen ids live in <backend>/saves/<active save id>/hints_seen.txt (one id a
-- line, like rivalcrews.lua's baron_streak.txt), or hints_seen.txt next to the backend without a launcher save.
-- The panel is keyhelp.lua's pattern (a DebugInfo_Widget host refilled with a Border and a TextBlock), shown SHOW_SECONDS;
-- a new world drops it (its widgets belong to the old world: never touched again, never rooted). Switch: features.HINTS.
-- NOT tested in game (2026-11-25).
local M = {}
local UI = require("ui")
local valid, lib, log -- main.lua's helpers (init)
local host, hideAt, seen, seenPath
local queue = {}
local flashHost, flashUntil -- M.flash: one line of feedback, centred, the newest replacing the last
local notes = {} -- one-off lines (M.note): shown once, never saved as seen, even with hints off

local SHOW_SECONDS = 8
local INK = { R = 0.02, G = 0.022, B = 0.028, A = 0.85 } -- a little lighter than ui.lua's
local ACCENT = { R = 0.95, G = 0.5, B = 0.12, A = 1 }

M.TEXT = {
    lobby = "F9 debug and key list, F10 PvE settings, F11 crew",
    raid = "N minimap, M overview, B next task",
    helm = "Hold Shift (Run) at the Rustbucket's helm: boost",
    mine = "F with a ToolKit defuses",
    crew = "Your crew follows you; F11 manages them",
}

function M.init(ctx) valid, lib, log = ctx.valid, ctx.lib, ctx.log end

local function path()
    local dir = require("pvebackend")
    local ok, id = pcall(function()
        local f = io.open(dir .. "active_save.txt", "r")
        if not f then return nil end
        local t = f:read("*l"); f:close()
        t = (t or ""):gsub("^%s+", ""):gsub("%s+$", "")
        return t:match("^[%w_%-%.]+$") and t ~= "." and t ~= ".." and t or nil
    end)
    if ok and id then
        local sdir = dir .. "saves/" .. id .. "/"
        local f = io.open(sdir .. "meta.json", "r")
        if f then f:close() return sdir .. "hints_seen.txt" end
    end
    return dir .. "hints_seen.txt"
end

-- Read once per world (the launcher can switch saves between sessions, never inside a world).
local function load()
    if seen then return end
    seen, seenPath = {}, path()
    local f = io.open(seenPath, "r")
    if not f then return end
    for line in f:lines() do
        local id = line:match("^%s*([%w_]+)")
        if id then seen[id] = true end
    end
    f:close()
end

local function mark(id)
    seen[id] = true
    local f = io.open(seenPath, "a")
    if f then f:write(id, "\n") f:close() end
end

local function hide()
    local h = host
    host = nil
    UI.remove(h)
end


local function show(pc, str, plain)
    host = UI.card(pc, { x = 40, y = 80, w = 520, row = 26, pad = 5, size = 15, bg = INK,
        lines = { { text = (plain and "" or "Tip: ") .. str, col = ACCENT, x = 5 } } })
    return host ~= nil
end

-- New world: the panel's widgets went with it. Dropped, never touched again; the queue starts over.
function M.reset()
    host, hideAt, seen = nil, nil, nil
    flashHost, flashUntil = nil, nil
    queue, notes = {}, {}
end

local function want(id)
    if seen[id] then return end
    for _, q in ipairs(queue) do if q == id then return end end
    queue[#queue + 1] = id
end

-- A line for this world only, shown in this panel after whatever is up now (the minimap hidden, #631): PlayerController
-- ClientMessage text never shows in this game (NOTES, salvage while docked).
function M.note(str) notes[#notes + 1] = str end

-- Short feedback in the middle of the screen, at once, for `seconds` (default 4): what PlayerController ClientMessage was
-- used for, whose text never shows in this game (taken items, boost, gate taps, the quit warning, rival crews). A new
-- one replaces the one up; long text wraps at FLASH_CHARS. Shown with hints off too. Hidden by M.update. At the top
-- centre: lower, it covered the raid's LOOT KILL ESCAPE banner and oxygen timer.
local FLASH_CHARS, FLASH_W = 70, 640
local function wrap(str)
    local lines, line = {}, ""
    for word in tostring(str):gmatch("%S+") do
        if line ~= "" and #line + 1 + #word > FLASH_CHARS then
            lines[#lines + 1] = line
            line = word
        else
            line = line == "" and word or (line .. " " .. word)
        end
    end
    if line ~= "" then lines[#lines + 1] = line end
    return lines
end

function M.flash(pc, str, seconds)
    if not (valid and valid(pc)) then return end
    if flashHost then UI.remove(flashHost) flashHost = nil end
    local lines = {}
    local longest = 0
    for _, l in ipairs(wrap(str)) do
        lines[#lines + 1] = { text = l, col = ACCENT }
        longest = math.max(longest, #l)
    end
    if #lines == 0 then return end
    local ok, h = pcall(UI.card, pc, { y = 24, w = math.min(FLASH_W, 40 + longest * 9), row = 26, pad = 5, size = 15,
        bg = INK, z = 5012, lines = lines })
    if ok and h then
        flashHost, flashUntil = h, os.clock() + (seconds or 4)
    elseif not ok then
        log("flash failed: " .. tostring(h))
    end
end

-- From main.lua's update. lobby: the main menu; raid: a raid or space map; space: a space map.
function M.update(pc, lobby, raid, space)
    if not valid(pc) then return end
    local now = os.clock()
    if flashHost and now >= flashUntil then
        UI.remove(flashHost)
        flashHost = nil
    end
    if host then
        if now < hideAt then return end
        hide()
    end
    if notes[1] then
        local ok, shown = pcall(show, pc, table.remove(notes, 1), true)
        if ok and shown then hideAt = now + SHOW_SECONDS end
        if not ok then log("note failed: " .. tostring(shown)) end
        return
    end
    if require("features").HINTS ~= 1 then return end
    load()
    if lobby then want("lobby") end
    if raid and not space and valid(pc.Pawn) then want("raid") end
    if space and require("shipspeed").atHelm then want("helm") end
    if raid and not space and require("defuse").nearStation() then want("mine") end
    local okC, n = pcall(function() return require("hire").crewCount() end)
    if okC and (n or 0) > 0 then want("crew") end
    local id = table.remove(queue, 1)
    if not id then return end
    local ok, shown = pcall(show, pc, M.TEXT[id])
    if ok and shown then
        hideAt = now + SHOW_SECONDS
        mark(id)
        log("hint shown: " .. id)
    else
        seen[id] = true -- not again this world (no log spam); the file isn't marked, so it's tried next world
        if not ok then log("hint failed: " .. tostring(shown)) end
    end
end

return M
