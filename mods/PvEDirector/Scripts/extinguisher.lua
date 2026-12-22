-- The fire extinguisher mends a ship's hull at the guide's rate, on any ship you are aboard: yours, one you took, one you boarded.
--
-- Measured 2026-11-18 on a test install: the extinguisher (Base_FireExtinguisher_C, a RaidWeapon_Tool) repairs through native code,
-- about 1 hull point every 0.1 s on a 700 hull while it is sprayed at the engine, so a full bottle (50 shots at 500 a minute, about 6 s)
-- gave about 60, 8 to 9 percent. The community guides (TechRaptor's Marauders ships guide) say one extinguisher repairs about 25 percent of a
-- Rustbucket's health (575 hull, so about 144 points), and give no figure for other ships, so the rate here is points a second whatever the
-- hull: HULL_PER_SECOND = 144 / 6 = 24, which is also how the native repair works (points, not a share).
-- Offline the native repair lands only on a ship the game itself paired; on a ship you took from a rival it never rose at all (reported
-- 2026-11-25). No RaidWeapon hook sees the extinguisher, and its BurstCounter stays 0 while it sprays, so the spray is read from its
-- charge: blowtorch.lua's tool charge stretch (#438) sees the item's StackAmount drop and notes when (Blowtorch.spentAt).
--
-- So while you spray (the charge dropped within SPRAY_FOR) with the engine's repair area (ShipEngineRepairInteractArea, the one the torch
-- uses) near your aim, or with the hull rising anyway (the native repair, whose aim is the game's), each look tops the hull up to
-- HULL_PER_SECOND times the time since the last look. A native rise counts toward it, so it is never twice the rate. The hull and the
-- interior's own change event (the gauge, the lights, the smoke: rivals.lua hullDamageFx puts the fires out as the hull rises) are
-- told the way blowtorch.lua tells them.
-- Life support is the torch's job: a ship shot to 0 hull has its pipe broken, and the torch mends it.
local P = {}
local X -- log, valid, lib, rivals, spentAt
local raid

local HULL_PER_SECOND = 24 -- hull points a second of spray on any ship: 25% of the Rustbucket's 575 (the guides) over a 6 s bottle
local LOOK = 0.1 -- seconds between looks
local RANGE = 300 -- cm in front of you the engine's repair area can be sprayed
local REACH = 80 -- cm of your aim line it is looked for within (a part is bigger than a spray)
local SPRAY_FOR = 0.2 -- seconds after the charge last dropped that you count as spraying (a shot is about 0.12 s apart; the charge is read every frame now, so a short tail holds a bottle to its 144 points)
local STEP_MAX_SHARE = 0.02 -- of the hull: a rise bigger than a look of spray is somebody else's doing and is left alone

function P.init(ctx) X = ctx end
function P.setRaid(r) raid = r end

local function nameOf(o)
    local n = "?"
    pcall(function() n = o:GetFName():ToString() end)
    return n
end

-- Where the extinguisher is sprayed to mend the hull, kept for as long as you stay aboard the same interior: the engine's repair
-- area where the interior has one. The substitute interiors (an Interceptor's is the Default Scout one) have none (2026-12-09:
-- nothing healed there), so it is the engine block itself, SkeletalMesh_Engine, which every interior has (the game's own
-- SetEngineAnimationBasedOnHealth drives it), and the life support pipe that sits in the engine room (confirmed healing, same day).
-- The helm gun and turret parts are not spots: spraying the helm does not mend the hull.
local function repairSpots(s, inside)
    local key = tostring(inside:GetAddress())
    if s.areaOf ~= key or (s.spots and s.spots[1] and not X.valid(s.spots[1])) then
        s.areaOf, s.spots = key, {}
        pcall(function()
            local all = inside:K2_GetComponentsByClass(X.lib("/Script/Engine.SceneComponent"))
            local mesh
            for i = 1, #all do
                local c = all[i]:get()
                if X.valid(c) then
                    local n = nameOf(c)
                    if n == "ShipEngineRepairInteractArea" then s.spots = { c } return end
                    if n == "SkeletalMesh_Engine" then mesh = c end
                end
            end
            if mesh then s.spots[1] = mesh end
            local parts = inside:K2_GetComponentsByClass(X.lib("/Script/RaidGame.RaidUseableFrigatePartComponent"))
            for i = 1, #parts do
                local c = parts[i]:get()
                if X.valid(c) and nameOf(c):find("LifeSupport", 1, true) then s.spots[#s.spots + 1] = c end
            end
        end)
    end
    return s.spots
end

-- True when the engine's area is within REACH of the line you aim along, RANGE out.
local function aimedAtEngine(pc, area)
    local cam = pc.PlayerCameraManager
    local loc, rot = cam:GetCameraLocation(), cam:GetCameraRotation()
    local p, y = math.rad(rot.Pitch), math.rad(rot.Yaw)
    local dx, dy, dz = math.cos(p) * math.cos(y), math.cos(p) * math.sin(y), math.sin(p)
    local c = area:K2_GetComponentLocation()
    local rx, ry, rz = c.X - loc.X, c.Y - loc.Y, c.Z - loc.Z
    local t = math.max(0, math.min(RANGE, rx * dx + ry * dy + rz * dz))
    local ex, ey, ez = rx - dx * t, ry - dy * t, rz - dz * t
    return math.sqrt(ex * ex + ey * ey + ez * ez) <= REACH
end

function P.frame(pc)
    if not raid then return end
    local now = os.clock()
    local s = raid.ext
    if not s then
        s = { nextAt = 0 }
        raid.ext = s
    end
    if now < s.nextAt then return end
    s.nextAt = now + LOOK
    local pawn = pc.Pawn
    if not X.valid(pawn) then s.last = nil return end
    local gun = pawn.CurrentWeapon
    if not X.valid(gun) or not gun:GetClass():GetFName():ToString():find("FireExtinguisher", 1, true) then
        s.last = nil
        return
    end
    local R = X.rivals()
    if not R then return end
    local ship, inside, maxHull = R.aboardShip()
    if not (X.valid(ship) and type(maxHull) == "number" and maxHull > 0) then s.last = nil return end
    local hull = ship.MainHullHealth
    if type(hull) ~= "number" then s.last = nil return end
    local addr = ship:GetAddress()
    if s.addr ~= addr or s.last == nil then
        s.addr, s.last, s.lastAt = addr, hull, now
        return
    end
    local dt = math.min(now - (s.lastAt or now), 0.25)
    s.lastAt = now
    local rise = hull - s.last
    if rise > maxHull * STEP_MAX_SHARE then
        s.last = hull -- somebody else's doing (a take over heal): left alone
        return
    end
    local spentAt = X.spentAt and X.spentAt()
    local spraying = spentAt ~= nil and now - spentAt <= SPRAY_FOR
    if spraying and hull < maxHull then
        local spots = X.valid(inside) and repairSpots(s, inside) or nil
        local native = rise > 0
        local aimed = false
        if not native and spots then
            for _, spot in ipairs(spots) do
                local okAim, at = pcall(aimedAtEngine, pc, spot)
                if okAim and at then aimed = true break end
            end
        end
        if native or aimed then
            local extra = HULL_PER_SECOND * dt - math.max(rise, 0)
            if extra > 0 then
                local to = math.min(maxHull, hull + extra)
                ship.MainHullHealth = to
                if X.valid(inside) then
                    -- The event takes the hull as a share, 0 to 1 (points showed 52,500% on the systems bar, 2026-12-09), in whole
                    -- percents so the display has no decimals.
                    pcall(function() inside:ShipHullHealthChangeEvent(math.floor(hull / maxHull * 100 + 0.5) / 100, math.floor(to / maxHull * 100 + 0.5) / 100) end)
                end
                if hull <= 0 and to > 0 then X.log("extinguisher: the hull is patched, it can fly again") end
                if to >= maxHull then X.log("extinguisher: the hull is back to full") end
                if not s.logged then
                    s.logged = true
                    X.log(("extinguisher: mending %s at %d hull a second (the game's own rise this look: %.1f%s)"):format(
                        nameOf(ship), HULL_PER_SECOND, math.max(rise, 0), native and "" or ", its repair did not land here"))
                end
                hull = to
            end
        end
    end
    s.last = hull
end

return P
