-- Exercise the split 0.20 and 0.23 modules through their normal public tick, including
-- the free-roam delay and the wait for the player to put away the phone.
local Notices = (function()
-- INSERT NOTICES
end)()
local Live = {clock=0, gen=gen, state=state, pending={}, next_msg_t=0, options={times=1}, say=say}
local modules = {
    real_garages_data = {lots={}, driver={price=0}},
    real_garages_core = Core,
    real_garages_game = {free_roam=function() return true end, bank=function() return 0 end},
    real_garages_models = {},
    real_garages_messages = Messages,
    real_garages_chat = Chat,
    real_garages_marv = {is=Marv.is, load=say, due=function() return {} end},
    real_garages_marvtexts = {},
    real_garages_versionlist = {},
    real_garages_live = Live,
    real_garages_facts = {},
    real_garages_notices = Notices,
    real_garages_lots = {},
    real_garages_books = {commit=function(t)
        if not commit(t) then return false end
        Live.state = state
        return true
    end},
}
local function require(name) return assert(modules[name], name) end
local Mail = (function()
-- INSERT MAIL
end)()
local sunshine, notice = Notices.sunshine, Notices.notice
local function deliver()
    if Live.clock == 0 then
        Mail.tick_messages()
        Mail.tick_free(10)
        Live.clock = 10
        if Chat.available() then
            phoneOpen = true
            Mail.tick_messages()
            assert(#state.msgs == 0 and #events == 0 and #notices == 0)
            phoneOpen = false
        end
    end
    Live.clock += 1
    Mail.tick_messages()
end
local function reload()
    Live.gen += 1
    Live.clock += 1
    Mail.tick_messages()
end
