-- Exercise the installed screen's sprite batching and the real handset SDK.
local listener, page, draws, target = nil, nil, 0, 35
local vise = {
    events = {
        on = function(_, f) listener = f end,
        emit = function(_, value) page = value end,
    },
    native = {call = function(_, signature, id)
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
assert(M.phone_bind())
local function no() return false end
KEYS = {busy=no}
local menu = {is_open=function() return true end, changing=no, in_car=no}
phone = {out=true, ent=99}
shown, painted = {}, gen
app = {page="contracts", acts=shown}
rt.id, rt.ent, rt.gen, rt.all_at = 321, 99, gen, 900
rt.boxes = {1,2,3,4,5,6,7, 20,55,2,2,0,0,0}
rt.at = #rt.boxes + 1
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
