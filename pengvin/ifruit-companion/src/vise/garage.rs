//! ViceGarage's elected family script paints in UI-kit coordinates. Record its
//! actual layout, then route hits through the same buttons and confirmation flow.
use super::edit;
use sha2::{Digest, Sha256};

// The three providers ship the same script after the first three lines.
// Preserve those lines: the script uses MOD to elect the active provider.
fn shared_body<'a>(path: &str, source: &'a str) -> Option<&'a str> {
    let name = match path {
        "vicegarage_app_vicegarage.luau" => "ViceGarage",
        "vicegarage_app_vicegarageboats.luau" => "ViceGarageBoats",
        "vicegarage_app_vicegaragepics.luau" => "ViceGaragePics",
        _ => return None,
    };
    let slug = name.to_ascii_lowercase();
    let header = format!(
        "local MOD = \"{name}\"\n\
         local ICON = \"vicegarage_app/{slug}.png\"\n\
         local SPLASH = \"vicegarage_app/{slug}_splash.png\"\n"
    );
    source.strip_prefix(&header)
}

pub(super) fn supported(path: &str, source: &str) -> bool {
    const BUILD_10: &str = "94a78c9461e9082a2c70991d7f3cb5e742ad8a0f32825dadf647cef565817f6b";
    shared_body(path, source)
        .is_some_and(|body| format!("{:x}", Sha256::digest(body.as_bytes())) == BUILD_10)
}

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if !supported(path, source) {
        return None;
    }
    let mut s = source.to_owned();
    edit(
        &mut s,
        "local function giveBack()",
        r#"local gestures = {swipe_pages = false, swipe_rows = true}
local bound, handset = pcall(function() return require("ifruit_phone").bind(SELF, gestures) end)
if not bound then handset = { poll = function() end, close = function() end } end
local revision = 0
local layout = nil
local hits = {}
local verified = false
local function giveBack()
    verified = false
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
    -- Select depends on the current highlight. Row taps also depend on
    -- which part of the list was visible when the press began.
    local focus = if asking then tostring(yes) elseif inside then row else at[tab]
    return table.concat({revision, tab, level, if inside then inside.i else 0, focus, first[tab] or 1}, ":")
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
    // Match the provider's physical Back during startup. Assign the token
    // only after painting, separately for the splash and empty section list.
    let splash_end = "return\n    end\n    local s, all, r = now()\n    if not s then";
    edit(
        &mut s,
        splash_end,
        &format!("layout = \"splash\"\n        {splash_end}"),
    )?;
    edit(
        &mut s,
        "else listPage(s, all) end",
        "else listPage(s, all) end\n    layout = if s then page() else \"loading\"",
    )?;
    edit(
        &mut s,
        "local function buttons()",
        r#"local keys = {"back", "accept", "up", "down", "left", "right", "tab_left", "tab_right"}
local function remote(s, all, r)
    local waiting = layout == "splash" or layout == "loading"
    local current = if splashing() then "splash" elseif not s then "loading" else page()
    if not layout or (not waiting and layout ~= current) or surface < 0 or not phone
        or lost > 0 or not g.phone.is_open() or phoneInHand() ~= phone then
        handset.close()
        return
    end
    for _, key in ipairs(keys) do
        if Input.held(key) or Input.pressed(key) then handset.close() return end
    end
    local shown = call("shown", "h,i32->i32", phone, 0)
    if shown ~= surface and (verified or before < 0 or shown ~= before) then
        handset.close()
        return
    end
    if shown == surface then verified = true end
    -- Between startup pages wait for the next paint. Polling the new token
    -- flushes old actions without discarding the live surface challenge.
    if waiting and layout ~= current then return end
    -- On a list, the painted arrows take precedence over tab navigation.
    gestures.swipe_pages = not waiting and s ~= nil and r == nil and #all > 1
    gestures.swipe_values = not waiting and not asking and s ~= nil and "on_page"
    local action = handset.poll(surface, layout, waiting)
    if not action then return end
    if waiting then return if action.kind == "back" then "back" else nil end
    if action.kind == "scroll" then
        if asking then yes = action.rows < 0
        elseif r then row = math.clamp(row + action.rows, 1, math.max(1, #things(r)))
        else at[tab] = math.clamp(at[tab] + action.rows, 1, math.max(1, #s.rows)) end
        if page() ~= layout then handset.scrolled() end
        return "switched"
    end
    local adjusting = action.kind == "adjust_left" or action.kind == "adjust_right"
    if not adjusting and action.kind ~= "tap" then return action.kind end
    local turn = if adjusting and gestures.swipe_pages
        then (if action.kind == "adjust_left" then "tab_right" else "tab_left") else nil
    local x, y = action.x * (1080 * W / H), action.y * 1080
    -- A control painted inside a card takes priority over the card.
    for i = #hits, 1, -1 do
        local h = hits[i]
        if x >= h.x and x < h.right and y >= h.y and y < h.bottom then
            if adjusting then
                -- Never turn a drag on a button into a purchase or a
                -- change to the previously highlighted setting.
                if not gestures.swipe_values or asking or h.kind == "back" then return end
                if h.kind == "tab" then return turn end
                if r then
                    if things(r)[h.index] ~= "value" then return end
                    row = h.index
                else
                    local one = s.rows[h.index]
                    if not one or not one.change or one.slider then return turn end
                    at[tab] = h.index
                end
                return if action.kind == "adjust_left" then "left" else "right"
            end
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
    return turn
end

local function buttons()"#,
    )?;
    edit(
        &mut s,
        r#"if Input.pressed("back") then close() end"#,
        r#"if Input.pressed("back") or remote(nil, nil, nil) == "back" then close() end"#,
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

#[cfg(test)]
mod tests {
    use super::{adapt, shared_body, supported};

    #[test]
    #[ignore = "requires IFRUIT_LUAU and IFRUIT_VISE_TEST_MODS with ViceGarage, Boats and Pics"]
    fn installed_vicegarage_startup() {
        use std::{env, fs, os::unix::fs::DirBuilderExt, path::PathBuf, process::Command};

        let mods = PathBuf::from(env::var_os("IFRUIT_VISE_TEST_MODS").unwrap());
        let luau = env::var_os("IFRUIT_LUAU").unwrap();
        let stage = env::temp_dir().join(format!("ifruit-garage-startup-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&stage).unwrap();
        for (id, path) in [
            ("vicegarage", "vicegarage_app_vicegarage.luau"),
            ("vicegarage-boats", "vicegarage_app_vicegarageboats.luau"),
            ("vicegarage-pics", "vicegarage_app_vicegaragepics.luau"),
        ] {
            let source = super::super::read(&mods.join(id).join("scripts").join(path)).unwrap();
            let app = adapt(path, &source.replace("\r\n", "\n")).unwrap();
            let exercise = include_str!("../../tests/garage.luau")
                .replace("-- INSERT SDK", super::super::MODULE)
                .replace("-- INSERT GARAGE", &app);
            let script = stage.join(path);
            fs::write(&script, exercise).unwrap();
            let result = Command::new(&luau).arg(&script).status();
            fs::remove_file(script).unwrap();
            assert!(result.unwrap().success(), "{id}");
        }
        fs::remove_dir(stage).unwrap();
    }

    #[test]
    fn shared_script_requires_matching_metadata_and_known_body() {
        let path = "vicegarage_app_vicegarageboats.luau";
        let source = concat!(
            "local MOD = \"ViceGarageBoats\"\n",
            "local ICON = \"vicegarage_app/vicegarageboats.png\"\n",
            "local SPLASH = \"vicegarage_app/vicegarageboats_splash.png\"\n",
            "local BUILD = 10  -- changed script\nlocal V = 1 ",
        );
        assert_eq!(
            shared_body(path, source),
            Some("local BUILD = 10  -- changed script\nlocal V = 1 ")
        );
        assert!(shared_body("vicegarage_app_vicegaragepics.luau", source).is_none());
        assert!(shared_body("vicegarageboats_hoes.luau", source).is_none());
        for field in [
            "ViceGarageBoats",
            "vicegarageboats.png",
            "vicegarageboats_splash.png",
        ] {
            assert!(shared_body(path, &source.replace(field, "other")).is_none());
        }
        assert!(!supported(path, source));
    }
}
