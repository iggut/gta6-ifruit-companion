//! Use Palmshift's own controls, including the on-screen keyboard. In
//! particular a car card opens its details. It never performs a transaction.
use super::edit;
use sha2::{Digest, Sha256};

const BETA: &str = "131ffacdfef7c6e1f0fd6b822c1b047d7e6f5ca599c7ac286f344d6a682f3c71";
const PENGVIN: &str = "3db2b18a39b1e0ddd3e914e715e589933770c373d73918ac88e8af47d4639dd2";

// VISE permanently watches any key passed to just_pressed. ViceHustling
// interprets even a read of VK_OEM_4 ('[') as a request to block controls.
// With both scripts present only ask for X, preserving normal text entry.
pub(super) fn shared_keyboard(mut s: String) -> Option<String> {
    edit(
        &mut s,
        "vise.input.just_pressed(k)",
        "(k and vise.input.just_pressed(k))",
    )?;
    edit(&mut s, "press(0xDB,\"X\")", "press(nil,\"X\")")?;
    Some(s)
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "palmshift_rt.luau" {
        return None;
    }
    let scaled = match format!("{:x}", Sha256::digest(source.as_bytes())).as_str() {
        BETA => false,
        PENGVIN => true,
        _ => return None,
    };
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function clean()",
        r#"local gestures = {action_receipts=true}
local searchBox = {left=45,top=145,right=955,bottom=220}
local filterCount = 9
local okPhone, inputPhone, boxes = pcall(function()
    local sdk = require("ifruit_phone")
    return sdk.bind("palmshift_rt", gestures), sdk.layout()
end)
if not okPhone or not inputPhone or not inputPhone.step or not boxes then inputPhone = nil end
local layout
local function releaseTouch()
    if inputPhone then inputPhone.close() end
    layout = nil
end
local function clean()
    releaseTouch()"#,
    )?;
    edit(
        &mut s,
        "local function stop(reason)",
        "local function stop(reason)\n    releaseTouch()",
    )?;
    edit(
        &mut s,
        "local function input()",
        r#"local allowed = { up=true, down=true, left=true, right=true, accept=true, back=true,
    tab_left=true, tab_right=true, scroll=true, catalog_search=true }
local function pageKey(displayedMessage)
    if not inputPhone or not active or not attached or not rt or closing
        or (registration and registration.sent) then return nil end
    -- Revisions must track the specific vehicle, account, available actions
    -- and displayed prices. A changed quote invalidates even a held tap.
    return table.concat({mode, origin, row, pos, focus, car, slot, cash, query,
        group, brand, order, lang, #list, garage[1], garage[2], tostring(owner),
        tostring(fav), tostring(budget), displayedMessage or msg, tostring(fleet), tostring(stars[car]), tostring(issue),
        tostring(rawState), tostring(saleFocus), tostring(job), tostring(registration),
        tostring(registration and registration.ready), tostring(receipt)}, "|")
end
local function add(x,y,w,h,kind,index)
    if inputPhone then boxes.add(x,y,w,h,kind,index) end
end
local function hit(x,y,kind)
    local role,index=boxes.hit(x,y)
    if kind=="adjust_left" or kind=="adjust_right" then
        if mode=="grid" and index==-1 and (role=="left" or role=="right") then
            return "adjust",-1
        elseif mode=="filters" and role=="accept" and index and (index<=5 or index>=9) then
            return "adjust",index
        end
        return nil
    end
    return role,index
end
local function remote(blocked)
    if not inputPhone then return nil end
    if not layout or not entity or not valid(entity) or handset()~=entity then
        releaseTouch()
        return nil
    end
    local shown=get(entity)
    if shown~=rt and (confirmed or shown~=original) then releaseTouch() return nil end
    local i=vise.input
    if not i.is_key_down or not i.pad_is_down then releaseTouch() return nil end
    for _,key in {8,13,27,37,38,39,40,88} do
        if i.is_key_down(key) then blocked=true break end
    end
    for _,pad in {"A","B","X","DPAD_LEFT","DPAD_RIGHT","DPAD_UP","DPAD_DOWN"} do
        if i.pad_is_down(pad) then blocked=true break end
    end
    if mode=="search" then
        for k=1,#alphabet do
            local ch=string.sub(alphabet,k,k)
            local vk=if ch=="-" then 189 else string.byte(ch)
            if i.is_key_down(vk) or i.just_pressed(vk) then blocked=true break end
        end
    end
    gestures.catalog_search = if mode=="search" then searchBox else nil
    gestures.swipe_pages = mode=="grid" and #list>6
    gestures.swipe_values = if mode=="grid" then "on_page" else mode=="filters"
    gestures.swipe_rows = mode=="grid" or mode=="filters"
    if blocked and inputPhone.physical then
        return nil,nil,nil,inputPhone.physical(rt,layout,pageKey())
    end
    local key,index,_,confirm=inputPhone.step(rt,layout,pageKey(),blocked,allowed,hit)
    return key,index,confirm
end
local function input()"#,
    )?;
    // Keep the original physical sampling order, then dispatch through
    // the same menu handler. Its many early returns all reach one receipt.
    let start = s.find("local function input()")?;
    let body = s.find("    if registration and registration.sent then return end")?;
    let sample = s.get(start..body)?.to_owned();
    s.replace_range(
        start..body,
        "local function applyInput(back,yes,dx,dy,shortcut,key,index)\n",
    );
    // Fold direct taps into the local selection just before the original
    // handler runs. Keep typing, disabled rows, registration and Back intact.
    edit(
        &mut s,
        "    if registration and registration.sent then return end",
        r#"    if key then
        if key=="catalog_search" then
            if mode=="search" then
                query=index
                pos=1
                rebuild()
            end
            return
        end
        if key=="scroll" then
            if mode=="grid" and #list>0 then
                local column=(pos-1)%2
                local final=(#list-1)//2
                local line=if focus==-1 then -1 elseif focus==1 then final+1 else (pos-1)//2
                pos=math.min(#list,math.clamp(line+index,0,final)*2+column+1)
                focus=0
            elseif mode=="filters" then
                row=math.clamp(row+index,1,filterCount)
            end
            if layout~=pageKey() then inputPhone.scrolled() end
            return
        end
        if mode=="grid" then
            -- The Garage footer also uses the game's X shortcut. Only
            -- unaddressed tab actions are Previous or Next here.
            if not index and gestures.swipe_pages and (key=="tab_left" or key=="tab_right") then
                local nextPage=(pos-1)//6 + (if key=="tab_left" then -1 else 1)
                if nextPage>=0 and nextPage*6<#list then
                    pos=math.min(#list,nextPage*6+(pos-1)%6+1)
                    focus=0
                end
                return
            elseif index=="garage" then
                shortcut=true
            elseif index then
                focus=index>0 and 0 or index
                if index>0 then pos=index end
            elseif key=="down" and focus==0 and pos+2<=#list then
                pos+=2 return
            elseif key=="up" and focus==0 and pos>2 then
                pos-=2 return
            end
        elseif index then
            row=index
        end
        if key=="back" then back=true
        elseif key=="accept" then yes=true
        elseif key=="tab_right" then shortcut=true
        elseif key=="left" then dx=-1
        elseif key=="right" then dx=1
        elseif key=="up" then dy=-1
        elseif key=="down" then dy=1 end
    end
    if registration and registration.sent then releaseTouch() return end"#,
    )?;
    // Only the app's own X shortcuts, never another tick's game actions.
    let start = s.find(
        "    if mode==\"nativeBuy\" or mode==\"nativeSell\" then\n        local r=registration",
    )?;
    let end = s.find("local bg,card,ink,muted,mint=")?;
    let input = s.get(start..end)?;
    if input.matches("press(88,\"X\")").count() != 4
        || input.matches("press(0xDB,\"X\")").count() != 1
    {
        return None;
    }
    let input = input
        .replace("press(88,\"X\")", "shortcut")
        .replace("press(0xDB,\"X\")", "shortcut");
    let dispatch = r#"    local shortcut = if mode=="search" then press(0xDB,"X")
        elseif mode=="registered" or mode=="fleet" or mode=="grid" or mode=="details" then press(88,"X") else false
    local pressed = not not (back or yes or dx~=0 or dy~=0 or shortcut)
    local key,index,confirm,play=remote(pressed)
    if not pressed then play=nil end
    -- Closing the catalog releases the display inside stop().
    if confirm and key=="back" and mode=="grid" then confirm() confirm=nil end
    if play and back and mode=="grid" then play("back") play=nil end
    -- A refused action can replace just the footer with an error.
    local previous, displayedMessage = mode, msg
    applyInput(back,yes,dx,dy,shortcut,key,index)
    if confirm and layout~=pageKey() then confirm() end
    if play and layout~=pageKey(displayedMessage) then
        -- Typing and deleting characters are edits, not menu navigation.
        if previous=="search" and mode=="search" then
            if not back and (dx~=0 or dy~=0) then play("move") end
        elseif back then play("back")
        elseif yes or shortcut then play("select")
        else play("move") end
    end
end

"#;
    s.replace_range(start..end, &format!("{input}{sample}{dispatch}"));
    if scaled {
        // The price row and quote can change while the highlighted row,
        // account and catalog size all remain unchanged.
        edit(&mut s, "local filterCount = 9", "local filterCount = 10")?;
        edit(
            &mut s,
            "mode, origin, row, pos, focus, car, slot, cash, query,",
            "mode, origin, row, pos, focus, car, slot, cash, query, pricePercent,",
        )?;
        // The newer app samples face-button aliases and game bindings
        // before masking controls. Reuse that snapshot, including holds.
        edit(
            &mut s,
            r#"    for _,pad in {"A","B","X","DPAD_LEFT","DPAD_RIGHT","DPAD_UP","DPAD_DOWN"} do
        if i.pad_is_down(pad) then blocked=true break end"#,
            r#"    for pad,held in padHeld do
        if held or padEdges[pad] then blocked=true break end"#,
        )?;
    }
    // The footer is one left-aligned string. Measure the exact translated
    // prefixes in the same font as text(), leaving both spacers unassigned.
    edit(
        &mut s,
        r#"text("X  +     B  "..T("delete").."     A  OK",38,788,26,ink,551)"#,
        r#"local plus = "X  +"
        local b = plus.."     "
        local delete = b.."B  "..T("delete")
        local a = delete.."     "
        local legend = a.."A  OK"
        text(legend,38,788,26,ink,551)
        if inputPhone and type(D.measure) == "function" then
            local function advance(prefix)
                local ok, w = pcall(D.measure, prefix, 26, true)
                return if ok and type(w) == "number" then w else 0
            end
            local xEnd, bStart, bEnd = advance(plus), advance(b), advance(delete)
            local aStart, aEnd = advance(a), advance(legend)
            if 0 < xEnd and xEnd < bStart and bStart < bEnd and bEnd < aStart and aStart < aEnd and aEnd <= 551 then
                add(38,765,xEnd,80,"tab_right")
                add(38+bStart,765,bEnd-bStart,80,"back")
                add(38+aStart,765,aEnd-aStart,80,"accept")
            end
        end"#,
    )?;
    for (anchor, add) in [
        (
            "local function page()",
            r#"    if inputPhone then boxes.begin(D.width(),1080) end"#,
        ),
        (
            "local function button(i,y,label,value,h,selected)",
            r#"    if mode=="registered" then
        add(28,y,562,h or 78,if i==1 then "tab_right" else "back")
    elseif not (mode=="nativeBuy" and i==1 and registration and not registration.ready) then
        add(28,y,562,h or 78,"accept",i)
    end"#,
        ),
        (
            "local selected=(j==1)==native",
            r#"        if not selected then add(28+(j-1)*285,137,277,55,if j==1 then "left" else "right") end"#,
        ),
        (
            "local on=index==row",
            r#"        add(28,y,562,163,"accept",index)"#,
        ),
        ("    tabs(true)", r#"    add(340,968,250,48,"tab_right")"#),
        (
            "D.rect(28,135,562,55,if focus==-1 then mint else card)",
            // The right chevron follows the translated category name.
            // Treat the whole label after the left chevron as Next.
            r#"        add(28,135,52,55,"left",-1)
        add(80,135,207,55,"right",-1)
        add(287,135,303,55,"accept",-1)"#,
        ),
        (
            "local on=focus==0 and j==pos",
            r#"            add(x,y,275,220,"accept",j)"#,
        ),
        (
            "D.rect(28,901,562,61,if focus==1 then mint else card)",
            r#"        add(28,901,562,61,"tab_right","garage")"#,
        ),
        (
            "D.rect(x,y,61,72,if j==row then mint else card)",
            r#"            add(x,y,61,72,"tab_right",j)"#,
        ),
        (
            "D.round_rect(28,y,562,311,19,if row==j then mint else card)",
            r#"            add(28,y,562,311,"accept",j)"#,
        ),
        (
            "if owned() then footer=T(if stars[car] then \"favOff\" else \"favOn\",place(slot)) end",
            r#"            if msg=="" and not issue then
                add(28,1012,562,68,if owned() then "tab_right" else "right")
            end"#,
        ),
        (
            "if not ok then error(err) end\n    warm+=1",
            r#"    layout=pageKey()
    -- Keep typed letters out of the game even without a connected viewer.
    -- Only renew after drawing Search on our attached phone surface.
    if layout and mode=="search" and attached and entity==e then
        local shown=get(e)
        if shown==rt or (not confirmed and shown==original) then
            pcall(vise.events.emit,"ifruit:palmshift_search_v1","active")
        end
    end"#,
        ),
    ] {
        edit(&mut s, anchor, &format!("{anchor}\n{add}"))?;
    }
    edit(
        &mut s,
        "if not refreshAccount(dt) and attached and age>0.25 then input() end",
        "if not refreshAccount(dt) and attached and age>0.25 then input() else releaseTouch() end",
    )?;
    Some(s)
}
