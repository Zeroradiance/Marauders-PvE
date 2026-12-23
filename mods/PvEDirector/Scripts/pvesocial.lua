-- pvesocial.lua: the lobby's left bar, drawn by the mod (option 2 — user decision 2026-12-22).
-- Vanilla (docs/shot-vanilla-social-guide.png + shot-vanilla-friends-panel-rail.png) carries a left bar
-- in two parts: a thin icon strip on the edge (profile, +, mail, friends, chat; cog + exit at the
-- bottom) and the pages that open from it (the friends page: "FRIEND PAGE LAST FRIENDS", tabs,
-- filter, entries). Offline the game builds NEITHER (the PGOS social handshake gates both; splash.lua
-- logs the absence, and forcing the game's own overlay was tried and reverted). So the bar is
-- rendered here: the icon strip with placeholder icons, and the friends page beside it. Data comes
-- from bridge/social.txt (plain key=value lines the Rust backend will write; a seed stands in until
-- the feed lands). Display-only for now (HitTestInvisible, ui.card #567 precedent).
local UI = require("ui")

local RAIL_W = 40
local PANEL_W = 250
local ROW = 44
local DIM = { R = 0.62, G = 0.62, B = 0.66, A = 1 }
local BRIGHT = { R = 0.92, G = 0.92, B = 0.94, A = 1 }
local INK = { R = 0.055, G = 0.06, B = 0.07, A = 0.92 }
local RAILINK = { R = 0.035, G = 0.04, B = 0.05, A = 0.95 }

local X -- log, valid, project, lib
local host, tree, root
local sig, nextAt, pcSeen

local function viewHeight(pc)
    local vh = 1080
    pcall(function()
        local wll = X.lib and X.lib("/Script/UMG.Default__WidgetLayoutLibrary")
        if wll then
            local vp, sc = wll:GetViewportSize(pc), wll:GetViewportScale(pc)
            if sc and sc > 0 then vh = vp.Y / sc end
        end
    end)
    return vh
end

local function seed()
    return {
        friends = {
            { name = "ASH", status = "ONLINE", detail = "IN LOBBY" },
            { name = "BEX", status = "OFFLINE", detail = "LAST SEEN YESTERDAY" },
        },
    }
end

local function readLines()
    local out = {}
    local fh = io.open(X.project .. "bridge/social.txt", "r")
    if not fh then return nil end
    for l in fh:lines() do
        local line = l:gsub("%s+$", "")
        if line ~= "" and not line:match("^#") then out[#out + 1] = line end
    end
    fh:close()
    return out
end

local function parse(lines)
    local d = { friends = {} }
    for _, line in ipairs(lines) do
        local k, v = line:match("^([%w_]+)=(.*)$")
        if k == "friend" then
            local name, status, detail = v:match("^([^|]*)|?([^|]*)|?(.*)$")
            d.friends[#d.friends + 1] = { name = name or "?", status = status or "OFFLINE", detail = detail or "" }
        end
    end
    return d
end

local function text(s, size, col, x, y, w)
    local b = UI.text(tree, s, size, col)
    UI.place(root, b, x, y, w or (PANEL_W - 20), size + 10)
    return b
end

local function box(x, y, w, h, col)
    local b = UI.make(tree, "Border")
    pcall(function() b:SetBrushColor(col) end)
    UI.place(root, b, x, y, w, h)
    return b
end

-- The icon strip: placeholder squares with letters (the game's own icon textures belong to the
-- PgosOverlay plugin the game never builds offline; glyphs in the game font are a font gamble).
local RAIL_ICONS = { "P", "+", "M", "F", "C" }
local function rail(vh)
    box(0, 0, RAIL_W, vh, RAILINK)
    for i, g in ipairs(RAIL_ICONS) do
        box(8, 8 + (i - 1) * 40, 24, 24, { R = 0.12, G = 0.12, B = 0.15, A = 1 })
        text(g, 12, DIM, 16, 12 + (i - 1) * 40, 16)
    end
    -- cog + exit at the bottom, like the reference
    local y = vh - 68
    box(8, y, 24, 24, { R = 0.12, G = 0.12, B = 0.15, A = 1 })
    text("S", 12, DIM, 16, y + 4, 16)
    box(8, y + 32, 24, 24, { R = 0.12, G = 0.12, B = 0.15, A = 1 })
    text("X", 12, DIM, 16, y + 36, 16)
end

-- The friends page, beside the strip (vanilla: the page opens to the right of the icon bar).
local function panel(d, vh)
    local px = RAIL_W
    box(px, 0, PANEL_W, vh, INK)
    text("FRIEND PAGE  LAST FRIENDS", 10, DIM, px + 8, 8)
    box(px, 26, PANEL_W, 26, { R = 0.12, G = 0.12, B = 0.14, A = 1 })
    text("FRIENDS", 12, BRIGHT, px + 14, 32)
    text("BLOCKED", 12, DIM, px + 130, 32)
    text("Filter by Name", 12, DIM, px + 14, 62)
    box(px, 84, PANEL_W, 1, { R = 0.15, G = 0.15, B = 0.17, A = 1 })
    local y = 96
    for _, f in ipairs(d.friends) do
        text(f.name, 14, BRIGHT, px + 34, y, PANEL_W - 60)
        text(f.status .. (f.detail ~= "" and ("  ·  " .. f.detail) or ""), 10, DIM, px + 34, y + 18, PANEL_W - 60)
        text("...", 14, DIM, px + PANEL_W - 26, y + 2)
        box(px + 12, y + ROW - 2, PANEL_W - 24, 1, { R = 0.10, G = 0.10, B = 0.12, A = 1 })
        y = y + ROW
    end
    if #d.friends == 0 then
        text("no friends yet", 12, DIM, px + 20, y + 8)
    end
end

local function build(d)
    if host and X.valid(host) then UI.remove(host) end
    host, tree, root = UI.host(pcSeen)
    if not host then return end
    local vh = viewHeight(pcSeen)
    X.log(("pvesocial: bar build vh=%s"):format(tostring(vh))) -- S/X bottom icons never render; trace the anchor
    rail(vh)
    -- Vanilla keeps the page CLOSED until its icon is clicked; offline there is no click path
    -- (HitTestInvisible bar), so parity = strip only. bridge/social_open.txt opens the page for
    -- verification shots.
    local open = io.open(X.project .. "bridge/social_open.txt", "r")
    if open then
        open:close()
        panel(d, vh)
    end
    -- display-only: the bar renders and must not eat lobby clicks (ui.card #567 precedent)
    pcall(function() host:SetVisibility(4) end)
    host:AddToViewport(5000)
end

local M = {}

function M.init(ctx)
    X = ctx
end

function M.frame(pc)
    if not (pc and X.valid(pc)) then return end
    -- lobby-only: the rail must not show on the splash/title screen (user 2026-12-23)
    local Splash = require("splash")
    if Splash.lobbyOpen and not Splash.lobbyOpen() then return end
    pcSeen = pc -- the host widget is made with the player controller (ui.lua #499)
    local now = os.clock()
    if now < (nextAt or 0) then return end
    nextAt = now + 1
    local lines = readLines()
    local d = lines and parse(lines) or seed()
    local s = lines and table.concat(lines, "\n") or "seed"
    if s == sig and host and X.valid(host) then return end
    -- vh=0 at the first build (viewport not ready) put the bottom gear/exit icons at y=-68
    -- (off-screen). Don't latch the sig until a build saw a real viewport height; retry next frame.
    if viewHeight(pcSeen) <= 0 then return end
    sig = s
    local ok, err = pcall(build, d)
    if not ok then X.log("pvesocial: bar build failed: " .. tostring(err)) sig = nil end
end

return M