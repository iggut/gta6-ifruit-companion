-- SPDX-License-Identifier: GPL-3.0-or-later
-- Optional direct touch for the VISE Apps folder. Keep launch and handover
-- in the original input loop. Remote actions can address only drawn tiles.
    local remote: any = { revision = 0, tiles = {} }
    local directions = { up=UP, down=DOWN, left=LEFT, right=RIGHT, A=ACCEPT, B=BACK }

    local function same_grid(): boolean
        local drawn = remote.drawn
        if not drawn or #apps ~= #drawn or folder.sel ~= remote.sel then return false end
        for i, a in apps do
            local b = drawn[i]
            if a.id ~= b.id or a.name ~= b.name or a.label ~= b.label or a.locked ~= b.locked
                or a.icon ~= b.icon or a.picture ~= b.picture then return false end
        end
        return true
    end

    local function forget_grid()
        remote.drawn, remote.pending, remote.sent = nil, nil, nil
    end

    local function report_grid(ok: boolean)
        if not ok or not folder.open or folder.mode ~= "phone" or not bus then
            forget_grid()
            return
        end
        if not same_grid() then
            forget_grid()
            remote.revision += 1
            remote.drawn, remote.sel = apps, folder.sel
        end
        if not remote.sent or clock - remote.sent >= 0.25 then
            remote.sent = clock
            pcall(bus.emit, "ifruit:folder_v1", {revision=remote.revision})
        end
    end

    if bus then
        pcall(bus.on, "ifruit:folder_input_v1", function(p: any)
            if type(p) ~= "table" or not folder.open or not remote.drawn or remote.pending
                or p.revision ~= remote.revision then return end
            remote.pending, remote.time = p, clock
        end)
    end

    local function folder_touch(s: { boolean }, press: { boolean })
        local p = remote.pending
        remote.pending = nil
        if not p or clock - remote.time >= 0.35 or p.revision ~= remote.revision
            or folder.mode ~= "phone" or not same_grid() or not phone_is_open()
            or not valid(phone.on) or not exists(phone.on) then return end
        for _, down in s do if down then return end end
        local action = directions[p.key]
        local selected = folder.sel
        if p.key == "tap" and type(p.x) == "number" and type(p.y) == "number" then
            for i, tile in remote.tiles do
                if p.x >= tile.left and p.x < tile.right and p.y >= tile.top and p.y < tile.bottom then
                    selected, action = i, ACCEPT
                    break
                end
            end
        end
        if not action then return end
        if action == ACCEPT then
            if not apps[selected] or apps[selected].locked then return end
            folder.sel = selected
        end
        press[action] = true
    end
