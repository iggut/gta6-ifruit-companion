--!strict
-- GTA VI iFruit Companion v0.2.0 — ViceLauncher / VISE helper script
-- License: GPL-3.0-or-later (https://github.com/iggut/gta6-ifruit-companion)
--
-- Lightweight companion helper for Vodka + FruitBowl + VISE:
--   * Confirms VISE Luau loaded cleanly for iFruit Companion.
--   * Never claims an extra iFruit Home Grid icon slot (keeps slots free for FruitBowl & other mods).
--   * Logs actionable setup reminders for port 8769 (host relay on :8768) and LARP_PHONE_FPS.

local TAG = "[iFruitCompanion] "
local announced = false

local function log(msg: string)
    if type(vise) == "table" and type(vise.log) == "function" then
        pcall(vise.log, TAG .. msg)
    end
end

local function toast(msg: string)
    pcall(function()
        if type(vise) == "table" and type(vise.native) == "table" and vise.native.available() then
            vise.native.call("VISE::_SHOW_HINT", "s->", msg)
        end
    end)
end

log("helper v0.2.0 loaded (relay :8768 -> Vodka :8769; install FruitBowl + patched vodka-fruitbowl.exe for live capture)")

if type(vise) == "table" and type(vise.on_tick) == "function" then
    vise.on_tick(function(_dt: number)
        if announced then
            return
        end
        if type(vise.native) == "table" and vise.native.available() then
            announced = true
            log("natives ready — companion helper active (see mods/ifruit-companion/README.md for relay & APK pairing)")
            toast("iFruit Companion helper ready")
        end
    end)
end
