-- SPDX-License-Identifier: GPL-3.0-or-later
-- Embed the locally installed script unchanged. Keep the harness outside
-- the original chunk's local variable budget. All dispatch stays in memory.
callbacks, commands, revision = {}, {}, 0
function noop() end
vise = {
    events = {
        on = function(topic, cb) callbacks[topic] = cb end,
        emit = function(topic, value)
            if topic == "ifruit:trap_v1" then revision = value.revision end
            if topic == "drug_cmd" then table.insert(commands, value) end
            return 1
        end,
    },
    native = {call = noop, handle_valid = function(ent) return ent == 11 end},
    input = {is_key_down = function(i) return i == physicalKey end},
    ui = {on_hud = noop}, log = noop, on_tick = noop, on_unload = noop,
}
-- INSERT_LOCAL_SCRIPT

function draw()
    rebuild()
    real_paint()
    q_at, q_wait, p_sel = #queue + 1, 0, sel
end
function step()
    tick += 1
    keys()
    inbox.ifruit.step()
end
function press(key, x, y, rev)
    callbacks["ifruit:trap_input_v1"]({key=key, revision=rev or revision, x=x, y=y})
end
CONFIG.real_phone, phone_out, phone_ent, rt, rt_ent = true, true, 11, 12, 11
open, kind, page, sel = true, 1, 1, 1
draw()
q_wait = 2
step()
assert(revision == 0)
q_wait = 0
step()
assert(revision == 1 and #commands == 0)
press("down")
-- A refresh of the same header must defer the press, never lose it.
q_wait = 2
step()
assert(sel == 1)
q_wait = 1
step()
assert(sel == 2)
draw()
step()
assert(revision == 2)
press("A", nil, nil, 1)
step()
assert(#commands == 0)
press("A")
q_wait = 2
step()
q_wait = 0
inbox.queue = {"Test;test;1;soon;100"}
step()
assert(#commands == 0)
draw()
step()
press("up")
physicalKey = CONFIG.key_down
step()
assert(sel == 3)
physicalKey = nil
draw()
step()
press("B")
rt_ent = 13
step()
assert(open)
rt_ent = 11
step()
press("B")
tick += 12
step()
assert(open)
press("tap", 190, 105)
step()
assert(page == 2)
draw()
step()
press("LB")
step()
assert(page == 1)
draw()
step()
press("tap", 1, 1)
step()
assert(#commands == 0)
press("tap", 320, (inbox.ifruit.list.y - 27 + 5) * 3)
press("A")
step()
assert(#commands == 1 and commands[1] == r_cmd[1])
draw()
step()
press("B")
kind = 2
step()
assert(open)
kind = 1
step()
press("B")
step()
assert(not open)
print("TRAP revision, physical priority, tabs, row dispatch, detach and Back passed")
