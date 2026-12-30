-- SPDX-License-Identifier: GPL-3.0-or-later
-- Optional VISE adapter. Keep all state on the script's existing inbox:
-- the original chunk has no free local slots. Only the attached phone
-- page can consume an action. Other menus keep their own controls.
inbox.ifruit = (function()
    local t = {revision = 0, tabs = {}}
    local function clear()
        t.shown, t.pending, t.sent = nil, nil, nil
    end

    local function attached()
        return open and kind == 1 and not listk and pick == 0 and phone_out and real()
            and rt >= 0 and phone_ent and rt_ent == phone_ent and vise.native.handle_valid(phone_ent)
    end

    -- A row number is ambiguous when a new order arrives or a tab changes.
    -- Exclude the clock and progress animation from the identity.
    function t.model()
        local parts = {page, sel, frac >= 0 and 1 or 0}
        if page == 1 then
            if offer_on or job_on then
                table.insert(parts, offer_on and was.okey or "job")
                table.insert(parts, offer_on and was.o_at or 0)
                table.insert(parts, table.concat({m_who, m_right, m1, m2, m3}, "\0"))
            end
            table.insert(parts, table.concat(inbox.queue or {}, "\0"))
        elseif page == 4 and inbox.bn then
            table.insert(parts, tostring(inbox.bn.level))
        end
        for i = 1, rows do
            table.insert(parts, r_cmd[i] or "")
            table.insert(parts, r_label[i])
            table.insert(parts, r_value[i])
            table.insert(parts, r_dim[i] and 1 or 0)
        end
        return table.concat(parts, "\0")
    end

    local function hit(p)
        if type(p.x) ~= "number" or type(p.y) ~= "number"
            or not (p.x >= 0 and p.x < 690 and p.y >= 0 and p.y < 1206) then return end
        local x, y = 9 + p.x / 3, 27 + p.y / 3
        if y >= 55 and y < 70 then
            for i, tab in t.tabs do
                if x >= tab[1] and x < tab[2] and page ~= i then return "tab", i end
            end
        end
        local list = t.list
        if not list or x < list.x or x >= list.right or y < list.y then return end
        local row = list.first + (y - list.y) // list.h
        if row < list.first + list.fit then return "A", row end
    end

    vise.events.on("ifruit:trap_input_v1", function(p)
        if type(p) ~= "table" or not t.shown or p.revision ~= t.revision
            or t.pending or not attached() then return end
        t.pending, t.queued = p, inbox.secs()
    end)

    function t.step()
        if t.idle ~= tick or not attached() then
            clear()
            return
        end
        -- Apply incoming state before checking which action the user saw.
        if dirty then rebuild() gen += 1 end
        if p_sel ~= sel or t.paint ~= t.model() then
            clear()
            return
        end
        -- A header-only refresh can be in flight on the same page. Hold
        -- its one pending action until the draw completes. The timestamp,
        -- revision, physical input and row checks still apply every tick.
        if q_at <= #queue or q_wait >= 2 then return end
        local now = inbox.secs()
        if t.shown ~= t.paint then
            clear()
            t.shown, t.revision = t.paint, t.revision + 1
            -- The ASI needs a fresh readback after changing input routes.
            -- Redraw only the header, including on an otherwise idle page.
            t.refresh = tick + 8
        end
        if not t.sent or now < t.sent or now - t.sent >= 0.25 then
            t.sent = now
            pcall(vise.events.emit, "ifruit:trap_v1", {revision = t.revision})
        end
        if tick <= t.refresh then painted[1], p_gen = "", -1 end
        local p = t.pending
        t.pending = nil
        if not p or p.revision ~= t.revision or now < t.queued or now - t.queued >= 0.2 then return end
        local key, index = p.key, nil
        if key == "tap" then key, index = hit(p) end
        if key == "B" then
            open, dirty = false, true
        elseif key == "up" or key == "down" then
            if rows == 0 then return end
            sel = (sel + (key == "up" and -2 or 0)) % rows + 1
        elseif key == "left" or key == "right" or key == "LB" or key == "RB" or (key == "tab" and index) then
            local delta = (key == "left" or key == "LB") and -1 or 1
            page, sel, dirty = index or (page - 1 + delta) % #PAGES + 1, 1, true
        elseif key == "A" then
            local i = index or sel
            -- STASH uses dim text for switches that are off.
            if i < 1 or i > rows or not r_cmd[i] or (r_dim[i] and page ~= 2) then return end
            sel = i
            clear()
            use(i)
            return
        else
            return
        end
        clear()
    end
    return t
end)()
