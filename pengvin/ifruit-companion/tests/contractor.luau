-- Exercise the installed screen's sprite batching and the real handset SDK.
local listener, page, draws, target = nil, nil, 0, 35
-- PengVIn keeps reporting the phone's stock ID even when the host has
-- observed the script attaching surface 321.
local receipts, steps, lastLocal = {}, 0, nil
local reported = 35
local fail_rect = false
local vise = {
    events = {
        on = function(_, f) listener = f end,
        emit = function(_, value)
            if value.local_seq then
                assert(value.target == 321 and value.challenge == page.challenge and value.revision == page.revision)
                lastLocal = value.navigation
                steps += 1
            elseif value.action_seq then table.insert(receipts, value) else page = value end
        end,
    },
    native = {call = function(_, signature, id)
        if signature == "h,i32->i32" then return reported end
        if signature == "->i32" then return 35 end
        assert(signature == "i32->")
        target = id
    end},
}
local function sdk()
-- INSERT SDK
end
local function noop() end
local function require(name)
    if name == "ifruit_phone" then return sdk() end
    if name == "ui_kit_draw" then
        return {
            state={screen_w=1920, screen_h=1080}, begin_frame=noop, end_frame=noop,
            set_screen=noop, height=function() return 1206 end,
            backend=function() return "game" end,
            rect=function(x,y)
                assert(target == 321 and x == 20 and y == 55)
                if fail_rect then error("test draw failure") end
                draws += 1
            end,
        }
    end
    return {}
end
-- INSERT SCREEN
local function no() return false end
local function yes() return true end
local disabled, car, changing, focus = {}, false, false, nil
KEYS = {busy=no, guard=noop}
local menu = {
    is_open=yes, changing=function() return changing end, in_car=function() return car end,
    is_enabled=function(row) return not disabled[row] end,
    highlighted=function() return focus or app.sel end,
}
assert(M.phone_bind(menu))
phone = {out=true, ent=99}
app = {page="work", acts={"cat", "cat", "home"}, sel=1}
CONFIG, MAIN, save = {}, 8, {done=0}
M.GROUPS = {{key="hit", name="HITS", blurb="A"}, {key="stealth", name="STEALTH", blurb="B"}}
-- Use the installed row draw loops and screen batching. Stub unrelated
-- artwork and collapse each batch to one rectangle, still repeated STAY ticks.
draw_head, draw_foot = noop, noop
clean, money, pay_of = tostring, tostring, function() return 100 end
group_state = function() return true, 0, 1 end
PICTURE.boxes = function() return {20,55,2,2,0,0,0} end
rt.id, rt.ent, rt.was, rt.gen, rt.all_at = 321, 99, 35, gen, 900
local function finish()
    for _ = 1, 2*M.STAY do
        real_step()
        assert(target == 35)
        if painted == gen then return end
    end
    error("new generation did not finish")
end
compose()
real_step()
assert(painted ~= gen and M.phone_action(menu, app, false) == nil)
finish()
draws = 0
local function frame(blocked)
    assert(M.phone_action(menu, app, blocked) == nil)
    assert(draw_boxes())
    assert(target == 35)
end
frame(false)
listener({target=321, kind="repaint"})
frame(false)
assert(draws == 1 and not page, "idle attachment needs one draw without input")
frame(false)
assert(draws == 1)
listener({target=321, kind="probe", challenge=42, repaint=true})
frame(false)
assert(draws == 2 and page.open and page.challenge == 42)
M.phone_navigation("ring")
M.phone_navigation("move")
assert(steps == 1 and #receipts == 0 and lastLocal == "move")
reported = 99
M.phone_navigation("move")
assert(steps == 1)
reported = 35
listener({target=321, kind="probe", challenge=42})
frame(false)
assert(draws == 2)
listener({target=321, kind="repaint"})
frame(true)
M.phone_navigation("move")
assert(steps == 1)
frame(false)
assert(draws == 2 and not page.open)
print("Contractor idle redraw, matching probe, physical priority and target restore passed")

local seq, challenge = 0, 42
local function arm()
    assert(M.phone_action(menu, app, false) == nil)
    challenge += 1
    listener({target=321, kind="probe", challenge=challenge})
    assert(M.phone_action(menu, app, false) == nil and page.open and page.challenge == challenge)
    return page.revision
end
local function send(kind, y, revision, delta)
    seq += 1
    listener({target=321, kind=kind, app="contractor", revision=revision or page.revision,
        challenge=challenge, seq=seq, x=0.5, y=(y or 0)/402, rows=delta})
    return M.phone_action(menu, app, false)
end
local function partial(row)
    app.sel = row
    compose()
    real_step()
    assert(painted ~= gen)
end
local function expect_row(y, row)
    local a = send("tap", y)
    assert(a and a.kind == "accept" and a.row == row, "wrong row " .. row)
    assert(page.action_receipts and type(a.confirm) == "function", "tap must carry an exact receipt")
end
-- A painted Back is still a row pick. Report its role only after the
-- list accepts it. Enter on the same row should have the same sound.
local function check_button(y, row, back)
    local a = send("tap", y)
    assert(a and a.kind == "accept" and a.row == row)
    a.confirm()
    local receipt = table.remove(receipts)
    assert(receipt.action_seq == seq and (receipt.tap_back == true) == back, "wrong row sound")
    lastLocal = nil
    M.phone_navigation("select", row)
    assert(lastLocal == (if back then "back" else "select"))
end
arm()
check_button(111, 1, false)
check_button(133, 3, true)

-- Idle repair must recover missing pixels without erasing labels for a
-- frame. The normal list has a band background followed by its glyphs.
do
    local rect, boxes, limit = Kit.rect, PICTURE.boxes, M.BOXES
    local pixels, count = {}, 0
    local function fill(y, h, value)
        for i = y, y+h-1 do pixels[i] = value end
    end
    local function intact()
        for i = 0, 11 do
            assert(pixels[i] == (if i < 6 then 1 else 2), "idle repair exposed a cleared row")
        end
    end
    M.BOXES = 3
    PICTURE.boxes = function()
        return {0,0,1,12,0,0,0, 0,0,1,12,1,0,0, 0,6,1,3,2,0,0, 0,9,1,3,2,0,0}
    end
    Kit.rect = function(_, y, _, h, rgb)
        count += 1
        assert(count <= M.BOXES and target == 321)
        fill(y, h, rgb[1])
    end
    fill(0, 6, 1)
    fill(6, 6, 2)
    local revision = arm()
    for cycle = 1, 2 do
        if cycle == 2 then fill(0, 12, 0) end
        rt.all_at = tick
        for step = 1, 4*M.STAY do
            count = 0
            real_step()
            if cycle == 1 then intact() end
            assert(M.phone_action(menu, app, false) == nil and page.revision == revision)
            if rt.at > #rt.boxes then break end
        end
        assert(rt.at > #rt.boxes and rt.all_at > tick)
        intact()
    end
    -- An overfull single row cannot be divided between horizontal strips.
    local dense = PICTURE.boxes()
    dense[23] = 6
    local fallback, batches = repair_strips(dense)
    assert(fallback == dense and batches == nil)

    -- Skipped frames do not count toward STAY. A new composition must not
    -- wait for, or reuse the strip boundaries of, the old background repair.
    rt.all_at, count, Kit.state.skipped = tick, 0, true
    real_step()
    assert(rt.strips and rt.at == 1 and rt.stay == 0)
    Kit.state.skipped, count = false, 0
    real_step()
    assert(rt.stay == 1)
    Kit.rect, PICTURE.boxes, M.BOXES = rect, boxes, limit
    compose()
    real_step()
    assert(rt.strips == nil and rt.gen == gen and rt.stay == 1)
    finish()
end
print("Contractor idle repair preserved labels and restored missing pixels")

-- A complete list must reject actions that were in flight when
-- another app replaced the display, including Back and navigation.
for _, kind in {"tap", "back", "down", "tab_right", "accept", "scroll"} do
    reported = 321
    local before = arm()
    expect_row(111, 1)
    reported = 322
    assert(send(kind, 111, before, 1) == nil and not page.open, "foreign surface accepted " .. kind)
    reported = 321
    assert(send("tap", 111, before) == nil, "old action survived handover")
end
arm()
reported = 35
assert(send("tap", 111) == nil and not page.open, "stock surface reused after verification")
reported = 321
arm()
car = not car
assert(send("tap", 111) == nil and not page.open, "old vehicle context accepted a tap")
car = not car
-- Exercise the original stock-ID fallback before any verified reading.
verified, reported = false, 35
local old = arm()
partial(2)
assert(send("accept") == nil and send("tap", 90) == nil)
expect_row(111, 1)
assert(page.settle_home_back and page.revision == old and send("back").kind == "back")
reported = 322
assert(send("tap", 111) == nil)
assert(not page.open)
finish()
reported, rt.was = 35, -1
arm()
assert(send("tap", 111) == nil and not page.open)
reported, rt.was = 321, 35
arm()
partial(1)
expect_row(111, 1)
-- An implementation that reports direct attachments must never fall
-- back to a stock reading after the surface has been replaced.
reported = 35
assert(send("tap", 111) == nil)
assert(not page.open)
finish()
reported, focus = 321, 1
arm()
partial(2)
assert(send("tap", 111) == nil)
focus = nil
changing = true
assert(send("tap", 111) == nil and not page.open)
changing = false
finish()
old = arm()

-- The action array can stay the same while the enabled state or identity changes.
local function changed(row, y)
    y = y or 111
    partial(row)
    assert(not page.open and send("tap", y) == nil)
    finish()
    local revision = arm()
    assert(revision > old and send("tap", y, old) == nil)
    old = revision
end
disabled[1] = true
changed(1)
partial(2)
assert(send("tap", 111) == nil)
finish()
disabled[1] = nil
changed(1)
M.GROUPS[1], M.GROUPS[2] = M.GROUPS[2], M.GROUPS[1]
changed(2)
group_state = function(g) return g ~= M.GROUPS[1], 0, 1, 1 end
changed(1)
partial(2)
assert(send("tap", 111) == nil, "painted lock overrides the old list state")
finish()
assert(send("tap", 111) == nil, "painted lock must still win after completion")
group_state = function() return true, 0, 1 end
changed(1)
app.acts[1] = "home"
changed(2)
app.acts = table.clone(app.acts)
changed(1)
car = true
changed(2)

-- A different six-file window has different targets at the very same y.
CONTRACTS, is_open, closed = {}, yes, no
app.page, app.cat, app.acts, app.files = "cat", "hit", {}, {}
for i = 1, 8 do
    CONTRACTS[i] = {code="FILE", minutes=8, armour=0, heat=0, driver=0, note={}}
    app.acts[i], app.files[i] = "file", i
end
changed(1)
partial(2)
expect_row(115, 1)
finish()
changed(4)
expect_row(115, 2)
app.files[2], app.files[3] = app.files[3], app.files[2]
changed(4)

-- Never reuse even a geometrically identical confirmation while painting.
-- Use the mod's own confirmation, accepted and active job row positions.
local function offer(index, who)
    return {index=index, c=CONTRACTS[index], who=who, pay=15000, where="EAST"}
end
app.page, app.acts, app.offer = "confirm", {"take","back"}, offer(1, "REGULAR")
changed(1, 315)
partial(2)
assert(send("tap", 315) == nil and send("accept") == nil and send("back").kind == "back")
local before = page.revision
finish()
assert(send("accept", nil, before) == nil and page.revision ~= before, "stale Select followed the highlight")
assert(page.swipe_rows and send("scroll", nil, nil, -3).rows == -3)
focus = 1
assert(send("accept") == nil, "Select used a different physical highlight")
focus = nil
assert(send("accept").kind == "accept")
expect_row(315, 1)
check_button(315, 1, false)
check_button(331, 2, true)

-- Reopening a story file can generate another offer for the same chapter.
-- A second viewer can still be looking at the previous confirmation.
do
    CONTRACTS[2].story, CONTRACTS[2].dossier = 1, "FILE"
    app.acts, app.offer = {"take","back"}, offer(2, "FIRST")
    changed(1, 315)
    local first = page.revision
    app.offer = offer(2, "SECOND")
    assert(send("accept") == nil and not page.open, "confirmed an unseen offer")
    changed(1, 315)
    assert(send("tap", 315, first) == nil and send("accept", nil, first) == nil)
    expect_row(315, 1)
    check_button(331, 2, true)

    local confirmation = page.revision
    job, phase, clock = table.clone(app.offer), "travel", 0
    job.deadline = job.c.minutes * 60
    app.page, app.acts = "accepted", {"job","bye"}
    changed(1, 315)
    assert(send("tap", 315, confirmation) == nil)
    expect_row(315, 1)
    expect_row(331, 2)

    -- The Close row becomes Abort when the accepted page times out.
    local accepted = page.revision
    seq += 1
    listener({target=321, kind="tap", app="contractor", revision=accepted,
        challenge=challenge, seq=seq, x=0.5, y=331/402})
    app.page, app.acts = "job", {"where","abort","bye"}
    assert(M.phone_action(menu, app, false) == nil and not page.open, "queued Close became Abort")
    changed(1, 331)
    assert(send("tap", 331, accepted) == nil, "old Close became Abort")
    expect_row(315, 1)
    expect_row(331, 2)
    expect_row(347, 3)
    assert(send("tap", 339) == nil, "gap between Abort and Close")
    job, phase = nil, nil
    assert(send("tap", 331) == nil and not page.open, "action survived job removal")
end
print("Contractor offer replacement, job handoff and Close versus Abort passed")
print("Contractor highlight hit reuse, scrolled layouts, action identity, vehicle and confirmation guards passed")

-- Exercise the real binding scanner. Only a matching capture can be cancelled.
do
    local held, writes = nil, 0
    vise.storage = {set = function() writes += 1 end}
    local function keys()
        local function require(name)
            assert(name == "contractor_link")
            return {down = function(code) return code == held end}
        end
-- INSERT KEYS
    end
    KEYS = keys()
    local function bind()
        app.page, app.sel, app.offer = "controls", 2, nil
        KEYS.pick(2)
        local _, acts = KEYS.rows()
        app.acts = acts
        compose()
        finish()
        local revision = arm()
        assert(page.back_only and page.key_capture and not page.swipe_rows)
        assert(send("tap", 125) == nil and send("down") == nil and send("accept") == nil)
        return revision
    end
    local r = bind()
    assert(KEYS.view(2).cap == "LET GO...")
    assert(KEYS.step(.3) == true, "request a repaint when the scanner arms")
    assert(KEYS.view(2).cap == "PRESS IT NOW" and KEYS.step(.01) == nil)
    compose()
    finish()
    arm()
    local cancel = send("back")
    assert(cancel and cancel.capture and not cancel.kind)
    assert(KEYS.step(.01, cancel.capture, cancel.confirm) == "set" and not KEYS.busy() and writes == 0)
    assert(#receipts == 1 and receipts[1].action_seq == seq, "cancel was not confirmed")
    assert(send("back") == nil and not page.open)
    local second = bind()
    assert(second > r and send("back", nil, r) == nil)
    KEYS.step(.3, cancel.capture, cancel.confirm)
    assert(KEYS.busy(), "old capture token cancelled a new binding")
    reported = 322
    assert(send("back") == nil and KEYS.busy() and not page.open)
    reported = 321
    arm()
    local other = send("back")
    held = 0x41
    KEYS.step(.02, other.capture, other.confirm)
    assert(KEYS.busy() and send("back") == nil, "interrupted physical key")
    held = nil
    assert(KEYS.step(.02, other.capture, other.confirm) == "set" and writes == 1)
    assert(KEYS.view(2).rows[2][2] == "A")
    bind()
    local again = send("back")
    assert(KEYS.step(.01, again.capture, again.confirm) == "set" and writes == 1)
    assert(KEYS.view(2).rows[2][2] == "A")
    bind()
    KEYS.step(.3)
    local clearing = send("back")
    held = 0x08
    assert(KEYS.step(.01, clearing.capture, clearing.confirm) == "set" and writes == 2)
    assert(KEYS.view(2).rows[2][2] == "NONE")
    assert(#receipts == 2, "a physical binding must not confirm Back")
    print("Contractor capture cancellation, no writes, ownership and physical precedence passed")
end

-- A fresh menu can already navigate back while the game's sprite budget
-- spreads its rows over several frames. No other key belongs to those pixels.
local function repaint()
    app.acts = table.clone(app.acts)
    compose()
end
local function probe()
    assert(M.phone_action(menu, app, false) == nil)
    challenge += 1
    listener({target=321, kind="probe", challenge=challenge})
    assert(M.phone_action(menu, app, false) == nil)
    return page and page.open and page.challenge == challenge
end
local function painting()
    assert(probe() and page.back_only, "first completed draw must enable only Back")
    return page.revision
end
M.BOXES = 1
PICTURE.boxes = function() return {20,55,2,2,0,0,0, 20,55,2,2,0,0,0} end
app.page, app.cat, app.acts, app.offer, app.sel = "work", nil, {"cat","cat","home"}, nil, 1
reported = 321
repaint()
rt.warm = tick + 1
real_step()
assert(not probe(), "warm-up is not a paint")
rt.warm = tick
Kit.state.skipped = true
real_step()
assert(not probe(), "a skipped draw has no current pixels")
Kit.state.skipped = false
real_step()
local back_revision = painting()
for _, kind in {"accept", "tap", "down", "tab_right"} do
    assert(send(kind, 111) == nil, "partial list accepted " .. kind)
end
local early = send("back")
assert(early.kind == "back" and type(early.confirm) == "function")
-- A Back sent in the last batch must not arrive on the completed list.
seq += 1
listener({target=321, kind="back", app="contractor", revision=back_revision,
    challenge=challenge, seq=seq})
finish()
assert(M.phone_action(menu, app, false) == nil, "queued Back escaped to full layout")
assert(page.open and not page.back_only and page.revision > back_revision)
assert(send("back", 0, back_revision) == nil)
expect_row(111, 1)

-- An earlier batch can finish after a new page has replaced its model.
repaint()
real_step()
local old_back = painting()
repaint()
real_step()
assert(not probe() and send("back", 0, old_back) == nil, "old generation admitted Back")
while rt.at <= #rt.boxes do
    real_step()
    assert(not probe(), "unrelated batch must not enable Back")
end
real_step()
assert(painting() > old_back)
reported = 322
assert(send("back") == nil and not page.open, "changed surface")
reported = 321
real_step()
painting()
assert(M.phone_action(menu, app, true) == nil and not page.open, "physical input must win")
real_step()
painting()
car = not car
assert(send("back") == nil and not page.open, "changed vehicle context")
car = not car
real_step()
painting()
phone.ent = 98
assert(send("back") == nil and not page.open, "changed phone")
phone.ent = 99
finish()
repaint()
CONFIG.picture, PICTURE.page = true, function() return true end
real_step()
assert(not probe(), "unavailable picture is not a draw")
CONFIG.picture = false
real_step()
painting()
fail_rect = true
clock, log, vise.native.handle_valid = 1, noop, no
real_step()
assert(not page.open and not probe() and rt.id == -1, "failed draw must revoke Back")
print("Contractor early Back, skipped frames, old batches, page changes and draw failure passed")
