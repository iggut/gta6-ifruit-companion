-- Exercise the installed screen's sprite batching and the real handset SDK.
local listener, page, draws, target = nil, nil, 0, 35
-- PengVIn keeps reporting the phone's stock ID even when the host has
-- observed the script attaching surface 321.
local reported = 35
local vise = {
    events = {
        on = function(_, f) listener = f end,
        emit = function(_, value) page = value end,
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
listener({target=321, kind="probe", challenge=42})
frame(false)
assert(draws == 2)
listener({target=321, kind="repaint"})
frame(true)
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
local function send(kind, y, revision)
    seq += 1
    listener({target=321, kind=kind, app="contractor", revision=revision or page.revision,
        challenge=challenge, seq=seq, x=0.5, y=(y or 0)/402})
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
end
local old = arm()
partial(2)
assert(send("accept") == nil and send("tap", 90) == nil)
expect_row(111, 1)
assert(page.revision == old and send("back").kind == "back")
reported = 322
assert(send("tap", 111) == nil)
reported, rt.was = 35, -1
assert(send("tap", 111) == nil)
reported, rt.was = 321, 35
expect_row(111, 1)
-- An implementation that reports direct attachments must never fall
-- back to a stock reading after the surface has been replaced.
reported = 35
assert(send("tap", 111) == nil)
reported, focus = 321, 1
assert(send("tap", 111) == nil)
focus = nil
changing = true
assert(send("tap", 111) == nil and not page.open)
changing = false
finish()
old = arm()

-- The action array can stay the same while the enabled state or identity changes.
local function changed(row)
    partial(row)
    assert(not page.open and send("tap", 111) == nil)
    finish()
    local revision = arm()
    assert(revision > old and send("tap", 111, old) == nil)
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
    CONTRACTS[i] = {code="FILE", minutes=8, armour=0, heat=0, note={}}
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
draw_confirm = function()
    band(92, 196)
    page_rows(113, {"ACCEPT CONTRACT", "BACK"})
end
app.page, app.acts, app.offer = "confirm", {"take","back"}, {index=2}
changed(1)
partial(2)
assert(send("tap", 115) == nil and send("accept") == nil and send("back").kind == "back")
finish()
expect_row(115, 1)
print("Contractor highlight hit reuse, scrolled layouts, action identity, vehicle and confirmation guards passed")
