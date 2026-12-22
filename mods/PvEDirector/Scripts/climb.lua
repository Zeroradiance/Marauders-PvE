-- Climb height (#330, after SPT's Increase Climb Height): features.lua CLIMB_HEIGHT multiplies the local pawn's
-- CharacterMovement.MaxStepHeight (1 = unchanged, up to 2). At 1 nothing is touched.
-- ASSUMED, NOT tested in game: MaxStepHeight is the height the player walks up without jumping. The vault/climb itself is
-- native (RaidCharacter::NetMultiVault, OFFLINE_AUDIT.md) and its ledge height isn't a known Lua-writable property, so
-- this does not raise the vault/mantle height.
-- Plain property writes only: once per pawn and when the setting changes; the original is remembered and put back at 1.
local M = {}
local Features = require("features")

local pawnAddr, move, orig, applied -- the local pawn (address), its movement component, the game's value, our multiplier

-- pc: the local PlayerController; valid: main's valid()
function M.tick(pc, valid)
    local mult = math.max(1, math.min(2, tonumber(Features.CLIMB_HEIGHT) or 1))
    if not valid(pc) then return end
    local pawn = pc.Pawn
    if not valid(pawn) then pawnAddr, move, orig, applied = nil, nil, nil, nil return end
    local addr = pawn:GetAddress()
    if addr ~= pawnAddr then
        if mult == 1 then return end -- nothing to change on a fresh pawn
        local m
        pcall(function() m = pawn.CharacterMovement end)
        if not valid(m) then return end
        local h = m.MaxStepHeight
        if type(h) ~= "number" or h <= 0 then return end
        pawnAddr, move, orig, applied = addr, m, h, nil
    end
    if applied == mult or not valid(move) or not orig then return end
    move.MaxStepHeight = orig * mult
    applied = mult
end

return M
