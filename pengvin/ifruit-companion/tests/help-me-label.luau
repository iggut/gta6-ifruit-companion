-- Replay Help Me's Settings tile without a phone, physical input or dispatch.
local VERSION, clock, warned = "test", 0, {}
local SERVICES, units = {{key = "police", label = "Police"}}, {}
local page, hit, listeners = "stowed", 0, {}
local refuse = false
local function phone_open() return page ~= "stowed" end
local function log() end
local function play() end
local function service() error("unexpected service press") end
local p = {}
local g = {phone = p}
local vise = {
    gameui = g,
    events = {on = function(topic, callback) listeners[topic] = callback end},
    input = {just_pressed = function() return false end, pad_just_pressed = function() return false end},
}
-- INSERT TILE

local words, overrides, presses, watches, shown = {}, {}, {}, {}, {}
local first, found, forced, enables = true, false, false, 0
function g.text_set(id, text) words[id] = text return true end
function g.text_override(id, text) overrides[id] = text return true end
function g.text_clear(id) overrides[id] = nil end
function p.app_add() return 911 end
function p.app_poll() return hit end
function p.screen_state()
    return {home_active = page == "tile" or page == "home", focused_app_id = if page == "tile" then 911 else 0}
end
function p.select_watch(id, on) presses[id] = on or nil return true end
function p.select_poll(id)
    -- A missing field can never authorize the underlying Settings row.
    return if page == "911" and not found and id == ROWS[3].param then 1 else 0
end
function p.label_watch(id, on)
    if refuse and id == PLUGIN_ROW then
        assert(on, "a refused watch belongs to another listener")
        enables += 1
        return false
    end
    watches[id] = on or nil
    if id == PLUGIN_ROW then
        if on then enables += 1 else found = false end
    end
    return true
end
function p.label_show(id, word)
    if not watches[id] or (id == PLUGIN_ROW and not found) then return false end
    shown[id] = word
    return true
end
function p.label_rows(id, on)
    assert(id == PLUGIN_ROW)
    forced = on
    return true -- VISE accepts row forcing even if the label has no location.
end

local function tick(nextPage, missing)
    -- Settings writes the plug-in field only once per phone lifetime.
    if first and (nextPage == "911" or nextPage == "settings") then
        first, found = false, watches[0x22D8A919] == true and not missing
    end
    hit = if nextPage == "911" and page ~= "911" then 1 else 0
    page, clock = nextPage, clock + 0.1
    tile_tick()
end
local function ordinary()
    assert(not forced and not watches[OS_LINE] and not next(presses) and not next(overrides))
    assert((shown[PLUGIN_ROW] or PLUGIN_ROW) == PLUGIN_ROW and (shown[OS_LINE] or OS_LINE) == OS_LINE)
end
local function call()
    tick("tile")
    tick("911")
    assert(forced and words[shown[PLUGIN_ROW]] == "Ambulance", "911 lost the Ambulance label")
    assert(words[shown[OS_LINE]] == "Choose a service" and not tile_sent)
    for _, row in ROWS do assert(presses[row.param]) end
end
local function back()
    listeners["ifruit:native_back_v1"]({kind = "back"})
    tick("home")
    ordinary()
end
local function stow()
    tick("stowed")
    ordinary()
    assert(not next(watches) and enables == 1)
    first, found, enables = true, false, 0
end

tick("stowed") -- register
tick("home")
call()
back()
tick("settings")
ordinary()
tick("home")
call()
back()
stow()

tick("home")
tick("settings") -- ordinary Settings discovers the field before 911 ever has focus
ordinary()
tick("home")
call()
stow()

tick("home")
tick("tile")
for _ = 1, 18 do
    tick("911", true)
    assert(not forced, "911 exposed an unrenamed plug-in row")
end
back()
stow()
refuse = true
tick("home")
tick("tile")
for _ = 1, 10 do
    tick("911")
    assert(not forced and not watches[PLUGIN_ROW])
end
stow() -- no retry loop when the watch table is full
print("Help Me repeated calls, ordinary Settings, missing label and stow passed")
