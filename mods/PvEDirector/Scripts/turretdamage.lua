-- Full ship turret damage: impact + explosion.
-- Offline, the game's shells land only the ExplosionDamage half of their damage on a ship: the HitDamage (impact) half never
-- arrives, so every turret did a fraction of its listed damage (measured 2026-11-21: Singular 45 of 65, Dual25mm 50 of 70, 75mm
-- 120 of 170, Triple 90 of 155, Howitzer 125 of 225, Flak 70 of 85, Rocket Artillery 70 of 85, Dual Rocket 85 of 235, Torpedo 300
-- of 600, the same at 20 m and 55 m; GameplayStatics:ApplyDamage straight on a hull works, so the hull side is fine).
-- The fix is on the turret's ProjectileConfig.ExplosionDamage, which is what lands: it is set to impact + explosion on each
-- turret class's defaults (so every turret made afterwards has it, the mod's fitted ones included) and on the turrets already on
-- your ship. Checked in game: fresh turrets landed exactly 65, 170 and 600 afterwards, and the Nuclear launcher takes a hull
-- whole either way. Blast radius, fire rate and reload are untouched. CFG.FULL_DAMAGE = 0 leaves the game's numbers alone.
local M = {}
local log, valid

local CFG = { FULL_DAMAGE = 1 } -- 1 = on, 0 = off
M.CFG = CFG

local TP = "/Game/Blueprints/Ships_Extras/Turrets/"
-- turret class -> impact + explosion, from the game's own turret and shell assets (they match the wiki)
local TOTAL = {
    InGame_Turret_SingleTurret01 = 65, InGame_Turret_Dual25mm01 = 70, InGame_75mm_Turret01 = 170,
    InGame_Turret_TrippleTurret01 = 155, InGame_Turret_Howitzer01 = 225, InGame_Turret_FlakCannon01 = 85,
    InGame_Turret_RocketArtillery01 = 85, InGame_Turret_DualRocket01 = 235, InGame_Turret_TorpedoLauncher = 600,
    InGame_Turret_NuclearLauncher = 3100,
}
M.TOTAL = TOTAL

local st = { done = {}, req = nil, tries = 0, nextAt = 0, nextShip = 0, nextCdo = 0 }

function M.init(ctx) log, valid = ctx.log, ctx.valid end
function M.reset() st.nextShip = 0 end -- (the class defaults last as long as the game does; a new raid's ship is looked at again)

local function findClass(name)
    local c = StaticFindObject(TP .. name .. "." .. name .. "_C")
    return (c and c:IsValid()) and c or nil
end

-- An instance (a turret the mod fits, or one on your ship): sets its own copy.
function M.fit(turret, className)
    if CFG.FULL_DAMAGE == 0 then return end
    local total = TOTAL[className]
    if not total then return end
    pcall(function() turret.ProjectileConfig.ExplosionDamage = total end)
end

-- Every tick from the rivals update (space raids); does its own throttling. ship: your ship (may be nil); others: the
-- rivals' ships (may be nil).
function M.update(ship, others)
    if CFG.FULL_DAMAGE == 0 then return end
    local now = os.clock()
    if now < st.nextAt then return end
    st.nextAt = now + 1
    local pending = 0
    for name in pairs(TOTAL) do if not st.done[name] then pending = pending + 1 end end
    if pending > 0 and st.tries < 6 then
        if not st.req then
            -- classes nothing has used yet are loaded on request and are there a few seconds later
            st.req = now
            for name in pairs(TOTAL) do
                if not st.done[name] and not findClass(name) then pcall(LoadAsset, TP .. name .. "." .. name) end
            end
        elseif now - st.req >= 3 then
            st.req = nil
            st.tries = st.tries + 1
            for name, total in pairs(TOTAL) do
                if not st.done[name] then
                    local cls = findClass(name)
                    if cls then
                        local ok = pcall(function() cls:GetCDO().ProjectileConfig.ExplosionDamage = total end)
                        if ok then st.done[name] = true end
                    end
                end
            end
            local n = 0
            for _ in pairs(st.done) do n = n + 1 end
            if log then log(("full turret damage: %d of %d turret kinds set (try %d)"):format(n, 10, st.tries)) end
        end
    end
    -- The game unloads a turret class nothing is using and loads it again fresh later, which puts its default back. A
    -- class that's loaded again has a turret using it, so the classes are taken from the turrets on the ships (yours and
    -- the rivals', every 5 s) and their defaults checked there. Looking classes up by name instead (StaticFindObject)
    -- searched every object for one that wasn't loaded: ~28 ms, a hitch every 5 s for the whole raid (frame log,
    -- 2026-12-05, #336; ~140 ms before #521 cut it to one lookup per pass).
    if now >= st.nextShip then
        st.nextShip = now + 5
        st.cls = st.cls or {}
        local ships = { ship }
        for _, s in ipairs(others or {}) do ships[#ships + 1] = s end
        for i, s in ipairs(ships) do
            if valid(s) then
                pcall(function()
                    s.SpawnedTurretArray:ForEach(function(_, e)
                        local t = e:get()
                        if not valid(t) then return end
                        local cls = t:GetClass()
                        local name = cls:GetFName():ToString():gsub("_C$", "")
                        local total = TOTAL[name]
                        if not total then return end
                        if st.cls[name] ~= cls then
                            st.cls[name] = cls
                            pcall(function()
                                local cdo = cls:GetCDO()
                                if cdo.ProjectileConfig.ExplosionDamage ~= total then
                                    cdo.ProjectileConfig.ExplosionDamage = total
                                    if log then log("full turret damage: " .. name .. " class set again after a reload") end
                                end
                            end)
                        end
                        if t.ProjectileConfig.ExplosionDamage ~= total then
                            t.ProjectileConfig.ExplosionDamage = total
                            if log and i == 1 then log("full turret damage: your ship's " .. name .. " set to " .. total) end
                        end
                    end)
                end)
            end
        end
    end
end

return M
