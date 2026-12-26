//! ViceGarage's elected family script paints in UI-kit coordinates. Record its
//! actual layout, then route hits through the same buttons and confirmation flow.
use super::edit;

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "vicegarage_app_vicegarage.luau"
        || !source.starts_with("local MOD = \"ViceGarage\"\n")
        || !source.contains("\nlocal BUILD = 10  --")
        || !source.contains("\nlocal V = 1 ")
        || source.contains("ifruit_phone")
    {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function giveBack()",
        r#"local bound, handset = pcall(function() return require("ifruit_phone").bind(SELF) end)
if not bound then handset = { poll = function() end, close = function() end } end
local revision = 0
local layout = nil
local hits = {}
local function giveBack()
    handset.close()
    layout = nil"#,
    )?;
    // The plugin sends a fresh section when its rows or permissions change.
    for anchor in ["sections[p.mod] = p", "sections[p.mod] = nil"] {
        edit(&mut s, anchor, &format!("revision += 1\n    {anchor}"))?;
    }
    edit(
        &mut s,
        "local function listPage(s: any, all: { any })",
        r#"local function page()
    local level = if asking then "ask" elseif inside then "detail" else "list"
    return table.concat({revision, tab, level, if inside then inside.i else 0}, ":")
end

local function hit(x, y, w, h, kind, index)
    table.insert(hits, {x=x, y=y, right=x+w, bottom=y+h, kind=kind, index=index})
end

local function listPage(s: any, all: { any })"#,
    )?;
    edit(
        &mut s,
        "        x += w + 36",
        "        hit(x, 96, w, 40, \"tab\", one.mod)\n        x += w + 36",
    )?;
    edit(
        &mut s,
        "        box(y, tall, i == chosen)",
        r#"        box(y, tall, i == chosen)
        if r.change or hasPage(r) or selects(r) then
            hit(LEFT, y, WIDE, tall, "item", i)
        end"#,
    )?;
    edit(
        &mut s,
        "            taken += 30",
        r#"            hit(LEFT + WIDE - 54 - taken, y, 38, tall, "left", i)
            hit(LEFT + WIDE - 48, y, 38, tall, "right", i)
            taken += 30"#,
    )?;
    edit(
        &mut s,
        "local function head(t: string)",
        "local function head(t: string)\n    hit(LEFT - 12, 32, 48, 52, \"back\", nil)",
    )?;
    edit(
        &mut s,
        "            y += 160 + 28",
        r#"            hit(LEFT, y, WIDE, 160, "value", i)
            hit(x0 - 16, y + 80, x - x0, 60, "left", i)
            hit(x + 16, y + 80, x0 + wide - x, 60, "right", i)
            y += 160 + 28"#,
    )?;
    edit(
        &mut s,
        "            button(capital(clean(r.select)), y, i == row)",
        r#"            button(capital(clean(r.select)), y, i == row)
            hit(LEFT, y, WIDE, 86, "select", i)"#,
    )?;
    edit(
        &mut s,
        r#"    button("No", y + 116, not yes)"#,
        r#"    button("No", y + 116, not yes)
    hit(LEFT, y, WIDE, 86, "answer", true)
    hit(LEFT, y + 116, WIDE, 86, "answer", false)"#,
    )?;
    edit(
        &mut s,
        "local function paint()",
        "local function paint()\n    table.clear(hits)\n    layout = nil",
    )?;
    edit(
        &mut s,
        "else listPage(s, all) end",
        "else listPage(s, all) end\n    if s then layout = page() end",
    )?;
    edit(
        &mut s,
        "local function buttons()",
        r#"local keys = {"back", "accept", "up", "down", "left", "right", "tab_left", "tab_right"}
local function remote(s, all, r)
    if not layout or not s or layout ~= page() or surface < 0 or not phone
        or lost > 0 or not g.phone.is_open() or phoneInHand() ~= phone then
        handset.close()
        return
    end
    local action = handset.poll(surface, layout)
    if not action then return end
    for _, key in ipairs(keys) do
        if Input.held(key) or Input.pressed(key) then return end
    end
    if action.kind ~= "tap" then return action.kind end
    local x, y = action.x * (1080 * W / H), action.y * 1080
    -- A control painted inside a card takes priority over the card.
    for i = #hits, 1, -1 do
        local h = hits[i]
        if x >= h.x and x < h.right and y >= h.y and y < h.bottom then
            if h.kind == "back" then return "back" end
            if asking then
                if h.kind ~= "answer" or not r or not selects(r) then return end
                yes = h.index
                return "accept"
            elseif r then
                local what = things(r)[h.index]
                if what == "select" and h.kind == "select" then
                    row = h.index
                    return "accept"
                elseif what == "value" then
                    row = h.index
                    return h.kind
                end
            elseif h.kind == "tab" then
                for _, section in ipairs(all) do
                    if section.mod == h.index then tab = h.index return "switched" end
                end
            elseif s.rows[h.index] then
                at[tab] = h.index
                return if h.kind == "item" then "accept" else h.kind
            end
            return
        end
    end
end

local function buttons()"#,
    )?;
    edit(
        &mut s,
        "    if not s then\n        if back then close() end",
        r#"    local key = remote(s, all, r)
    if key == "switched" then return end
    if key == "back" then back = true
    elseif key == "accept" then accept = true
    elseif key == "left" or key == "right" then side = key
    elseif key == "up" then step = -1
    elseif key == "down" then step = 1 end
    if not s then
        if back then close() end"#,
    )?;
    edit(
        &mut s,
        "        if turn ~= 0 and #all > 1 then",
        r#"        if key == "tab_right" then turn = 1 elseif key == "tab_left" then turn = -1 end
        if turn ~= 0 and #all > 1 then"#,
    )?;
    Some(s)
}
