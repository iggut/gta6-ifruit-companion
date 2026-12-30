local touch = { version = 0 }
do
    local ok, remote, layout = pcall(function()
        local sdk = require("ifruit_phone")
        return sdk.bind("flatbed-bros", {poll_receipts=true, swipe_rows=true, swipe_pages=true}), sdk.layout()
    end)
    if ok then touch.remote, touch.layout = remote, layout end
end
function touch.close()
    touch.page = nil
    if touch.remote then touch.remote.close() end
end
function touch.begin()
    if touch.remote then touch.layout.begin(W, H) end
end
function touch.header(p)
    if not touch.remote then return end
    if #stack > 1 then
        touch.layout.add(0, 0, 66, 104, "back")
    elseif p.name == "cars" or p.name == "garages" then
        touch.layout.add(8, 118, 329, 60, "tab_left")
        touch.layout.add(353, 118, 329, 60, "tab_right")
    end
end
-- The depot replaces its decoded state once a second. Only the top-level
-- game clock is unused by this version of the app. Compare the data once
-- per new snapshot so even identically named vehicles retain distinct IDs.
local function equalData(a, b, root)
    if a == b then return true end
    if type(a) ~= "table" or type(b) ~= "table" then return false end
    for k, value in a do
        if not (root and k == "clock") and not equalData(value, b[k], false) then return false end
    end
    for k in b do
        if not (root and k == "clock") and a[k] == nil then return false end
    end
    return true
end
-- Reuse only the completed draw's geometry. Replies replace state and
-- page data independently, even if the same row is still highlighted.
function touch.matches(p)
    if touch.page ~= p or not equalData(touch.state, state, true) then return false end
    touch.state = state
    return touch.why == why
        and touch.routes == p.routes and touch.offers == p.offers
        and touch.selected == p.selected and touch.scroll == p.scroll
        and touch.ad == p.ad and touch.rival == state.rival
end
function touch.capture(p)
    if not touch.remote or touch.matches(p) then return end
    touch.version += 1
    touch.page, touch.state, touch.why = p, state, why
    touch.routes, touch.offers = p.routes, p.offers
    touch.selected, touch.scroll = p.selected, p.scroll
    touch.ad, touch.rival = p.ad, state.rival
end
