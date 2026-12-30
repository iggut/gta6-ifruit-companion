-- Real Garages VI's ledger, messages, chat, notices and delivery run in memory.
local Core = (function()
-- INSERT CORE
end)()
local Messages = (function()
-- INSERT MESSAGES
end)()
local function require(name)
    assert(name == "real_garages_messages")
    return Messages
end
local msg_ctx = {lots = {}}
local Marv = {is = function() return false end}
local function render_msg(rec) return Messages.render(rec, msg_ctx) end
local function say() end
local function picture() return nil end

local function replay(mode)
    local clock, gen, state = 30, 1, Core.new()
    if mode == "muted" then state.texts = "none" end
    local function commit(nextState)
        if mode == "commit_failed" then return false end
        state = nextState
        return true
    end
    local events, notices, bubbles, filed = {}, {}, 0, 0
    local phoneOpen = false
    local vise = {
        log = say,
        events = {emit = function(topic, payload)
            if mode == "bus_error" then error("offline") end
            table.insert(events, {topic, payload})
        end},
        gameui = {
            available = function() return true end,
            phone = {
                app_dot = if mode == "legacy" then nil else say,
                contact_add = function() return 32 end,
                is_open = function() return phoneOpen end,
                contact_poll = say,
            },
            picture_load = say,
            notice = function(kind, title, body)
                table.insert(notices, {kind, title, body})
                if mode == "refused" or (mode == "tip" and kind == "card") then return false end
                return 17
            end,
        },
        native = {
            resolve = function() return true end,
            call = function(name)
                if name == "VISE::_SMS_CLEAR_THREAD" then return true end
                if name == "VISE::_SMS_POLL_REPLY" then return 0 end
                if name == "VISE::_SMS_SEND" then filed += 1 return filed end
                if name == "VISE::_PHONE_NOTIFY" then
                    bubbles += 1
                    if mode == "card" or mode == "tip" or mode == "refused" then return 0 end
                    return 33
                end
                error("unexpected native " .. name)
            end,
        },
    }
    if mode == "no_bus" then vise.events = nil end
    local Chat = (function()
-- INSERT CHAT
    end)()
-- INSERT DRIVER

    local intro = Messages.due(state, msg_ctx)[1]
    assert(intro.id == "intro" or intro.id == "house")
    deliver(intro)
    if mode == "commit_failed" then
        assert(#state.msgs == 0 and #events == 0 and #notices == 0 and bubbles == 0)
        return
    end
    local rec = Core.msg(state, intro.id)
    if mode == "muted" then
        assert(rec.read == "r", "the game still files the message")
        reload()
        assert(#events == 0 and #notices == 0 and bubbles == 0, "muted texts must stay silent")
        return
    end
    assert(rec.read == "u")
    local msg = render_msg(rec)
    assert(msg.preview ~= msg.text)
    local expect = mode ~= "refused" and mode ~= "no_bus" and mode ~= "bus_error"
    if expect then
        assert(#events == (if mode == "bubble" then 2 else 1), "one sound only on accepted SMS")
        assert(events[1][1] == "ifruit:notice_v1")
        if mode == "bubble" then
            assert(events[2][1] == "ifruit:sound_v1" and events[2][2].cue == "message")
        end
        local payload = events[1][2]
        assert(payload.duration_ms == 8000)
        assert(payload.name == Messages.from.name and payload.id == "marv" and payload.body == msg.preview)
    else
        assert(#events == 0)
    end
    assert(bubbles == (if mode == "legacy" then 0 else 1))
    if mode == "card" or mode == "legacy" then
        assert(#notices == 1 and notices[1][1] == "card" and notices[1][3] == msg.preview)
    elseif mode == "tip" or mode == "refused" then
        assert(#notices == 2 and notices[1][1] == "card" and notices[2][1] == "tip")
    else
        assert(#notices == 0)
    end
    -- Existing messages, save reloads, vehicle cards and call refusals stay local.
    deliver(intro)
    reload()
    if mode ~= "legacy" then assert(filed == 2 * #Messages.bubbles(msg.text, 240)) end
    sunshine("Vehicle returned")
    notice("Use Messages")
    assert(#events == (if mode == "bubble" then 2 elseif expect then 1 else 0))
    assert(Core.msg(state, intro.id).read == "u")
end
for _, mode in {"bubble", "card", "tip", "legacy", "refused", "commit_failed", "no_bus", "bus_error"} do
    replay(mode)
end
if Messages.filed_as then replay("muted") end
print("Marv SMS bubbles, fallback cards and tips, failed delivery and silent history passed")
