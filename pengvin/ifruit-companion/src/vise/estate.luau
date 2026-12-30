-- Only the in-phone glass has a handset coordinate system. The desktop
-- overlay, splash, dialogs and game actions retain the mod's own controls.
local handset = {}
do
    local ok, remote, layout = pcall(function()
        local sdk = require("ifruit_phone")
        return sdk.bind("grand-land-lord", {poll_receipts=true, swipe_pages=true, swipe_rows=true}), sdk.layout()
    end)
    if ok then handset.remote, handset.layout = remote, layout end
end
function handset.close()
    handset.page = nil
    if handset.remote then handset.remote.close() end
end
local function glassReady()
    return App.is_open and App.screen == "glass" and Glass.attached and not Glass.closing
        and Glass.id and Glass.entity and App.splash <= now and toast.till <= now
end
local function identity(rows)
    local ids = {App.view, App.tab, App.filter, App.row, App.col, math.round(App.scroll),
        if current then current.id else ""}
    for _, row in ipairs(rows) do
        for _, item in ipairs(row) do table.insert(ids, item.id) end
    end
    return table.concat(ids, ":")
end
-- Mirror viceestate_strony's clipped card rectangles and localized chip
-- widths. The host verifies that the matching renderer libraries are staged.
function handset.paint()
    if not handset.remote then return end
    if not glassReady() or App.anim < 1 then handset.close() return end
    local rows = build_rows()
    local layout = handset.layout
    layout.begin(P.W, P.H)
    if App.view == "list" then
        local w = P.W / #TABS
        for i = 1, #TABS do layout.add((i-1)*w, 1090, w, 116, "tab_right", i) end
        if App.tab == 1 then
            local x = 36
            for i = math.max(1, App.filter - 2), #FILTERS do
                local width = P.width(T(FILTERS[i][1]), "s") + 36
                layout.add(x, 150, math.min(width, P.W-x), 52, "right", i)
                x += width + 10
            end
        end
        if App.tab < 4 then
            local feed = App.tab == 1
            local top = if feed then 244 elseif App.tab == 2 then 166 else 312
            local height = if feed then 372 else 136
            local step = if feed then 394 else 152
            local clip = if feed then 226 else top-14
            for i, row in ipairs(rows) do
                if row[1].home then
                    local y = top + (i-1)*step - App.scroll
                    local first = math.max(clip, y)
                    local last = math.min(1090, y+height)
                    layout.add(36, first, 618, last-first, "accept", i)
                end
            end
        end
    elseif App.view == "detail" or App.view == "works" or App.view == "plan" then
        layout.add(34, 78, 64, 64, "back")
        if App.view == "detail" then
            local width = 618/#rows[1]
            for i, item in ipairs(rows[1]) do
                if item.id == "plan" or item.id == "works" then
                    layout.add(36+(i-1)*width, 650, width, 132, "accept", i)
                end
            end
        end
    end
    handset.painted = vise.time.clock()
    handset.page = identity(rows)
    handset.entity, handset.target = Glass.entity, Glass.id
end
function handset.update(rows)
    local remote = handset.remote
    if not remote then return end
    -- UI Kit skips extra draws within the same game frame. Keep the
    -- displayed geometry across those ticks, but expire an actual stall.
    if not handset.page or vise.time.clock() - handset.painted > 0.45 or not glassReady()
        or Glass.id ~= handset.target or Glass.entity ~= handset.entity
        or Glass.handset() ~= Glass.entity or handset.page ~= identity(rows) then
        handset.close()
        return
    end
    local screen = Glass.screen_of(Glass.entity)
    if screen ~= Glass.id and (Glass.confirmed or screen ~= Glass.original) then
        handset.close()
        return
    end
    for _, key in {"up","down","left","right","tab_left","tab_right","accept","back","alt"} do
        if Input.pressed(key) or Input.held(key) then handset.close() return end
    end
    local a, ack = remote.poll(Glass.id, handset.page, App.view == "confirm")
    if not a then return end
    local kind, index = a.kind, nil
    if kind == "tap" then
        if a.held_ms then return end
        kind, index = handset.layout.hit(a.x, a.y)
    end
    if kind == "back" then
        ack("back")
        handset.close()
        if App.view == "list" then return false end
        if App.view == "detail" then show("list") else App.back() end
        return true
    end
    if App.view == "list" and (kind == "tab_right" or kind == "tab_left") then
        set_tab(index or App.tab + (if kind == "tab_right" then 1 else -1))
    elseif App.view == "list" and App.tab == 1 and (kind == "right" or kind == "left") then
        App.filter = index or (App.filter - 1 + (if kind == "right" then 1 else -1)) % #FILTERS + 1
        App.row, App.scroll = 1, 0
    elseif App.view == "list" and App.tab < 4 and #rows > 0
        and (kind == "scroll" or kind == "up" or kind == "down") then
        local by = if kind == "scroll" then a.rows elseif kind == "down" then 1 else -1
        local dest = math.clamp(App.row + by, 1, #rows)
        if dest == App.row then return end
        App.row = dest
    elseif kind == "accept" and App.view == "list" then
        local i = index or App.row
        local item = rows[i] and rows[i][1]
        if not item or not item.home then return end
        App.row = i
        item.fn()
    elseif kind == "accept" and App.view == "detail" and index then
        local item = rows[1][index]
        if not item or (item.id ~= "plan" and item.id ~= "works") then return end
        App.row, App.col = 1, index
        item.fn()
    else
        return
    end
    if kind == "scroll" then remote.scrolled() else ack() end
    handset.close()
    return true
end
