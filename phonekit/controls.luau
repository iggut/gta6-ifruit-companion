-- SPDX-License-Identifier: GPL-3.0-or-later
-- Input is live only for the active session and the successfully drawn page.
local session, pending, lastReport, lastPage = 0, nil, -1, nil
local lastSeen = 0
local pingAt = 0
local okSDK, sdk = pcall(function() return require("ifruit_phone") end)
local handset = if okSDK and sdk then sdk.bind("ifruit.phone-kit") else nil
local keys = { A="a", B="b", accept="a", back="b", left="left", right="right", up="up", down="down", tap="tap" }
local keyboard = { [37]="left", [38]="up", [39]="right", [40]="down", [13]="a", [8]="b", [27]="b" }

local function disconnect()
    pending, lastPage = nil, nil
    if handset then handset.close() end
end

if not handset then
    vise.events.on("ifruit:kit_input_v1", function(msg)
        if type(msg) ~= "table" or not open_app or pending or not lastPage or msg.revision ~= lastPage then return end
        pending = {data=msg, at=vise.time.clock()}
    end)
end

local function remoteStep(blocked, now)
    local frame = frames[#frames]
    local rev = frame and frame.version
    if not rev or not rt.attached or rt.restoring or frame.session ~= session or now - lastSeen > 1.5 then
        disconnect()
        return
    end
    local input = nil
    if handset then
        if blocked then disconnect() return end
        local remote = handset.poll(rt.id, rev)
        if remote then
            input = {key=remote.kind, revision=rev}
            if remote.kind == "tap" then
                input.x, input.y = math.floor(remote.x * W), math.floor(remote.y * H)
            end
        end
    else
        if rev ~= lastPage or now - lastReport >= 0.2 then
            lastPage, lastReport = rev, now
            vise.events.emit("ifruit:kit_v1", {revision=rev})
        end
        local p = pending
        pending = nil
        if blocked then return end
        if p and now - p.at < 0.20 then input = p.data end
    end
    if not input or input.revision ~= rev or not keys[input.key] then return end
    local key = keys[input.key]
    if key == "tap" and (type(input.x) ~= "number" or type(input.y) ~= "number"
        or input.x < 0 or input.y < 0 or input.x >= W or input.y >= H) then return end
    to_host({t="touch",key=key,x=input.x,y=input.y,revision=rev,session=session})
end
