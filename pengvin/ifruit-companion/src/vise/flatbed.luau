-- Bound just before the original menu dispatcher. No RPCs or synthetic keys.
function touch.dispatch(p, input)
    local remote = touch.remote
    if not remote then return false end
    local now = vise.time.clock()
    local stalled = touch.last and now - touch.last > 0.45
    touch.last = now
    -- The title can report the underlying HUD while the app owns the
    -- picture. The host checks the actual attached target on every event.
    if stalled or not rt.attached or not touch.matches(p)
        or lost_at or handset() ~= rt.entity or p.busy then
        touch.close()
        return false
    end
    local shown = screen_of(rt.entity)
    if shown ~= rt.id and (rt.confirmed or shown ~= rt.original) then
        touch.close()
        return false
    end
    for _, pressed in input do
        if pressed then touch.close() return false end
    end
    -- Includes bumpers and buttons that stayed down after the initial edge.
    for _, held in pad_prev do
        if held then touch.close() return false end
    end
    local heldKey = vise.input.is_key_down or vise.input.is_down
    if not heldKey then touch.close() return false end
    for _, code in {0x25,0x26,0x27,0x28,0x0D,0x08,0x1B} do
        if heldKey(code) then touch.close() return false end
    end

    -- Keep the previous challenge through a budgeted repaint. Never
    -- consume its input while the target contains only part of the page.
    if draw_in_progress then return false end
    local a, confirm = remote.poll(rt.id, touch.version, p.name == "rename")
    if not a then return false end
    local kind, index = a.kind, nil
    if kind == "tap" then
        if a.held_ms then return false end
        kind, index = touch.layout.hit(a.x, a.y)
    end
    if kind == "back" then
        confirm("back")
        touch.close()
        if not pop_page() then close_app("companion back") end
        return true
    end
    if p.name == "rename" then return false end
    if kind == "left" or kind == "tab_left" or kind == "right" or kind == "tab_right" then
        if #stack ~= 1 then return false end
        local right = kind == "right" or kind == "tab_right"
        switch_tab(if right then 1 else -1)
        if top() == p then return false end
        confirm()
        touch.close()
        return true
    end
    local view = build_page(p)
    if not view or not touch.matches(p) then touch.close() return false end
    local rows = view.rows or {}
    if kind == "accept" then
        local item = rows[index or p.selected]
        -- A confirmation can spend funds, advance time or send a vehicle.
        -- Only the mod's original physical handler may commit a change.
        if not item or not item.action or item.switch_on ~= nil or (item.label == "Rename" and item.sub == "Give this vehicle a name")
            or (p.name == "confirm" and item.label ~= "Back") then return false end
        if index then p.selected = index end
        item.action()
        confirm(if (p.name == "tv" or p.name == "confirm") and item.label == "Back" then "back" else "accept")
    elseif kind == "scroll" or kind == "down" or kind == "up" then
        local choices = selectable_indices(rows)
        local at = table.find(choices, p.selected)
        if not at then return false end
        local by = if kind == "scroll" then a.rows elseif kind == "down" then 1 else -1
        local to = clamp(at + by, 1, #choices)
        if to == at then return false end
        p.selected = choices[to]
        if kind == "scroll" then remote.scrolled() else confirm() end
    else
        return false
    end
    touch.close()
    return true
end
