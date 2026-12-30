//! Flatbed Bros 2026.12.29-5.pengvin.1. Only the staged phone script is
//! adapted. Its native order bridge and notification script remain untouched.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) fn adapt(path: &str, source: &str) -> Option<String> {
    if path != "flatbed_bros.luau"
        || format!("{:x}", Sha256::digest(source.as_bytes()))
            != "ff11f52cea67b56d5834f846154fa57280b1aa1f68db7c2e83c8e68d03bbc30c"
    {
        return None;
    }
    let mut s = source.to_owned();
    let forced = "local forced = rt.draws < WARM_DRAWS or drawn_sig == nil";
    edit(
        &mut s,
        forced,
        &format!("{forced} or (touch.remote and touch.remote.needs_paint())"),
    )?;
    let start = "local function draw_rows_region(p, rows, top_y, bottom_y)";
    edit(
        &mut s,
        start,
        &format!("{}\n{start}", include_str!("flatbed_layout.luau")),
    )?;
    let row = "draw_row(r, screen_y, i == p.selected and r.action ~= nil)";
    edit(
        &mut s,
        row,
        &format!(
            r#"{row}
            if touch.remote and r.action then
                local first, last = math.max(top_y, screen_y), math.min(bottom_y, screen_y + h)
                touch.layout.add(0, first, W, last - first, "accept", i)
            end"#
        ),
    )?;
    edit(
        &mut s,
        "local function draw_ui(dt)",
        "local function draw_ui(dt)\n    touch.begin()",
    )?;
    edit(
        &mut s,
        "-- Header\n\tui_rect",
        "touch.header(p)\n    -- Header\n\tui_rect",
    )?;
    edit(
        &mut s,
        "-- Footer\n\tui_rect",
        "touch.capture(p)\n    -- Footer\n\tui_rect",
    )?;
    edit(
        &mut s,
        "local function close_app(reason)",
        "local function close_app(reason)\n    touch.close()",
    )?;
    let handler = "local function handle_page_input(p, pad)";
    edit(
        &mut s,
        handler,
        &format!("{}\n{handler}", include_str!("flatbed.luau")),
    )?;
    let anchor = "if p.name == \"rename\" then\n\t\thandle_rename_input";
    edit(
        &mut s,
        anchor,
        &format!("if touch.dispatch(p, input) then return end\n\t{anchor}"),
    )?;
    // The folder may deliver Enter and app_poll in the same tick.
    edit(
        &mut s,
        "handle_page_input(p, pad)\n\tend",
        "if not polled then handle_page_input(p, pad) end\n\tend",
    )?;
    Some(s)
}
