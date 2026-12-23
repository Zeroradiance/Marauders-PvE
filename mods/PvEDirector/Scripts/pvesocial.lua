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

local RAIL_W = 48
local PANEL_W = 250
local ROW = 44
local DIM = { R = 0.62, G = 0.62, B = 0.66, A = 1 }
local BRIGHT = { R = 0.92, G = 0.92, B = 0.94, A = 1 }
local INK = { R = 0.055, G = 0.06, B = 0.07, A = 0.92 }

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
        you = { name = "YOU", status = "OFFLINE", detail = "" },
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
    local d = { friends = {}, mail = {}, news = {} }
    for _, line in ipairs(lines) do
        local k, v = line:match("^([%w_]+)=(.*)$")
        if k == "friend" then
            local name, status, detail = v:match("^([^|]*)|?([^|]*)|?(.*)$")
            d.friends[#d.friends + 1] = { name = name or "?", status = status or "OFFLINE", detail = detail or "" }
        elseif k == "you" then
            -- you=NAME|STATUS|AVATAR_URL (the backend's local-player line)
            local name, status, detail = v:match("^([^|]*)|?([^|]*)|?(.*)$")
            d.you = { name = name or "?", status = status or "OFFLINE", detail = detail or "" }
        elseif k == "mail" then
            -- mail=SUBJECT (the backend notification store, newest first)
            d.mail[#d.mail + 1] = v
        elseif k == "news" then
            -- news=LINE (the backend's announcement console setting)
            d.news[#d.news + 1] = v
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

-- The icon strip, styled after the vanilla left bar (docs/shot-vanilla-social-guide.png): a thin
-- TRANSLUCENT bar with bare pictograms, no opaque letter tiles. The game's own icon textures
-- belong to the PgosOverlay plugin the game never builds offline, and glyphs in the game font are
-- a font gamble, so the pictograms are drawn from thin borders (the ui.card primitive set).
-- Vanilla item list (docs/shot-vanilla-play-tab-0755.png left rail): avatar card, three pluses,
-- guide document, news bubble, friends person, mail envelope; cog + exit pinned to the bottom.
-- Glyphs are thin-outline silhouettes in the vanilla mid-gray (pixel-measured ~#565656 on screen,
-- i.e. ~0.09 linear -- the color tables here are interpreted as linear by the engine).
local RAIL_ICONS = { "+", "+", "+", "M", "N", "F", "E" }
local ICONC = { R = 0.09, G = 0.09, B = 0.10, A = 1 }
local function pic(x, y, g)
    local t = 2
    if g == "+" then
        box(x + 5, y, 2, 12, ICONC)
        box(x, y + 5, 12, 2, ICONC)
    elseif g == "A" then
        box(x + 1, y, 10, t, ICONC); box(x + 1, y + 12 - t, 10, t, ICONC)
        box(x + 1, y, t, 12, ICONC); box(x + 10 - t, y, t, 12, ICONC)
        box(x + 4, y + 2, 4, 4, ICONC)
        box(x + 2, y + 8, 8, 3, ICONC)
    elseif g == "M" then
        box(x + 2, y, 9, t, ICONC); box(x + 2, y + 11, 9, t, ICONC)
        box(x + 2, y, t, 12, ICONC); box(x + 10, y, t, 12, ICONC)
        box(x + 4, y + 3, 5, 1, ICONC); box(x + 4, y + 6, 5, 1, ICONC); box(x + 4, y + 9, 3, 1, ICONC)
    elseif g == "N" then
        box(x + 1, y, 10, t, ICONC); box(x + 1, y, t, 8, ICONC); box(x + 10, y, t, 8, ICONC)
        box(x + 2, y + 8, 3, 3, ICONC)
    elseif g == "F" then
        box(x + 4, y + 1, 4, 4, ICONC)
        box(x + 2, y + 6, 8, 3, ICONC)
        box(x + 1, y + 9, 10, 2, ICONC)
    elseif g == "E" then
        box(x, y + 2, 12, t, ICONC); box(x, y + 9, 12, t, ICONC)
        box(x, y + 2, t, 8, ICONC); box(x + 11, y + 2, t, 8, ICONC)
        box(x + 2, y + 3, 2, 1, ICONC); box(x + 4, y + 4, 2, 1, ICONC)
        box(x + 6, y + 4, 2, 1, ICONC); box(x + 8, y + 3, 2, 1, ICONC)
    elseif g == "S" then
        box(x + 3, y + 3, 6, t, ICONC); box(x + 3, y + 8, 6, t, ICONC)
        box(x + 3, y + 3, t, 6, ICONC); box(x + 8, y + 3, t, 6, ICONC)
        box(x + 5, y + 1, 2, 2, ICONC); box(x + 5, y + 9, 2, 2, ICONC)
        box(x + 1, y + 5, 2, 2, ICONC); box(x + 9, y + 5, 2, 2, ICONC)
    elseif g == "X" then
        box(x + 3, y, 8, t, ICONC); box(x + 3, y + 11, 8, t, ICONC); box(x + 3, y, t, 12, ICONC)
        box(x, y + 5, 8, t, ICONC); box(x + 6, y + 3, 2, 6, ICONC)
    end
end

-- The vanilla rail's own item widget injects its icon texture at runtime (kismet
-- PgosNaviBarItem_BP: SetBrushFromTextureDynamic on a 40x40 SizeBox), so no CDO dump carried the
-- paths -- but the extracted asset registry does. Real game texture when it loads, pictogram
-- otherwise.
local ICON_TEX = {
    ["M"] = "/Game/UI/Textures/Icon_MM_Guide.Icon_MM_Guide",
    ["N"] = "/Game/UI/Textures/Icon_MM_News.Icon_MM_News",
    ["F"] = "/Game/ProMainMenu/Textures/Icons/T_Friends_64x64.T_Friends_64x64",
    ["S"] = "/Game/UI/Textures/Icon_MM_Settings.Icon_MM_Settings",
    ["X"] = "/Game/UI/Textures/Icon_MM_Exit.Icon_MM_Exit",
}
local function icon(y, g)
    local name = ICON_TEX[g]
    if not name then return false end
    local ok, t = pcall(StaticFindObject, name)
    if not (ok and t) then return false end
    local ok2, img = pcall(function()
        local wbl = StaticFindObject("/Script/UMG.Default__WidgetBlueprintLibrary")
        return wbl:Create(pcSeen, StaticFindObject("/Script/UMG.Image"), pcSeen)
    end)
    if not (ok2 and img) then return false end
    -- only claim the slot if the brush actually took; otherwise the pictogram fallback draws
    local ok3 = pcall(function() img:SetBrushFromTexture(t) end)
    if not ok3 then return false end
    UI.place(root, img, (RAIL_W - 28) / 2, y, 28, 28)
    return true
end

local function rail(vh)
    -- the vanilla bar runs from y=0, OVER the top-menu band: its column measures (7,7,7) inside the
    -- band while the band right of the rail measures (8-10). The avatar sits on top of the bar.
    local top = 0
    local pitch = vh * 0.043
    local cx = (RAIL_W - 12) / 2
    -- near-black translucent: pixel-measured vanilla bar is ~(7,7,7) on screen with faint scene
    -- bleed (~0.9 alpha), i.e. ~0.002 linear, NOT the 0.055 that renders as mid-gray
    box(0, top, RAIL_W, vh - top, { R = 0.002, G = 0.002, B = 0.002, A = 0.88 })
    pic(cx, vh * 0.006, "A")
    for i, g in ipairs(RAIL_ICONS) do
        local y = vh * 0.07 + (i - 1) * pitch
        if not icon(y, g) then pic(cx, y, g) end
    end
    -- cog + exit at the bottom, like the reference
    local y = vh - 68
    if not icon(y, "S") then pic(cx, y, "S") end
    if not icon(y + 32, "X") then pic(cx, y + 32, "X") end
end

-- The friends page, beside the strip (vanilla: the page opens to the right of the icon bar).
local function panel(d, vh)
    local px = RAIL_W
    box(px, 0, PANEL_W, vh, INK)
    local head = "FRIEND PAGE  LAST FRIENDS"
    if d.you then head = ("FRIEND PAGE  ·  YOU: %s · %s"):format(d.you.name, d.you.status) end
    text(head, 10, DIM, px + 8, 8)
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
    -- mail section: the backend's notification store, newest first
    y = y + 12
    box(px, y - 6, PANEL_W - 20, 1, { R = 0.10, G = 0.10, B = 0.12, A = 1 })
    text("MAIL", 10, DIM, px + 14, y)
    y = y + 20
    if d.mail and #d.mail > 0 then
        for _, m in ipairs(d.mail) do
            text(m, 12, BRIGHT, px + 34, y, PANEL_W - 60)
            y = y + 26
        end
    else
        text("no mail", 10, DIM, px + 34, y, PANEL_W - 60)
    end
    -- news section: the backend's announcement setting (console), top to bottom
    y = y + 12
    box(px, y - 6, PANEL_W - 20, 1, { R = 0.10, G = 0.10, B = 0.12, A = 1 })
    text("NEWS", 10, DIM, px + 14, y)
    y = y + 20
    if d.news and #d.news > 0 then
        for _, n in ipairs(d.news) do
            text(n, 12, BRIGHT, px + 34, y, PANEL_W - 60)
            y = y + 26
        end
    else
        text("no news", 10, DIM, px + 34, y, PANEL_W - 60)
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