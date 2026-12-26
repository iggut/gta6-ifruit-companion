//! VI-Stance uses the same VM as its F6 panel. Collect only the handset
//! controller's hit rectangles, keeping the keyboard and panel independent.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn supported(path: &str, source: &str) -> bool {
    path == "lib/vise_stance_app.luau"
        && format!("{:x}", Sha256::digest(source.as_bytes()))
            == "25258f8ed88459033a7179d0a99a84608deb8f5afb8b935186195b14f840eca3"
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "    local function phone_detach()",
        r#"    local linked, remote, rects = pcall(function()
        local sdk = require("ifruit_phone")
        return sdk.bind("vi_stance"), sdk.layout()
    end)
    if not linked or not remote or not remote.step or not rects then remote = nil end
    local drawn, collecting, verified
    local function forget()
        if remote then remote.close() end
        drawn, collecting = nil, false
    end
    local function token()
        if not remote or not app.open or app.mode ~= "phone" or app.page ~= "home"
            or not phone.on or phone.rt < 0 or clock < app.splash_until then return nil end
        local air = state and state.air
        local sel = app.sel.home
        return table.concat({phone.on, app.part, sel[1], sel[2], tostring(ready()),
            tostring(state and state.generation), tostring(state and state.plate),
            tostring(state and state.bike), tostring(air and air.rigid), tostring(air and air.mask),
            tostring(air and air.automatic), tostring(air and air.order), tostring(air and air.staticSlot),
            tostring(clock < app.confirm_erase)}, "|")
    end
    local function button(x,y,w,h,r,c)
        if collecting then rects.add(x,y,w,h,"accept",{r,c or 1}) end
    end
    local keys = { up=UP, down=DOWN, left=LEFT, right=RIGHT, accept=ACCEPT, back=BACK }
    local allowed = { up=true, down=true, left=true, right=true, accept=true, back=true }
    local function gesture(blocked,rows,sel,press,fire)
        if not remote or not drawn then return nil end
        if blocked or not phone_is_open() or phone_entity() ~= phone.on then forget() return nil end
        local ok, shown = call("HUD::_GET_ENTITY_RENDER_TARGET_ID", "h,i32->i32", phone.on, 0)
        if not ok or (shown ~= phone.rt and (verified or phone.was < 0 or shown ~= phone.was)) then
            forget()
            return nil
        end
        if shown == phone.rt then verified = true end
        local kind, where, ms = remote.step(phone.rt,drawn,token(),false,allowed,rects.hit)
        if not kind then return nil end
        if where then
            local r, c = where[1], where[2]
            local row = rows[r]
            if not row or (row.items and not row.items[c]) then return nil end
            if ms > 0 and row.kind ~= "presets" then return nil end
            sel[1],sel[2] = r,c
        end
        local k = keys[kind]
        if k == ACCEPT or k == BACK then press[k] = true
        elseif k then fire[k] = true end
        return ms
    end
    local function phone_detach()
        verified = false
        forget()"#,
    )?;
    edit(
        &mut s,
        "        held = s\n\n        if clock < app.splash_until then",
        r#"        local physical = hold ~= nil or key_rep ~= nil or table.find(s,true) ~= nil or table.find(held,true) ~= nil
        held = s

        if clock < app.splash_until then"#,
    )?;
    edit(
        &mut s,
        "        local sel = sel_of(app.page)",
        r#"        local sel = sel_of(app.page)
        local remoteMs = gesture(physical,rows,sel,press,fire)"#,
    )?;
    // The game handles physical holds as usual. The authenticated release
    // already includes the duration of a stationary touch on this same page.
    edit(
        &mut s,
        "                elseif it.hold then",
        r#"                elseif it.hold and remoteMs ~= nil then
                    if remoteMs >= HOLD_SAVE * 1000 then it.hold() else it.act() end
                elseif it.hold then"#,
    )?;
    edit(
        &mut s,
        "                if row.rep then",
        "                if row.rep and remoteMs == nil then",
    )?;
    edit(
        &mut s,
        "            box(bx, y, bw, h, 18 * s, if it.active",
        r#"            button(bx,y,bw,h,1,i)
            box(bx, y, bw, h, 18 * s, if it.active"#,
    )?;
    edit(
        &mut s,
        "                local h = 56 * s",
        r#"                local h = 56 * s
                button(kx+10*s,y,kw-20*s,h,r)"#,
    )?;
    edit(
        &mut s,
        "                draw_key(kx, y, kw, kh, s, row, chosen, down)",
        r#"                button(kx,y,kw,kh,r)
                draw_key(kx, y, kw, kh, s, row, chosen, down)"#,
    )?;
    edit(
        &mut s,
        "                local ok, err = pcall(draw_page, 0, 0, Draw.width(), 1080)",
        r#"                collecting = token() ~= nil
                if collecting then rects.begin(Draw.width(),1080) end
                local ok, err = pcall(draw_page, 0, 0, Draw.width(), 1080)
                if ok and collecting then drawn = token() else forget() end
                collecting = false"#,
    )?;
    edit(
        &mut s,
        "                app.mode = \"screen\"",
        "                forget()\n                app.mode = \"screen\"",
    )?;
    edit(
        &mut s,
        "        if not vise.native.available() then\n            return",
        "        if not vise.native.available() then\n            forget()\n            return",
    )?;
    Some(s)
}
