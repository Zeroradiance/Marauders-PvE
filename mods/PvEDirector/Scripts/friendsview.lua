-- The side bar's friends list. The game shows its list only once it has been told the Steam friends
-- (SetSteamInfos), and its own lookup (the view's StartGetFriends) is called from nowhere we found, so it sat on
-- "Loading...". There are no Steam friends offline: hand it that empty list.
local M = {}
local all, valid
local at = -1

function M.init(allOf, isValid) all, valid = allOf, isValid end

function M.tick()
    if os.clock() - at < 0.5 then return end
    at = os.clock()
    for _, view in ipairs(all("PgosFriendsPanelFriendsView")) do
        -- page 1 of the switcher is the loading page
        if valid(view) and view.PageSwitcher:GetActiveWidgetIndex() == 1 then view:SetSteamInfos({}) end
    end
end

return M
