-- SPDX-License-Identifier: GPL-3.0-or-later
-- Installed inside Palmshift RT 2.0.0. Only collect the current draw's
-- controls. Dispatch through the app's existing menu and account checks.
local function page_key()
    if not active or not attached or not rt or closing or (registration and registration.sent) then return nil end
    return table.concat({mode,origin,row,pos,focus,car,slot,cash,query,pricePercent,
        group,brand,order,lang,#list,garage[1],garage[2],tostring(owner),tostring(fav),
        tostring(budget),msg,tostring(fleet),tostring(stars[car]),tostring(issue),tostring(rawState),
        tostring(saleFocus),tostring(job),tostring(registration),tostring(registration and registration.ready),
        tostring(receipt)}, "|")
end
local function hit(x,y,w,h,key,index)
    local scale = 1206/1080
    table.insert(touch.boxes,{x*scale,y*scale,(x+w)*scale,(y+h)*scale,key,index})
end
-- Only read-only browsing and Back can wait for a slow game tick.
local function browsing()
    return mode=="grid" or mode=="filters" or mode=="search"
end
local function publish()
    local current=page_key()
    if not current then forget_touch() return end
    if touch.page~=current then
        forget_touch()
        touch.page=current
        touch.revision+=1
    end
    if not touch.sent or age-touch.sent>=0.25 then
        touch.sent=age
        pcall(vise.events.emit,"ifruit:palmshift_v1",{revision=touch.revision,browsing=browsing()})
    end
end
if vise.events and vise.events.on then
    pcall(vise.events.on,"ifruit:palmshift_input_v1",function(p)
        if type(p)=="table" and touch.page and not touch.pending and p.revision==touch.revision then
            touch.pending,touch.at=p,age
        end
    end)
end
local function read_touch()
    local p=touch.pending
    touch.pending=nil
    if not p then return end
    local expiry=if browsing() or p.key=="B" then 0.35 else 0.2
    if age-touch.at>=expiry or p.revision~=touch.revision or not touch.page or touch.page~=page_key()
        or not entity or handset()~=entity or not valid(entity) then return end
    local shown=get(entity)
    if shown~=rt and (confirmed or shown~=original) then forget_touch() return end
    for name,held in padHeld do if held or padEdges[name] then return end end
    local keys=vise.input
    if not keys.is_key_down then return end
    for _,k in {8,13,27,37,38,39,40,88} do if keys.is_key_down(k) then return end end
    if mode=="search" then
        for j=1,#alphabet do
            local c=string.byte(alphabet,j)
            local vk=if c==45 then 189 else c
            if keys.is_key_down(vk) or keys.just_pressed(vk) then return end
        end
    end
    if p.key~="tap" then return p.key end
    if type(p.x)~="number" or type(p.y)~="number" then return end
    for _,box in touch.boxes do
        if p.x>=box[1] and p.x<box[3] and p.y>=box[2] and p.y<box[4] then
            return box[5],box[6]
        end
    end
end
