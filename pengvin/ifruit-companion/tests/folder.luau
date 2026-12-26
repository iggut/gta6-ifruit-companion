-- Exercise the installed VISE folder from registration through handover.
-- Read tap points from the actual draw calls, including the short last page.
local listeners, names, launches = {}, {}, {}
local tick, page, held, selected
local phoneInHand, reported = "phone", nil
local surface, launch, busy, watched = 35, false, false, false
local atlas, canLoad, loads, checks = true, true, 0, 0
local key = "0xBBA10EB7CA441936"
local function yes() return true end
local function noop() end
local function call(hash, _sig, _entity, _slot, target)
    local name = names[hash] or hash
    if name == "0x42128CC45D5AE796" then
        assert(_sig == "u64,u32->b" and _entity == key and _slot == 888)
        checks += 1
        return atlas
    end
    if name == "PLAYER::PLAYER_PED_ID" then return "player" end
    if name == "ENTITY::DOES_ENTITY_EXIST" then return true end
    if name == "ENTITY::_GET_ENTITY_ATTACHED_TO_PED_RIGHT_HAND" then return phoneInHand end
    if name == "MOBILE::_GET_MOBILE_PHONE_MODEL_FOR_PED" or name == "ENTITY::GET_ENTITY_MODEL" then return 53 end
    if name == "GRAPHICS::_ALLOCATE_RENDER_TARGET" then return 321 end
    if name == "HUD::_GET_ENTITY_RENDER_TARGET_ID" then return reported or surface end
    if name == "GRAPHICS::_UPDATE_RENDER_TARGET_ON_ENTITY" then surface = target end
    if name == "HUD::GET_DEFAULT_SCRIPT_RENDERTARGET_RENDER_ID" then return 1 end
end
local function emit(topic, msg)
    if topic == "ifruit:page_v1" and msg.app then page = msg end
    if topic == "pengvin_phone_folder:open" then table.insert(launches, msg.id) end
end
local vise = {
    native = {call=call, handle_valid=yes, available=yes},
    events = {on=function(topic, fn) listeners[topic] = fn end, emit=emit},
    input = {
        pad_is_down=function(key) return held == key end,
        is_key_down=function() return false end,
        pad_axis=function() return 0 end,
    },
    gameui = {available=yes, picture_load=function(file, name)
        if file ~= "lib/ui_kit_atlas.png" then return "icon" end
        assert(name == "vise_ui_kit_atlas")
        loads += 1
        if canLoad then atlas = true return key end
        return nil
    end, phone={
        is_open=yes,
        screen_state=function() return {native_overlay_busy=busy} end,
        app_add=function() return 17 end,
        app_poll=function()
            if launch then launch = false return 1 end
            return 0
        end,
        select_watch=function(_, on) watched = on return true end,
    }},
    log=function(s) if string.find(s, "error:", 1, true) then error(s) end end,
    joaat=function() return 888 end,
    on_tick=function(fn) tick = fn end,
}
local icons, labels, joins, dots = {}, {}, {}, {}
local width = 1080 * 690 / 1206
local draw = {
    width=function() return width end, backend=function() return "game" end,
    begin_frame=function() table.clear(icons) table.clear(labels) table.clear(joins) table.clear(dots) selected = nil end,
    end_frame=noop, set_screen=noop, rect=noop, round_rect=noop,
    shape=function(kind, x, y, w, h)
        if kind == "circle" and w < 30 then
            table.insert(dots, {(x+w/2)/width, (y+h/2)/1080})
        end
    end,
    image=function(pic, x, y, w, h)
        icons[pic.name] = {(x + w / 2) / width, (y + h / 2) / 1080, top=y / 1080}
        joins[pic.name] = {(x + w / 2) / width, (y + h + h / 24) / 1080}
    end,
    text=function(text, x, y, style)
        if atlas and string.match(text, "^App ") then
            labels[text] = {x / width, (y + style.size / 2) / 1080}
            if style.face == "bold" then selected = text end
        end
    end,
}
local function sdk()
-- INSERT SDK
end
local function require(name)
    if name == "ui_kit_font" then return {file="lib/ui_kit_atlas.png", name="vise_ui_kit_atlas"} end
    if name == "ifruit_phone" then return sdk() end
    assert(name == "ui_kit_draw")
    return draw
end
local function folder()
-- INSERT SCRIPT
    return HASH
end
for name, hash in folder() do names[hash] = name end

local apps = {}
for i = 1, 12 do
    local label = "App " .. i
    apps[i] = {id=100+i, name=label, label=label, picture=label, icon="icon", locked=i==3, native_ui=i==5}
end
local function refresh()
    listeners["pengvin_phone_folder:apps"]({apps=apps})
end
local function step(n)
    for _ = 1, n or 1 do tick(0.025) end
end
local challenge, seq = 0, 0
local function probe()
    -- Keep the same challenge between pages so a stale packet must fail
    -- the layout revision check, even on a continuously attached target.
    listeners["ifruit:handset_v1"]({kind="probe", target=321, challenge=challenge})
    step()
    assert(page.open and page.target == surface and page.challenge == challenge and watched, "folder lost ownership")
end
local function open()
    challenge += 1
    launch = true
    step(5)
    probe()
end
local function send(kind, point, route, duration)
    seq += 1
    route = route or page
    listeners["ifruit:handset_v1"]({
        app=route.app, target=route.target, revision=route.revision, challenge=route.challenge,
        kind=kind, seq=seq, x=point and point[1], y=point and point[2], held_ms=duration,
    })
end
local function tap(point, route)
    assert(point, "target missing from paint")
    send("tap", point, route)
end

refresh()
open()
assert(selected == "App 1" and labels["App 9"] and not labels["App 10"])
send("tap", labels["App 5"], page, 900) step()
tap(icons["App 3"]) step()
tap(labels["App 3"]) step()
tap(joins["App 3"]) step()
tap({(joins["App 1"][1] + joins["App 2"][1]) / 2, joins["App 1"][2]}) step()
tap({labels["App 1"][1], (labels["App 1"][2] + icons["App 4"].top) / 2}) step()
tap({(icons["App 1"][1] + icons["App 2"][1]) / 2, icons["App 1"][2]}) step()
assert(selected == "App 1" and #launches == 0, "held tap, locked icon, label or gap acted on a tile")

local first = page
assert(#dots == 2)
tap(dots[1]) step(2)
tap({0.5, dots[1][2]}) step(2)
send("tap", dots[2], page, 900) step(2)
assert(selected == "App 1" and first.revision == page.revision, "active, ambiguous or held dot")
tap(dots[2])
tap(icons["App 5"])
step(3) probe()
assert(selected == "App 10" and labels["App 12"] and not labels["App 1"], "dot missed page two")
assert(page.revision ~= first.revision and #launches == 0, "dot launched a tile")
tap(dots[1], first) step()
assert(selected == "App 10", "stale dot crossed pages")
tap(dots[1]) step(3) probe()
assert(selected == "App 1" and #launches == 0, "short page dot missed")
for _, kind in {"tap", "back", "tab_right", "down"} do
    local prior = page
    surface = 322
    send(kind, icons["App 5"]) step()
    assert(not page.open and surface == 322 and #launches == 0, "foreign display accepted " .. kind)
    surface = 321
    tap(icons["App 5"], prior) step(2)
    challenge += 1
    probe()
    assert(selected == "App 1" and page.revision ~= prior.revision and #launches == 0)
end

reported = 35
tap(dots[2]) step()
assert(not page.open and selected == "App 1", "reused stock ID after verified attachment")
reported = nil
step(2) probe()
phoneInHand = "other"
tap(icons["App 5"]) step()
assert(not page.open and #launches == 0, "action followed an old phone entity")
phoneInHand = "phone"
step(2) probe()
held = "DPAD_RIGHT"
step()
assert(not page.open, "physical navigation did not revoke phone control")
tap(labels["App 5"]) step()
held = nil
step(2) probe()
assert(selected == "App 2" and #launches == 0, "held input lost priority between repeats")
send("left") step(2) probe()
assert(selected == "App 1", "directional navigation changed")
busy = true
tap(icons["App 5"]) step()
busy = false
step(2) probe()
assert(#launches == 0, "input escaped a competing overlay")

local old, point = page, icons["App 1"]
refresh()
step(2) probe()
assert(page.revision == old.revision, "identical refresh cancelled the current page")
tap(point)
apps[1].label = "App A"
refresh()
step(3) probe()
assert(page.revision ~= old.revision and labels["App A"] and #launches == 0, "renamed tile accepted a stale tap")
apps[1].label = "App 1"
refresh()
step(2) probe()
old = page
tap(point)
apps[1], apps[2] = apps[2], apps[1]
refresh()
step(3)
probe()
assert(page.revision ~= old.revision and selected == "App 2")
tap(point, old) step()
assert(#launches == 0, "a press survived app reordering")

-- Changing page count must update the advertised gesture mode. A queued
-- swipe must not move the highlight when there is only a single page.
assert(page.swipe_pages)
send("tab_right")
local full, oldDot = apps, dots[2]
apps = table.move(full, 1, 9, 1, {})
refresh()
step(3) probe()
assert(not page.swipe_pages and selected == "App 2" and not labels["App 10"])
assert(#dots == 0)
tap(oldDot) step(2)
assert(selected == "App 2" and #launches == 0, "retired page dot changed a single-page list")
apps = full
refresh()
step(3) probe()
assert(page.swipe_pages and labels["App 1"])

old = page
send("tab_right")
tap(icons["App 1"])
step(3)
assert(#launches == 0, "a queued tap launched an app on page change")
probe()
assert(page.revision ~= old.revision and labels["App 12"] and not labels["App 1"], "next page")
tap(icons["App 11"], old) step()
assert(#launches == 0, "tap crossed pages")
send("tab_left") step(3) probe()
assert(labels["App 1"] and not labels["App 10"], "previous page")
send("tab_right") step(3) probe()

tap(labels["App 12"]) step()
assert(not page.open and surface == 35 and watched and #launches == 0, "launch before screen restoration")
step(5)
assert(#launches == 1 and launches[1] == 112 and not watched, "script handover failed")
assert(loads == 0, "reloaded a healthy texture")
atlas = false -- unloading another script can drop the shared picture
open()
assert(loads == 1 and selected, "folder reopened with icons but no labels")
local before = checks
step(40) probe()
assert(checks - before <= 4 and loads == 1, "idle folder repeatedly probed or reloaded the atlas")
if not icons["App 5"] then send("tab_left") step(3) probe() end
tap(icons["App 5"]) step()
assert(not page.open and surface == 35 and #launches == 2 and launches[2] == 105, "native launch")
step(5)
assert(#launches == 2 and not watched, "duplicate launch or stuck Select")
open()
reported = 35
tap(joins["App 7"]) step(6)
reported = nil
assert(#launches == 3 and launches[3] == 107 and not watched, "tap between icon and its label missed")
open()
atlas, canLoad = false, false
tap(icons["App 7"]) step(4) probe()
assert(page.back_only and not selected and #launches == 3, "activated a tile without its label")
send("accept") step(5)
assert(loads == 2 and #launches == 3, "retried every frame or accepted blind input")
canLoad = true
step(44) probe()
assert(loads == 3 and not page.back_only and selected, "folder did not recover while open")
atlas, canLoad = false, false
step(44) probe()
assert(page.back_only)
send("back") step(5)
assert(not page.open and not watched and #launches == 3, "unavailable texture trapped Back")
local idle = checks
step(52)
assert(checks == idle, "closed folder kept probing")
print("Folder labels, icons, same-tile taps, page changes, input priority and handover passed")
