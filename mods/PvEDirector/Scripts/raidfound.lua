-- Loot found in a raid survives a crash (#663). The stand-in already
-- gives back the gear you brought in when a raid ends without an extraction or death (#49), but anything picked up
-- in the raid was lost. Every EVERY seconds this writes the rows of items you carry that weren't there at the first
-- snapshot to <backend>/raid_found.txt (tmp + rename). Extraction or death removes the file (the game's own end
-- handles the loot); after a crash the stand-in puts those rows in the gift box. Stacks/condition are not kept: a
-- gift is the row's default. Uses raidsummary's snapshot (property reads only). NOT tested in game.
local M = {}
local EVERY, FIRST_AFTER = 30, 5
local FILE = require("pvebackend") .. "raid_found.txt"
local cur, base, startedAt, nextAt, done

local function write(rows)
    local tmp = FILE .. ".tmp"
    local f = io.open(tmp, "w")
    if not f then return end
    f:write(table.concat(rows, "\n"))
    f:close()
    os.remove(FILE)
    os.rename(tmp, FILE)
end

-- Each raid frame (from raidsummary.frame): raid is the per-raid table, ended = extracted or died.
function M.frame(raid, pc, snapshot, valid, ended)
    local now = os.clock()
    if raid ~= cur then cur, base, startedAt, nextAt, done = raid, nil, now, now + FIRST_AFTER, false end
    if done then return end
    if ended then
        done = true
        os.remove(FILE)
        return
    end
    if now < nextAt or not valid(pc) then return end
    nextAt = now + EVERY
    local s = snapshot(pc)
    if not s then return end
    if not base then base = s return end
    local rows = {}
    for guid, e in pairs(s) do
        if not base[guid] and e.row:match("^[%w_]+$") then rows[#rows + 1] = e.row end
    end
    table.sort(rows)
    write(rows)
end

return M
