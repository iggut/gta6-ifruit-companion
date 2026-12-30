-- Exercise the installed delivery handler's event and dispatch blocks without
-- starting a job or touching game state. These share the offer key bindings.
local handlers = {}
local vise = { events = { on = function(k, f) handlers[k] = f end } }
-- INSERT LISTENERS
local function dispatch(want)
    -- INSERT DISPATCH
    return act
end
local function shortcut(id)
    handlers["vicehustling:action"]({id=id})
end
for id, expected in {order_accept="hand", order_decline="cancel"} do
    shortcut(id)
    handlers["ifruit:palmshift_search_v1"]("active")
    assert(dispatch("menu") == "menu" and dispatch() == nil)
    handlers["ifruit:palmshift_search_v1"]("active")
    shortcut(id)
    assert(dispatch() == nil and dispatch() == nil)
    shortcut(id)
    assert(dispatch() == expected and dispatch() == nil)
end

-- Use the original timer, completion and unload paths. A walk-up does not
-- have a map destination and queued requests do not run this timer.
local TPS, CONFIG, px, py = 43, {delivery_seconds=360}, 0, 0
local messages, unload, marker = {}, nil, true
local function say() end
local function customer_leave() end
local function mark(v) marker=v end
local job, pay, ride, at_spot, dirty, pack, turf
vise.on_unload=function(f) unload=f end
vise.events.emit=function(name,value)
    if name=="ifruit:trap_route_v1" then table.insert(messages,value) end
end
-- INSERT TIMER
-- INSERT END
-- INSERT UNLOAD
assert(#messages==0 and unload)
job={x=4,y=-3,left=43*65,who="Private",price=50}
tell_time()
assert(#messages==1 and messages[1].x==4 and messages[1].y==-3)
for k in messages[1] do assert(k=="x" or k=="y") end
job.walk={}
tell_time()
assert(messages[2]==false)
job.walk=nil
tell_time()
end_job("dropped","")
assert(messages[3].x==4 and messages[4]==false and job==nil and dirty)
unload()
assert(messages[5]==false and marker==false)
