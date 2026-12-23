-- pgosdrive.lua: diagnostic for the exe-side trigger (t8d). The API dump (pgosapi.lua) proved the
-- game registers one UClass per PGOS endpoint and resolves their CDOs at runtime. This probe:
--   1. finds the LIVE PgosSDKBp subsystem / PgosClientAPI instances (FindAllOf),
--   2. logs any online-status-ish properties it exposes (EClientOnlineStatus lives here),
--   3. drives the game's OWN PgosClientAPIGetGmeTicket op object (NewObject against the live
--      subsystem) and pcall-calls whatever start/execute function the class exposes, so the game's
--      native chain issues /auth/get_gme_ticket against our stand-in.
-- If the wire then shows the ticket RPC + ws/region follow-on, the missing piece is the exe-side
-- trigger and the fix belongs in our native layer (option 1), not the wire shape.
-- Writes bridge/pgos_drive.txt. Gated by bridge/pgos_drive_on.
local PROJECT = require("pveproject")
local flag = io.open(PROJECT .. "bridge/pgos_drive_on", "r")
if not flag then return end
flag:close()

local OUT = PROJECT .. "bridge/pgos_drive.txt"
local function w(line) local fh = io.open(OUT, "a") if fh then fh:write(line, "\n") fh:close() end end
local function dump(v)
    if v == nil then return "nil" end
    local ok, s = pcall(function() return v:GetFullName() end)
    if ok and s then return s end
    return tostring(v)
end
local function try(label, fn)
    local ok, res = pcall(fn)
    w(("  %s ok=%s -> %s"):format(label, tostring(ok), ok and dump(res) or tostring(res)))
    return ok, res
end

local scanOnce
local ticks = 0
-- run17: the RegisterHook on MM_CoreMissions:ReceiveTick never fired in the
-- lobby, so scanOnce never ran and the file never appeared. Scan on our own
-- ticks instead; the hook is now a best-effort extra trigger.
LoopAsync(1000, function()
    if ticks == 8 then
        pcall(RegisterHook, "/Game/Blueprints/MainMenu/MM_CoreMissions.MM_CoreMissions_C:ReceiveTick", scanOnce)
    end
    ticks = ticks + 1
    if ticks > 8 and not scanned then pcall(scanOnce) end
    return false
end)

local scanned = false
scanOnce = function()
    if scanned then return end
    scanned = true
    w("== pgosdrive @" .. os.date("!%Y-%m-%d %H:%M:%S"))

    -- 1. live instances (multiple class names: the 0-count verdict may be a name miss, not absence)
    local subs = {}
    for _, cname in ipairs({ "PgosSDKBp", "PgosSDKBp_C", "PgosSubsystem", "PgosOverlaySubsystem",
                             "PgosMailSubsystem", "PgosSettingsSubsystem", "PgosClientAPI" }) do
        local okF, list = pcall(FindAllOf, cname)
        local n = (okF and list) and #list or 0
        w(("FindAllOf(%s) = %d"):format(cname, n))
        for _, o in ipairs((okF and list) or {}) do subs[#subs + 1] = o end
    end
    w(("merged live instances: %d"):format(#subs))
    local live
    for _, o in ipairs(subs) do
        if pcall(function() return o:IsValid() end) and o:IsValid() then live = o break end
    end
    if not live then w("  no live PgosSDKBp; falling back to CDO") live = StaticFindObject("/Script/PgosSDKBp.Default__PgosSDKBp") end
    if live then w("  live: " .. dump(live)) end

    -- 2. online-status properties (names guessed; the dump tells us which stick)
    if live then
        for _, prop in ipairs({ "OnlineStatus", "ClientOnlineStatus", "eOnlineStatus", "EClientOnlineStatus", "bLoggedIn", "Status" }) do
            try("prop " .. prop, function() return live:GetInt(prop) end)
        end
    end

    -- 3. drive the game's own GetGmeTicket op
    local apiLive = FindAllOf("PgosClientAPI") or {}
    w(("PgosClientAPI live instances: %d"):format(#apiLive))
    local cdo = StaticFindObject("/Script/PgosSDKBp.Default__PgosClientAPIGetGmeTicket")
    if not cdo then w("  no GetGmeTicket CDO") return end
    local uclass = cdo:GetClass()
    w("  uclass: " .. dump(uclass))

    -- what functions does the class expose?
    local fns = {}
    try("GetFunctions", function()
        fns = uclass:GetFunctions()
        local names = {}
        for i = 1, math.min(#fns, 40) do names[#names + 1] = dump(fns[i]) end
        return table.concat(names, ",")
    end)

    -- spawn the op against the live subsystem and call its first plausible start fn
    if live and #fns > 0 then
        local op, operr = pcall(function() return NewObject(uclass, live) end)
        if op and op:IsValid() then
            w("  op spawned: " .. dump(op))
            for _, fn in ipairs(fns) do
                local n = dump(fn)
                if n:find("Start") or n:find("Execute") or n:find("Call") or n:find("Process") then
                    try("op:" .. n, function() return fn(op, nil) end)
                end
            end
        else
            w("  op spawn failed: " .. tostring(operr))
        end
    end

    -- 4. exec shotgun on the live subsystems (run59 proved they exist; find which execs stick,
    -- and fire the login/ticket ones so the wire shows whatever hop they trigger)
    for _, o in ipairs(subs) do
        local okO, valid = pcall(function() return o:IsValid() end)
        if okO and valid then
            local cn = "?"
            pcall(function() cn = o:GetClass():GetName() end)
            local stuck = {}
            for _, fn in ipairs({ "GetGmeTicket", "AutoLogin", "LoginPGOS", "Start",
                                  "StartPersistentConn", "GetMyGroupList", "GetFriendList",
                                  "DescribeMatchmaking", "GetCurrentMatchmakings", "GetMyPresence" }) do
                local okC = pcall(function() o[fn](o) end)
                if okC then stuck[#stuck + 1] = fn end
            end
            w(("  %s execs stick: %s"):format(cn, table.concat(stuck, ",")))
        end
    end

    -- 5. the exec shotgun missed because the ticket exec lives on the real PgosClientAPI class,
    -- not the subsystems (PgosClientAPIGetGmeTicket is just its BP async-proxy class). Spawn the
    -- API object itself against the game instance and call the execs on IT. (run61's §5 died
    -- silently: a bare FindFirstOf threw inside scanOnce and the pcall in LoopAsync swallowed it,
    -- so nothing after this line -- "== done" included -- ever got written.)
    local okG, giOrErr = pcall(FindFirstOf, "SIGIS_ExampleGameInstance_C")
    local gi = okG and giOrErr or nil
    if not okG then w("  §5 FindFirstOf threw: " .. tostring(giOrErr)) end
    for _, cname in ipairs({ "/Script/PgosSDKBp.PgosClientAPI_C", "/Script/PgosSDKBp.PgosClientAPI" }) do
        local okC, ac = pcall(function() return StaticFindObject(cname) end)
        if okC and ac then
            w("  api class found: " .. cname)
            local outer = (gi and gi:IsValid()) and gi or live
            local okN, op = pcall(function() return NewObject(ac, outer) end)
            if okN and op and op:IsValid() then
                w("  PgosClientAPI spawned: " .. dump(op))
                for _, fn in ipairs({ "GetGmeTicket", "Login", "AutoLogin", "Start" }) do
                    local okF = pcall(function() return op[fn](op) end)
                    w(("    %s stick=%s"):format(fn, tostring(okF)))
                end
            else
                w("  PgosClientAPI spawn failed: " .. tostring(op))
            end
        end
    end
    w("== done")
end