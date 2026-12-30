//! Route one TRAP text reply through ViceHustling's normal order handler.
use super::edit;
use sha2::{Digest, Sha256};

pub(super) const PATH: &str = "drug_orders.luau";

pub(super) fn adapt(path: &str, input: &str) -> Option<String> {
    // ViceHustling 1.7.1-pengvin.1. The orders script owns the live offer.
    if path != PATH
        || format!("{:x}", Sha256::digest(input.as_bytes()))
            != "9cd4fb2a395b279f9348ff5b803940c85fee36729fee085ba6e0c3f4d8a2a54c"
    {
        return None;
    }
    let mut s = input.to_owned();
    // Check the same eligibility as run_offers, after the original menu
    // and keyboard paths. Never publish to the shared physical input bus.
    edit(
        &mut s,
        "    return act\nend\n\nlocal function act_on(act)",
        r#"    if quiet.ifruit and offer then
        if dealing and have_pos and tick >= quiet.till and #queue + (busy and 1 or 0) < CONFIG.orders_max then
            local choice = quiet.ifruit.step(offer, offer.who, offer.line, math.ceil(offer.left / TPS), act ~= nil)
            if act == nil then
                if choice == "accept" then return "yes"
                elseif choice == "decline" then return "no"
                elseif choice == "later" then return "later|" .. CONFIG.later_hours end
            end
        else quiet.ifruit.close() end
    end
    return act
end

local function act_on(act)"#,
    )?;
    edit(
        &mut s,
        "    run_offers()\n    if post.on then",
        "    run_offers()\n    if quiet.ifruit and not offer then quiet.ifruit.close() end\n    if post.on then",
    )?;
    edit(
        &mut s,
        "    if not CONFIG.enabled then\n        return",
        "    if not CONFIG.enabled then\n        if quiet.ifruit then quiet.ifruit.close() end\n        return",
    )?;
    edit(
        &mut s,
        "pcall(vise.on_unload, function()\n    if GR_ok then",
        "pcall(vise.on_unload, function()\n    if quiet.ifruit then quiet.ifruit.close() end\n    if GR_ok then",
    )?;
    // Subscribe last so all original handlers have priority. Use the
    // script's private timer state to avoid another persistent register.
    s.push_str(
        r#"
do
    local ok, handler = pcall(function() return require("ifruit_phone").offer("TRAP") end)
    if ok and type(handler) == "table" and type(handler.step) == "function" and type(handler.close) == "function" then
        quiet.ifruit = handler
    end
end
"#,
    );
    Some(s)
}

pub(super) const DROPOFF: &str = "drug_dropoff.luau";

// PengVIn emits action IDs independently of the game's input mask. Drain
// both consumers' private shortcut buffers when Palmshift drew Search.
// Sample at consumption, not in the event callback (either event can arrive
// first). The marker expires on the same tick, even if Palmshift unloads.
// Leave explicit menu commands in 'want' and the original timers alone.
fn guard(mut s: String, hits: &str, anchor: &str) -> Option<String> {
    let declaration = format!("local {hits} = {{}}");
    edit(
        &mut s,
        &declaration,
        &format!(
            r#"{declaration}
pcall(vise.events.on, "ifruit:palmshift_search_v1", function(state)
    if state == "active" then {hits}.ifruit_search = true end
end)"#
        ),
    )?;
    edit(
        &mut s,
        anchor,
        &format!("if {hits}.ifruit_search then table.clear({hits}) end\n    {anchor}"),
    )?;
    Some(s)
}

pub(super) fn search_orders(orders: String) -> Option<String> {
    guard(orders, "pv_order_hits", "local hit_deal = take_pv_order")
}

pub(super) fn dropoff(source: String, search: bool) -> Option<String> {
    if format!("{:x}", Sha256::digest(source.as_bytes()))
        != "2fcd0fd6d9c38fe918218268ac932e3b3b46fea1fe730b35fb84e34e66b29e50"
    {
        return None;
    }
    let source = super::trap_route::adapt(source)?;
    if !search {
        return Some(source);
    }
    guard(
        source,
        "pv_drop_hits",
        r#"if pv_drop_hits["order_accept"] then"#,
    )
}
