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
