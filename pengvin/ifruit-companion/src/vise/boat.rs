//! Boat Hoes has its own tile and input loop, separate from the garage menu.
//! Add hits while painting and let the original button handler act on them.
use super::edit;

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "vicegarageboats_hoes.luau" {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function giveBack()",
        r#"local okHandset, handset = pcall(function() return require("ifruit_phone").bind("vicegarage_boathoes") end)
if not okHandset or not handset or not handset.step then handset = nil end
local layout, snapshot, version, hits, verified = nil, nil, 0, {}, false
local function release()
    if handset then handset.close() end
    layout = nil
end
local function giveBack()
    verified = false
    release()"#,
    )?;
    // The plugin republishes the list twice per second, even when unchanged.
    edit(
        &mut s,
        "        state = p",
        r#"        state = p
        if handset then
            local parts = { tostring(p.price) }
            for _, b in ipairs(p.boats) do
                table.insert(parts, string.format("%q%q%q%q%q", tostring(b.id), tostring(b.name),
                    tostring(b.place), tostring(b.why), tostring(b.marina)))
            end
            local key = table.concat(parts, "\0")
            if key ~= snapshot then snapshot, version = key, version + 1 end
        end"#,
    )?;
    edit(
        &mut s,
        "local function listPage()",
        r#"local function hit(y, h, index)
    if handset then table.insert(hits, { top = y, bottom = y + h, index = index }) end
end
local function listPage()"#,
    )?;
    for (anchor, extra) in [
        ("box(LEFT, y, WIDE, TALL, i == at)", "hit(y, TALL, i)"),
        (
            "box(LEFT, 146 + d, WIDE, 176, row == 1)",
            r#"if why == "" then hit(146 + d, 176, 1) end"#,
        ),
        (
            "box(LEFT, 346 + d, WIDE, 86, row == 2)",
            "if b.marina then hit(346 + d, 86, 2) end",
        ),
    ] {
        edit(&mut s, anchor, &format!("{anchor}\n    {extra}"))?;
    }
    edit(
        &mut s,
        "local function paint()",
        r#"local function pageKey()
    if not handset or not open or not state or since < SPLASH then return nil end
    if not page then return version .. ":list:" .. first end
    local b = state.boats[at]
    if not b or not b.id or not state.price then return nil end
    return table.concat({version, "detail", at, row, tostring(have[tostring(b.id)])}, ":")
end
local function paint()
    table.clear(hits)"#,
    )?;
    edit(
        &mut s,
        "if not show(paint) and since > 3 then",
        r#"local painted = show(paint)
    if painted then layout = pageKey() else release() end
    if not painted and since > 3 then"#,
    )?;
    edit(
        &mut s,
        r#"if type(g) ~= "table" or not g.available() then return end"#,
        r#"if type(g) ~= "table" or not g.available() then release() return end"#,
    )?;
    // The game's "shown" getter continues to return the underlying HUD
    // (35 on foot) even while this app owns the picture. Like
    // ViceGarage, check the hand here and let the host verify the attached
    // surface and its generation before it dispatches anything.
    edit(
        &mut s,
        "local function buttons()",
        r#"local allowed = { up = true, down = true, accept = true, back = true }
local function pick(x, y)
    x, y = x * (1080 * W / H), y * 1080
    if page and x >= LEFT - 12 and x < LEFT + 36 and y >= 42 and y < 94 then return "back" end
    if x < LEFT or x >= LEFT + WIDE or y >= 1080 then return nil end
    for _, h in ipairs(hits) do
        if y >= h.top and y < h.bottom then return "accept", h.index end
    end
end
local function remote()
    if not handset then return nil end
    if not layout or surface < 0 or not phone or not vise.gameui.phone.is_open()
        or phoneInHand() ~= phone then
        release()
        return nil
    end
    local shown = call("shown", "h,i32->i32", phone, 0)
    if shown ~= surface and (verified or before < 0 or shown ~= before) then
        release()
        return nil
    end
    if shown == surface then verified = true end
    local blocked = false
    for key in pairs(allowed) do
        if Input.held(key) or Input.pressed(key) then blocked = true break end
    end
    local key, i = handset.step(surface, layout, pageKey(), blocked, allowed, pick)
    if i then
        if page then row = i else at = i end
    end
    return key
end
local function buttons()
    local remoteKey = remote()
    local function pressed(key)
        return remoteKey == key or Input.pressed(key)
    end"#,
    )?;
    let (_, body) = source.split_once("local function buttons()")?;
    let (body, _) = body.split_once("\nev.on(")?;
    edit(&mut s, body, &body.replace("Input.pressed(", "pressed("))?;
    Some(s)
}
