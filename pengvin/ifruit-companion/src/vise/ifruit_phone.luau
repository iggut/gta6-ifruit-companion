-- Local to an app's VM. All coordinates refer to the streamed handset.
-- The app calls poll once per active menu tick and close on every exit.
local API = {}
function API.bind(name)
    local target, page, challenge, revision = -1, nil, 0, 0
    local inbox, seq, age, reply = {}, 0, 0, false
    local function report(open)
        if challenge ~= 0 then
            pcall(vise.events.emit, "ifruit:page_v1", {
                app = name, target = target, challenge = challenge, revision = revision, open = open,
            })
        end
    end
    local function close()
        if target >= 0 then report(false) end
        target, page, challenge, seq, reply = -1, nil, 0, 0, false
        table.clear(inbox)
    end
    local function receive(d)
        if type(d) ~= "table" or type(d.challenge) ~= "number" then return end
        if d.kind == "probe" and d.target == target and target >= 0 then
            if challenge ~= d.challenge then
                challenge, seq = d.challenge, 0
                table.clear(inbox)
            end
            age, reply = 0, true
        elseif challenge ~= 0 and d.challenge == challenge and d.app == name
            and d.target == target and d.revision == revision and type(d.seq) == "number"
            and d.seq > seq and #inbox < 4 then
            seq = d.seq
            table.insert(inbox, d)
        end
    end
    pcall(vise.events.on, "ifruit:handset_v1", receive)
    local function poll(rt, token)
        if type(rt) ~= "number" or rt < 0 or token == nil then
            if target >= 0 then close() end
            return nil
        end
        if target ~= rt then close() end
        if target ~= rt or token ~= page then
            target, page, revision, reply = rt, token, revision + 1, true
            table.clear(inbox)
        end
        age += 1
        if age > 45 then
            challenge = 0
            table.clear(inbox)
        end
        if reply then
            reply = false
            report(true)
        end
        if #inbox > 0 then return table.remove(inbox, 1) end
        return nil
    end
    return { poll = poll, close = close }
end
return API
