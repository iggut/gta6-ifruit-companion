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
