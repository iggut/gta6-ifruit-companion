//! Boat Hoes has its own tile and input loop, separate from the garage menu.
//! Add hits while painting and let the original button handler act on them.
use super::edit;

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "vicegarageboats_hoes.luau" {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function giveBack()",
        r#"local okHandset, handset = pcall(function() return require("ifruit_phone").bind("vicegarage_boathoes", {swipe_rows=true, poll_receipts=true}) end)
if not okHandset or type(handset) ~= "table" or type(handset.step) ~= "function"
    or type(handset.poll) ~= "function" or type(handset.close) ~= "function" then handset = nil end
local layout, snapshot, version, hits, verified = nil, nil, 0, {}, false
local function release()
    if handset then handset.close() end
    layout = nil
end
local function giveBack()
    verified = false
    release()"#,
    )?;
    // The plugin republishes the list twice per second, even when unchanged.
    edit(
        &mut s,
        "        state = p",
        r#"        state = p
        if handset then
            local parts = { tostring(p.price) }
            for _, b in ipairs(p.boats) do
                table.insert(parts, string.format("%q%q%q%q%q%q", tostring(b.id), tostring(b.name),
                    tostring(b.place), tostring(b.why), tostring(b.marina), if b.road then "road" else "water"))
            end
            local key = table.concat(parts, "\0")
            if key ~= snapshot then snapshot, version = key, version + 1 end
        end"#,
    )?;
    edit(
        &mut s,
        "local function listPage()",
        r#"local function hit(y, h, index)
    if handset then table.insert(hits, { top = y, bottom = y + h, index = index }) end
end
local function listPage()"#,
    )?;
    for (anchor, extra) in [
        ("box(LEFT, y, WIDE, TALL, i == at)", "hit(y, TALL, i)"),
        (
            "box(LEFT, 146 + d, WIDE, 176, row == 1)",
            r#"if why == "" then hit(146 + d, 176, 1) end"#,
        ),
        (
            "box(LEFT, 346 + d, WIDE, 86, row == 2)",
            "if b.marina then hit(346 + d, 86, 2) end",
        ),
    ] {
        edit(&mut s, anchor, &format!("{anchor}\n    {extra}"))?;
    }
    edit(
        &mut s,
        "local function paint()",
        r#"local function pageKey()
    if not handset or not open then return nil end
    if since < SPLASH then return "splash" end
    if not state then return "loading" end
    if not page then return version .. ":list:" .. first .. ":" .. at end
    local b = state.boats[at]
    if not b or not b.id or not state.price then return nil end
    return table.concat({version, "detail", at, row, tostring(have[tostring(b.id)])}, ":")
end
local function paint()
    table.clear(hits)"#,
    )?;
    edit(
        &mut s,
        "if not show(paint) and since > 3 then",
        r#"local painted = show(paint)
    if painted then layout = pageKey() else release() end
    if not painted and since > 3 then"#,
    )?;
    edit(
        &mut s,
        r#"if type(g) ~= "table" or not g.available() then return end"#,
        r#"if type(g) ~= "table" or not g.available() then release() return end"#,
    )?;
    // The game's "shown" getter continues to return the underlying HUD
    // (35 on foot) even while this app owns the picture. Like
    // ViceGarage, check the hand here and let the host verify the attached
    // surface and its generation before it dispatches anything.
    edit(
        &mut s,
        "local function buttons()",
        r#"local allowed = { up = true, down = true, accept = true, back = true, scroll = true }
local function pick(x, y)
    x, y = x * (1080 * W / H), y * 1080
    if page and x >= LEFT - 12 and x < LEFT + 36 and y >= 42 and y < 94 then return "back" end
    if x < LEFT or x >= LEFT + WIDE or y >= 1080 then return nil end
    for _, h in ipairs(hits) do
        if y >= h.top and y < h.bottom then return "accept", h.index end
    end
end
local function remote()
    if not handset then return nil end
    if not layout or surface < 0 or not phone or not vise.gameui.phone.is_open()
        or phoneInHand() ~= phone then
        release()
        return nil
    end
    local shown = call("shown", "h,i32->i32", phone, 0)
    if shown ~= surface and (verified or before < 0 or shown ~= before) then
        release()
        return nil
    end
    if shown == surface then verified = true end
    local blocked = false
    for key in pairs(allowed) do
        if key ~= "scroll" and (Input.held(key) or Input.pressed(key)) then blocked = true break end
    end
    if layout == "splash" or layout == "loading" then
        if blocked then release() return nil end
        -- The app polls before it paints. Wait for a successful new paint
        -- before polling its token, which discards any old queued Back.
        if layout ~= pageKey() then return nil end
        local action, confirm = handset.poll(surface, layout, true)
        if action and action.kind == "back" then return "back", confirm end
        return nil
    end
    if blocked then
        if not handset.navigation or layout ~= pageKey() then release() return nil end
        handset.poll(surface, layout, false, false, true)
        -- Back may release the surface inside the original handler.
        if Input.pressed("back") then handset.navigation("back") return nil end
        return nil, nil, handset.navigation
    end
    local key, i, _, confirm = handset.step(surface, layout, pageKey(), false, allowed, pick)
    if key == "scroll" then
        if page then row = math.clamp(row + i, 1, 2)
        else at = math.clamp(at + i, 1, math.max(1, #state.boats)) end
        if pageKey() ~= layout then handset.scrolled() end
        return nil
    end
    if i then
        if page then row = i else at = i end
    end
    return key, confirm
end
local function dispatch(remoteKey, confirm)
    if remoteKey == "back" and confirm then confirm() end
    local function pressed(key)
        return remoteKey == key or Input.pressed(key)
    end"#,
    )?;
    let (_, body) = source.split_once("local function buttons()")?;
    let (body, _) = body.split_once("\nev.on(")?;
    // Directions can clamp at either end. Compare after the original handler,
    // including its early returns. A route can be sent without a page change.
    let mut dispatch = body.replace("Input.pressed(", "pressed(");
    let route = r#"send("route", tostring(b.id))"#;
    edit(
        &mut dispatch,
        route,
        &format!("{route}\n                return true"),
    )?;
    dispatch.push_str(
        r#"
local function buttons()
    local key, confirm, navigation = remote()
    local previous, boat, choice = page, at, row
    local routed = dispatch(key, confirm)
    local selected = routed or page ~= previous
    local moved = boat ~= at or choice ~= row
    if confirm and key ~= "back" and (selected or moved) then
        confirm()
    elseif navigation then
        if selected then navigation("select")
        elseif moved then navigation("move") end
    end
end
"#,
    );
    edit(&mut s, body, &dispatch)?;
    Some(s)
}

// Exercise the hash-checked, staged delivery script and the real SDK together.
#[cfg(test)]
pub(super) const REPLAY: &str = r#"
local function run(mode)
    local handlers, ack, physical, display = {}, nil, nil, 35
    local launch, failed, requests = true, false, 0
    local confirmed, cues = {}, {}
    local function noop() end
    local function down(key) return physical == key end
    local vise = {
        events = {
            on = function(name, f) handlers[name] = f end,
            emit = function(name, msg)
                if name == "ifruit:page_v1" and msg.navigation then
                    assert(ack and ack.open and ack.local_only and not ack.back_only)
                    assert(msg.target == display and msg.challenge == ack.challenge and msg.app == ack.app)
                    assert(msg.revision == ack.revision and not msg.action_seq)
                    table.insert(cues, msg.navigation)
                end
                if name == "ifruit:page_v1" and msg.open ~= nil then ack = msg end
                if name == "ifruit:page_v1" and msg.action_seq then table.insert(confirmed, msg) end
                if name == "vicegarage.boathoes.do" and (msg.what == "order" or msg.what == "route") then
                    requests += 1
                end
            end,
        },
        gameui = {
            available = function() return true end,
            picture_load = function() return "art" end,
            phone = {
                app_add = function() return 12 end,
                app_poll = function(id) if launch then launch = false return id end end,
                is_open = function() return true end,
            },
        },
        native = {handle_valid = function(h) return h == 1 or h == 2 end},
        on_tick = function(f) handlers.tick = f end, on_unload = noop, log = noop,
    }
    local function sdk()
-- INSERT SDK
    end
    local function require(name)
        if name == "ifruit_phone" then return sdk() end
        assert(name == "ui_kit")
        return {
            input = {held=down, pressed=down, bind=noop, poll=noop, settle=noop},
            draw = {
                begin_frame=noop, end_frame=noop, set_screen=noop, set_alpha=noop,
                image=noop, round_rect=noop, shape=noop, text=noop,
                cap_size=function() return 16 end, measure=function() return 32 end,
                rect=function() if failed then error("paint failed") end end,
            },
        }
    end
-- INSERT BOAT
    vise.native.call = function(k, _, _, _, id)
        if k == NATIVE.ped then return 1 end
        if k == NATIVE.right then return 2 end
        if k == NATIVE.model or k == NATIVE.modelOf then return 3 end
        if k == NATIVE.make then return 321 end
        if k == NATIVE.put then display = id end
        if k == NATIVE.shown then return display end
    end
    local tick, dispatch = handlers.tick, handlers["ifruit:handset_v1"]
    local function boats(road)
        handlers["vicegarage.boathoes.state"]({v=1, price="$50",
            boats={{id="01", name="Test", place="Dock", marina=true, road=road},
                   {id="02", name="Other", place="Pier", marina=true}}})
    end
    local function probe()
        dispatch({target=321, kind="probe", challenge=41})
    end
    local seq = 0
    local function press(kind, owner, delta)
        seq += 1
        dispatch({target=321, kind=kind, challenge=41, app="vicegarage_boathoes",
            revision=(owner or ack).revision, seq=seq, x=0.5, y=0.25, rows=delta})
    end
    boats() -- required to register the tile, cleared on launch
    tick(.01)
    for i = 1, 3 do
        tick(.01)
        probe()
        assert(not ack and not state, "no input before the display is attached")
    end
    if mode == "splash" or mode == "early" or mode == "keys" or mode == "stolen" then boats() end
    tick(.01)
    probe()
    tick(.01)
    assert(ack and ack.open and ack.back_only and ack.app == "vicegarage_boathoes" and display == 321)
    local firstPage = ack
    for _, k in {"accept", "tap", "up", "down", "left", "right", "tab_left", "tab_right"} do
        press(k)
        tick(.01)
        assert(open and not page and requests == 0)
    end
    assert(ack.action_receipts and #confirmed == 0, "splash accepts only Back and ignores redraws")
    if mode == "keys" or mode == "stolen" then
        tick(1.6)
        tick(.01)
        assert(open and ack.open and not ack.back_only and at == 1)
        if mode == "stolen" then
            display, physical = 987, "down"
            tick(.01)
            assert(at == 2 and not ack.open and #cues == 0 and #confirmed == 0)
            return
        end
        local function key(k, cue)
            local n = #cues
            physical = k
            tick(.01)
            physical = nil
            tick(.01)
            assert(#cues == n + (if cue then 1 else 0) and (not cue or cues[#cues] == cue), k)
            assert(#confirmed == 0 and (not open or not ack.local_only))
        end
        press("back")
        key("down", "move")
        assert(open and at == 2 and not page, "physical press discarded queued Back")
        key("down", nil)
        key("accept", "select")
        assert(page and row == 1)
        key("down", "move")
        key("accept", "select")
        assert(requests == 1 and page and row == 2, "route dispatch need not change the page")
        key("back", "back")
        key("accept", "select")
        key("accept", "select")
        assert(requests == 2 and not page)
        handlers["vicegarage.boathoes.state"]({v=1, price="$50",
            boats={{id="01", name="Test", place="Dock", why="Unavailable"}}})
        tick(.01)
        tick(.01)
        probe() -- the new boat list retired the old ownership challenge
        tick(.01)
        key("accept", "select")
        key("accept", nil)
        key("down", "move")
        key("accept", nil)
        assert(requests == 2, "blocked actions must stay silent")
        key("back", "back")
        key("back", "back")
        assert(not open and not ack.open and display == 35)
        return
    end
    if mode == "early" then
        press("back")
        tick(1.6)
        tick(.01)
        assert(open and not page and ack.open and not ack.back_only and ack.revision ~= firstPage.revision,
            "stale splash Back reached the already populated list")
    elseif mode == "loading" or mode == "list" or mode == "delivery" then
        press("back")
        tick(1.6)
        tick(.01)
        assert(open and ack.open and ack.back_only and ack.revision ~= firstPage.revision)
        local loading = ack
        press("back", firstPage)
        tick(.01)
        assert(open, "stale splash Back reached loading")
        if mode ~= "loading" then
            press("back")
            boats()
            tick(.01)
            tick(.01)
            assert(open and not page and ack.open and not ack.back_only and ack.revision ~= loading.revision)
            press("back", loading)
            press("tap", loading)
            tick(.01)
            tick(.01)
            assert(open and not page and requests == 0, "loading input reached the boat list")
            local list = ack
            press("up")
            tick(.01)
            assert(#confirmed == 0, "stale presses and movement past the first row stay silent")
            press("scroll", list, 4)
            press("accept", list)
            tick(.01)
            tick(.01)
            assert(at == 2 and ack.revision ~= list.revision and not page and requests == 0)
            press("tap")
            tick(.01)
            tick(.01)
            assert(#confirmed == 1 and confirmed[1].action_seq == seq)
            assert(page and at == 1 and requests == 0, "fresh card tap should only open details")
            if mode == "delivery" then
                -- A trailer can replace water delivery without a change of boat
                -- or price. Neither a queued tap nor a late one may order it.
                local water = ack
                press("tap")
                boats(true)
                tick(.01)
                tick(.01) -- reacquire the repainted page before probing
                probe()
                tick(.01)
                assert(page and row == 1 and requests == 0, "ordered after the delivery method changed")
                assert(ack.open and ack.revision ~= water.revision and #confirmed == 1)
                press("tap", water)
                tick(.01)
                assert(page and requests == 0 and #confirmed == 1)
                press("tap")
                boats(true)
                tick(.01)
                assert(not page and requests == 1 and #confirmed == 2, "fresh request lost on identical update")
                return
            end
            press("scroll", ack, 2)
            press("accept")
            tick(.01)
            tick(.01)
            assert(row == 2 and page and requests == 0, "queued press reached route or order")
            assert(#confirmed == 1)
            press("accept")
            tick(.01)
            assert(requests == 1 and #confirmed == 2 and confirmed[2].action_seq == seq,
                "route sent without a redraw")
            requests = 0
            press("back")
            tick(.01)
            tick(.01)
            assert(open and not page and #confirmed == 3 and confirmed[3].action_seq == seq)
        end
    elseif mode == "lost" or mode == "physical" then
        if mode == "lost" then display = 987 else physical = "down" end
        press("back")
        tick(.01)
        physical = nil
        tick(.01)
        assert(open and not ack.open and requests == 0, "physical priority or attachment loss")
        assert(display == (if mode == "lost" then 987 else 321))
        return
    elseif mode == "failed" then
        failed = true
        tick(.01)
        assert(not ack.open and requests == 0, "failed paint retained ownership")
        return
    end
    assert(#cues == 0, "remote actions also emitted physical sounds")
    local count = #confirmed
    press("back")
    tick(.01)
    assert(#confirmed == count + 1 and confirmed[#confirmed].action_seq == seq)
    assert(not open and not ack.open and display == 35 and requests == 0, "Back must restore the phone")
end
for _, mode in {"splash", "early", "loading", "list", "delivery", "physical", "lost", "failed", "keys", "stolen"} do run(mode) end
print("Boat Hoes delivery changes, local cues, early Back, list handoff, physical input, ownership and failed paint passed")
"#;
