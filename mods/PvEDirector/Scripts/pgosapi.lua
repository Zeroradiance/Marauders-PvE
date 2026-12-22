-- pgosapi.lua: diagnostic for the game's own PGOS API surface (t8a).
-- With bridge/pgos_api_dump_on present, ~12 s after the mod loads (menu up), dump every loaded class whose
-- name mentions Pgos and probe the handshake/social UFunction paths under /Script/PgosSDKBp, so the mod can
-- later call the game's OWN APIs (like the StartGetFriends hook in main.lua) and let pgos_client.dll run its
-- natural HTTP chains against our backend. Writes bridge/pgos_api_dump.txt.
local PROJECT = require("pveproject")
local flag = io.open(PROJECT .. "bridge/pgos_api_dump_on", "r")
if not flag then return end
flag:close()

local OUT = PROJECT .. "bridge/pgos_api_dump.txt"
local function w(line) local fh = io.open(OUT, "a") if fh then fh:write(line, "\n") fh:close() end end

-- function names as the exe registers them (UPgosClientAPI* with the U prefix, per the decomp thunks) and a
-- few unprefixed variants; class names are guesses until the enumeration says otherwise
local FUNCS = {
    "UPgosClientAPILoginPGOS", "UPgosClientAPIAutoLogin", "UPgosClientAPIGetGmeTicket",
    "UPgosClientAPIGetFriendList", "UPgosClientAPIGetGroupInvitations", "UPgosClientAPIDescribeMatchmaking",
    "UPgosClientAPIGetCurrentMatchmakings", "UPgosClientAPIGetMyPresence", "UPgosClientAPIGetMyGroupList",
    "UPgosClientAPIGetReceivedFriendRequests", "LoginPGOS", "GetFriendList", "DescribeMatchmaking",
}
local CLASSES = { "PgosSDKBp", "UPgosSDKBp", "PgosClientAPI", "UPgosClientAPI", "PgosWeaver", "UPgosWeaver" }
-- the per-API async-operation UCLASSes (exe registers one UClass per endpoint, slice31): probe which
-- CDOs resolve so the mod can later drive the game's own API objects
local API_CLASSES = {
    "PgosClientAPIGetFriendList", "PgosClientAPIGetReceivedFriendRequests",
    "PgosClientAPIGetGroupInvitations", "PgosClientAPIGetMyGroupList", "PgosClientAPIGetMyPresence",
    "PgosClientAPIDescribeMatchmaking", "PgosClientAPIGetCurrentMatchmakings",
    "PgosClientAPILoginPGOS", "PgosClientAPIAutoLogin", "PgosClientAPIGetGmeTicket",
}

local scanOnce
local ticks = 0
LoopAsync(1000, function()
    if ticks >= 12 then
        -- run the scan on the game thread, not this one (the loop thread must not walk the object array)
        if scanOnce then
            pcall(RegisterHook, "/Game/Blueprints/MainMenu/MM_CoreMissions.MM_CoreMissions_C:ReceiveTick", scanOnce)
        end
        return true
    end
    ticks = ticks + 1
    return false
end)

local scanned = false
scanOnce = function()
    if scanned then return end
    scanned = true
    w("== pgosapi scan @" .. os.date("!%Y-%m-%d %H:%M:%S"))
    for _, ty in ipairs({ "UClass", "Class", "ScriptClass" }) do
        local ok, t = pcall(FindAllOf, ty)
        w(("FindAllOf(%s) ok=%s n=%s"):format(ty, tostring(ok), (ok and t and #t) or -1))
        if ok and t and #t > 0 then
            local n = 0
            for _, c in ipairs(t) do
                local name = pcall(function() return c:GetFName():ToString() end) and c:GetFName():ToString() or "?"
                if name:lower():find("pgos", 1, true) then
                    n = n + 1
                    local full = pcall(function() return c:GetFullName() end) and c:GetFullName() or "?"
                    w("CLASS " .. full)
                end
            end
            w("pgos classes under " .. ty .. ": " .. n)
            if n > 0 then break end
        end
    end
    for _, cls in ipairs(CLASSES) do
        local ok, o = pcall(StaticFindObject, "/Script/PgosSDKBp.Default__" .. cls)
        if ok and o and o:IsValid() then w("CDO /Script/PgosSDKBp.Default__" .. cls) end
        for _, fn in ipairs(FUNCS) do
            local path = "/Script/PgosSDKBp." .. cls .. ":" .. fn
            local okf, of = pcall(StaticFindObject, path)
            if okf and of and of:IsValid() then w("FUNC " .. path) end
        end
    end
    for _, cls in ipairs(API_CLASSES) do
        local ok, o = pcall(StaticFindObject, "/Script/PgosSDKBp.Default__" .. cls)
        if ok and o and o:IsValid() then
            w("APICLASS /Script/PgosSDKBp.Default__" .. cls)
        end
    end
    w("== done")
end