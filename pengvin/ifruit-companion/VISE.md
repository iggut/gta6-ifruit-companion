# Adding touch to a VISE phone app on PengVIn

Apps that use the game's own phone widgets already get normal touch. A mod that attaches its own render target also knows what its pixels mean. Let the app interpret taps using the same layout, enabled state and confirmation flow it uses for its in-game buttons.

## Attach a custom menu

The companion supplies the optional `ifruit_phone` Luau module in VISE. Bind once per app, using a stable unique name of up to 96 bytes. Keep the binding local to your app. Use `pcall` so your normal controls still work without the companion.

```luau
local ok, phone = pcall(function()
    return require("ifruit_phone").bind("example.weather")
end)
if not ok then phone = nil end

-- Call once per update after the visible page has been painted.
local function phoneAction(target, pageKey, physicalInput)
    if not phone then return nil end
    if target == nil or pageKey == nil then
        phone.close()
        return nil
    end
    local action = phone.poll(target, pageKey)
    if physicalInput then return nil end
    return action
end
```

Pass the numeric render target ID actually attached to the handheld phone. Pass a string or number for `pageKey`. Change it whenever the available actions, row identities, confirmation state or visible menu change. Keep it stable across ordinary repaints. Call `phone.close()` on every detach, handoff, unload or loss of input ownership. Stop polling until the next active page is drawn.

Each poll returns at most one action. Ignore unknown kinds. Use the same code path as a physical selection, including disabled rows, locks and confirmation dialogs.

| Kind | What the app should do |
| --- | --- |
| `tap` | Multiply normalized `x` and `y` by the painted width and height. Hit-test visible items from the last completed layout. Ignore gaps. |
| `up`, `down`, `left`, `right` | Move the selection or adjust the current value. A vertical swipe scrolls the list and a horizontal swipe follows the finger. |
| `accept`, `back` | Confirm the current selection or return one level. |
| `tab_left`, `tab_right` | Change tabs if available. |

The companion checks the visible display, viewer, focus, active app and page before routing input. Closing a menu, changing its page or losing contact cancels pending work. An unacknowledged or ambiguous target remains view only. The event channel coordinates cooperating mods in the same process. It is not a security boundary between mods.

## Reusing a native game screen

If your app temporarily repurposes a stock page, keep native touch. Prefer restoring its labels and handlers whenever the page closes. If the mod also needs to know about a successful companion Back press, it can listen for `ifruit:native_back_v1`. The callback should only affect the currently open replacement page. The game has already received Back, so do not press it again. The event excludes managed applications, private menu input, camera controls and stow retries.

## Compatibility checks

1. Run the app with and without the companion. Physical controls should work in both cases.
2. Open the page while paired. Confirm `menu_touch` is true only for the interactive custom display. Tap the first and last visible items, swipe a long list and try a disabled row.
3. Keep a finger down while leaving the page with a physical control. Lifting must take no action on the next page. Background and resume Android, then verify the same menu is visible.
4. Return to the home grid, open a stock app and stow. Check that the title receives no extra press.

To exercise the built-in adapters with locally installed sources, run the following from `pengvin/ifruit-companion`. Supply a directory containing the supported versions of VISE, ViceGarage, The Contractor and Help Me.

```sh
IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_adapters -- --ignored
```

The test copies only the required sources into a temporary directory and simulates a changed module there. The repository contains no copies of the installed apps.

With a Luau interpreter on your path, run `tests/test-vise-protocol.sh` from the source tree to test an unlisted menu without launching the game. Set `LUAU` to choose another interpreter.
