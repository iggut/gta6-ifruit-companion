# Adding touch to a VISE phone app on PengVIn

Apps that use the game's own phone widgets already get normal touch. A mod that attaches its own render target also knows what its pixels mean. Let the app interpret taps using the same layout, enabled state and confirmation flow it uses for its in-game buttons.

## Attach a custom menu

The companion supplies the optional `ifruit_phone` Luau module in VISE. Bind once per app using a stable unique name of up to 96 bytes. A new app can use this module without joining a list of supported mods.

Call `step` once per tick in the active menu, after sampling physical input. This example uses the app's existing `dispatch` function for both input sources. The app saves `drawnKey` and the visible rows after a successful paint. It passes `nil` for `target` unless this menu owns the screen attached to the handheld phone.

```luau
local ok, phone = pcall(function()
    return require("ifruit_phone").bind("example.weather")
end)
if not ok or not phone or not phone.step then phone = nil end
local allowed = { up = true, down = true, accept = true, back = true }

-- Optional. Use normalized bounds from the most recent completed layout.
local function hit(x, y)
    for _, row in ipairs(visibleRows) do
        if row.enabled and x >= row.left and x < row.right
            and y >= row.top and y < row.bottom then
            return "accept", row.id
        end
    end
end

local function menuTick(target, drawnKey, currentKey, pressed, held)
    local kind, row = pressed, nil
    if phone then
        local blocked = pressed ~= nil or held
        local remote, item = phone.step(target, drawnKey, currentKey, blocked, allowed, hit)
        if remote then kind, row = remote, item end
    end
    if kind then dispatch(kind, row) end
end
```

Use the numeric render target ID. Compare the drawn page key to the current menu key, a string or number that changes when row identities, available actions, confirmation state or the visible menu change. Keep the key stable across ordinary repaints. Pass a physical press name or `nil` for `pressed` and a boolean for `held`, including the delay between repeats. Only an explicit `false` for `blocked` allows remote input. A physical hold, invalid target or stale layout cancels pending gestures and queued actions. Call `if phone then phone.close() end` on every detach, handoff, unload or loss of input ownership, even if the menu stops ticking.

Android waits for a picture captured after the menu acknowledges the current page. If your menu stops drawing when idle, check `if phone and phone.needs_paint and phone.needs_paint() then dirty = true end` after `step`. Redraw the same layout on the attached target without changing its page key. This consumes a request for fresh pixels, including when a viewer joins an already open menu. The request carries no input. Apps that paint continuously can skip this check.

For menus that share the game’s sprite limit, `phone.recent_probe and phone.recent_probe()` tells you whether the current target recently received a probe. TRAP uses this hint to split large redraws into smaller batches while keeping each row with its background. The hint expires after 45 polls without a probe or immediately on close. Use it only to tune drawing. Always check the visible page and current controls before accepting input.

Only actions marked `true` in `allowed` can reach your menu. Omit `hit` to support just swipes and buttons. A hit test returns an allowed action and optionally an item ID. Leave gaps and disabled rows without a return value. Use the ID to select the visible row through the same validation and confirmation flow as a physical selection. Keep these controls local to the menu and leave shared keyboard and gamepad handlers unchanged.

## Scrolling a list

When Select follows the highlight, include the selected row and scroll position in the page key. This keeps a delayed Select from acting on a different choice. Include the current answer on confirmation screens too.

For a vertical swipe that can cross several rows, pass `{swipe_rows = true}` to `bind` and add `scroll = true` to the actions allowed by `step`. On release, the host sends one signed row count for the original page. Swiping up moves down the list. Reversing back to the starting point cancels the move. Short taps still use your hit test. The app can combine this option with `swipe_pages` for horizontal paging.

```luau
local kind, item = phone.step(target, drawnKey, currentKey, blocked, allowed, hit)
if kind == "scroll" then
    local previous = selected
    if #rows > 0 then selected = math.clamp(selected + item, 1, #rows) end
    if selected ~= previous then phone.scrolled() end
elseif kind then
    dispatch(kind, item)
end
```

Call `phone.scrolled()` once in the same tick if the move succeeded. This plays a single navigation click even when drawing takes several frames. Skip it if the list did not move. Repaint the new selection before accepting another action. Older hosts send individual directions, so keep your normal Up and Down handlers. On a host supporting row swipes, clients must send the current `route_id` for all input to that menu.

## Drawing touch targets

You can build a hit test while drawing instead of maintaining another set of coordinates. Create one layout per menu. Begin each paint with its actual canvas size. Add only visible, enabled controls in that coordinate system. Pass `boxes.hit` to `step` once the paint succeeds. Gaps and overlaps produce no selection.

```luau
local boxes = require("ifruit_phone").layout()
-- During the paint
boxes.begin(width, height)
for _, row in ipairs(visibleRows) do
    if row.enabled then
        boxes.add(row.x, row.y, row.width, row.height, "accept", row.id)
    end
end
```

For wide render targets, `boxes.hit` undoes the clockwise turn that packs a landscape image into the portrait stream. By default `boxes.begin` uses `width > height` to detect a wide target. If your layout uses virtual units with a different aspect ratio, pass the physical orientation explicitly as `boxes.begin(width, height, targetWidth > targetHeight)`. Keep the hit boxes in the coordinates used for painting. Swipe directions already follow the app's axes.

Keep this code inside the same optional SDK guard as the binding. For menus where a tap anywhere selects the highlight, bind with `{tap_select = true}` as the second argument and pass a hit function that returns `"accept"`. The option tells the companion which guidance to show. The app still decides what the tap does.

### Swiping between pages

For a folder or gallery, pass `{swipe_pages = true}` as the second argument to `bind`. Allow `tab_right` for the next page and `tab_left` for the previous page. A left swipe advances one page on release. A right swipe goes back one page. A short drag that returns to the starting point does neither. Vertical scrolling and explicit directional buttons keep their usual behavior.

For a changing page count, keep the options table and set `options.swipe_pages = pageCount > 1` before polling. The SDK starts a fresh revision whenever this flag changes. Update your page key whenever the visible items or their actions change, even if the page number stays the same.

The Apps folder also handles short taps on page dots. It measures each dot while drawing the page and clears those hit areas on every redraw. A tap moves the highlight to the same position on the chosen page, or the last item on a shorter page. Only a separate tap on a tile or an explicit Select can launch an app.

Android checks the `swipe_pages` status flag against the displayed frame before showing paging instructions. On a direct-touch menu, the controls sheet labels LB and RB **Previous** and **Next**. Handle `tab_left` and `tab_right` the same way for swipes and buttons. A menu that also sets `tap_select` keeps its highlight controls and gets the swipe hint only. Turn paging off on detail pages where dragging adjusts values.

If your menu briefly blocks Cancel after closing, bind with `{settle_home_back = true}`. When a handset Back returns directly to Home, a second explicit Back on the same tile can wait up to 1.2 seconds for the game controls to return. Local input, loss of focus, a new touch or a change of tile cancels the wait. Closing the menu alone never requests another Back. Leave this option off for menus that release controls immediately.

For a matched action, `step` also returns a third value, the hold duration in milliseconds or zero. Only stationary releases lasting at least 800 ms and at most 30 seconds can report a hold. The host checks the contact duration against the client. Reserve hold actions for controls that explicitly support them.

### Adjusting the value under a finger

Bind with `{swipe_values = true}` on a settings page. Mark adjustable regions while painting, using the same `boxes` layout as your tap targets. Allow `left` and `right` in `step`.

```luau
boxes.add(x, y, width, height, "adjust", setting.id)
```

A horizontal swipe across at least a tenth of the page width sends one step on release. The SDK tests where the finger started. A rightward drag returns `"right", setting.id, 0`. A leftward drag returns `"left", setting.id, 0`. Pass the returned ID to your normal adjustment handler and check that the setting is still editable. A direction button has no item ID and can still move the highlighted setting. An ordinary tap on an `"adjust"` region does nothing. For separate tap behavior, supply a hit function that returns `"adjust", id` only when its third argument is `"adjust_left"` or `"adjust_right"`.

Use the current frame's `route_id` with these controls. Update the page key when a value or target changes. A changed page cancels unfinished gestures. With both options set to `true`, `swipe_pages` takes priority. Back-only pages disable adjustments.

For a page with adjustable rows and tabs, opt in with `{swipe_pages = true, swipe_values = "on_page"}`. Allow `left`, `right`, `tab_left` and `tab_right` in `step` and pass a hit function. Drag at least 15% of the page width. Starting on an `"adjust"` region changes that value. Starting anywhere else turns the page, even over an ordinary button. The Previous and Next buttons always turn pages. When paging is off, `"on_page"` behaves like `true`.

With raw `poll`, both flags together produce `adjust_left` or `adjust_right` with the starting coordinates. If the gesture missed an adjustable field and paging is active, map a left drag to `tab_right` and a right drag to `tab_left`. Keep explicit tab actions separate.

## Reading raw actions

For custom gestures, use `phone.poll(target, pageKey)` in place of `step`. It returns an action table or `nil`. Check `action.kind` and handle physical input priority, layout validity and hit testing in your app. Call `phone.close()` when blocked to discard pending input.

### Startup screens

If a loading screen supports Back, call `phone.poll(target, pageKey, true)` while that screen is painted and attached. ViceGarage uses this for its splash and empty section list. Boat Hoes uses it while the boat list loads. The third argument limits input to a single Back. Changing it clears pending actions and starts a new page revision, even on a reused target.

For menus drawn over several frames, The Contractor waits for a successful draw from the current page before offering Back. Skipped frames and the tail of the previous page do not count. Give each new page its own key. Check the active page and phone surface again before acting on Back, and let physical controls take priority. Switch to full input only after the last batch of rows is visible.

The Contractor and the Apps folder check the phone attachment again when an action arrives. Some builds keep reporting the saved stock render target while the mod is visible. The adapters tolerate that reading only until they observe their own target on the attachment. If another target takes over, they discard the pending action and close the old input session. The Contractor also rejects a page drawn before the player entered or left a vehicle.

For a fully drawn key or controller assignment prompt, use `phone.poll(target, pageKey, true, true)`. The optional fourth argument tells Android to show **Back to cancel** and only applies in Back-only mode. Give each assignment a fresh page key. The Contractor accepts Back only for the same pending assignment and only before physical input begins. Cancel returns to Controls without saving.

```luau
-- The same physical input and ownership checks apply before every poll.
if blocked or drawnKey ~= currentKey then
    phone.close()
    return
end
local event = phone.poll(target, drawnKey, loading)
if loading then
    if event and event.kind == "back" then closeApp() end
    return
end
if event then handleMenuInput(event) end
```

Keep the loading flag in sync with the completed paint. If an older companion ignores the third argument, the explicit Back check still protects the loading screen. Call `phone.close()` while the page has no usable controls.

Each poll returns at most one action. Ignore unknown kinds. Use the same code path as a physical selection, including disabled rows, locks and confirmation dialogs.

| Kind | What the app should do |
| --- | --- |
| `tap` | Raw `x` and `y` are normalized stream coordinates. For wide targets, convert to `(y, 1 - x)` before multiplying by the painted width and height. The layout helper already does this. Hit-test visible items from the last completed layout. Ignore gaps. `held_ms` is optional. |
| `up`, `down`, `left`, `right` | Move the selection or adjust the current value. A vertical swipe scrolls the list and a horizontal swipe follows the finger. |
| `accept`, `back` | Confirm the current selection or return one level. |
| `adjust_left`, `adjust_right` | With `swipe_values`, use the starting coordinates `event.x` and `event.y` to identify one editable control. Ignore gaps and action buttons. |
| `scroll` | With `swipe_rows`, move the highlight by `event.rows` (−5 to −1 or 1 to 5). Leave confirmation and purchases to separate presses. |
| `tab_left`, `tab_right` | Change tabs if available. |

The companion checks the visible display, viewer, focus, active app and page before routing input. Closing a menu, changing its page or losing contact cancels pending work. An unacknowledged or ambiguous target remains view only. The event channel coordinates cooperating mods in the same process. It is not a security boundary between mods.

## Reusing a native game screen

If your app temporarily repurposes a stock page, keep native touch. Prefer restoring its labels and handlers whenever the page closes. If the mod also needs to know about a successful companion Back press, it can listen for `ifruit:native_back_v1`. The callback should only affect the currently open replacement page. The game has already received Back, so do not press it again. The event excludes managed applications, private menu input, camera controls and stow retries.

## Incoming calls

Use the standard PhoneComms `contact:call_incoming` API and the usual answer, decline and hangup callbacks. The companion recognises the exact PhoneComms sources shipped with VISE 0.9.10 and 0.9.7-pengvin.12. Its temporary adapter can offer these actions to Android while the paired app is on standby. Physical input takes priority. The adapter verifies the live call and invokes PhoneComms through the existing script path. It never synthesises gameplay keys or changes installed scripts.

A notification, ringtone or `vise.phone.call_started` event alone can only create a preview. Outgoing calls have no remote buttons. If the mod supplies its own call UI, leave that UI in control.

For an incoming call over the native iFruit screen, the companion can pause a single viewer and switch to standby. Keep using the same PhoneComms callbacks. Android waits for the game to identify the call again after the video stream closes.

To test with a copied save and a disposable VISE profile, copy [phone-actions.luau](tests/phone-actions.luau) into the profile's `.pengvin/data/vise/user-scripts` directory. Open iFruit and stow it with Android in the foreground. Answer the first test call, end it and decline the second. Check the VISE log for one answer, one hangup and one decline.

## Standby previews

If you use PhoneComms, its ordinary notifications already reach the handset. For a custom phone notification, send a [read-only preview](sdk/README.md#standby-previews) once the game displays it.

```luau
vise.events.emit("ifruit:notice_v1", {
    id = "harbor", name = "Harbor Club", body = "Dock open",
})
```

Android shows the same preview on standby or beside an interactive iFruit screen. This event adds no sound and cannot enable buttons. Skip silent inbox updates, restored history and general HUD tips. Use the [sound event](#phone-sounds) separately when the game plays an alert.

## Standby requests

For a timed request with three possible replies, bind the optional helper once during setup. Keep the same request table until it expires or is replaced. Call the helper each tick after checking local controls. Pass `false` for the last argument only when the request is eligible and local input is idle.

```luau
local ok, phone = pcall(require, "ifruit_phone")
local requests = ok and phone.offer and phone.offer("Harbor Club")
if requests then vise.on_unload(requests.close) end

local function phoneReply(item, secondsLeft, localBusy)
    if not requests then return nil end
    if not item then
        requests.close()
        return nil
    end
    return requests.step(item, item.sender, item.text, secondsLeft, localBusy)
end
```

Send the returned `"accept"`, `"later"` or `"decline"` through the same handler as your menu, then withdraw the item. A nil result means there is no remote reply. Your mod owns the deadline and what happens on **Later**. Call `requests.close()` immediately if you stop polling. Local controls must work when the helper is absent.

Use an app name of 1–24 ASCII letters, digits, spaces, hyphens or underscores with no leading or trailing space. Use plain UTF-8 text of up to 64 bytes for the sender and 240 for the message. Supply 1–3600 whole seconds remaining. Send your usual notification separately if the request should make a sound.

The helper refreshes a live request every 400 ms. The host hides controls after 1.4 seconds without a refresh. It only accepts fresh taps on the same request with the game focused and iFruit put away. Conflicting requests, a call or changing the text invalidate pending taps. A notification by itself never enables these buttons.

To try it, copy [phone-offers.luau](tests/phone-offers.luau) into a disposable profile's `.pengvin/data/vise/user-scripts` directory with PhoneComms enabled. Open iFruit and stow it. Wait for a call to interrupt the first request, decline the call and choose **Later** on the returning card. Accept the second request and decline the third. Check the VISE log for one reply to each.

## Phone sounds

Menus that use the companion input API get short navigation effects on Android. The default PhoneComms sounds on VISE 0.9.10 and 0.9.7-pengvin.12 also work without an extra event. Keep using your normal mute and custom sound options.

For a custom phone system, emit one optional event **after** the audio API accepts the corresponding effect. Skip muted sounds, spoken lines, custom ringtones, previews, failures and redraws. The sound has no effect on call controls.

| Game event | Cue | When it can play |
| --- | --- | --- |
| Incoming text | `message` | Live or standby |
| Incoming ring | `ring` | Live or standby |
| Connected incoming call ends | `end` | Live or standby |
| Outgoing call rings at the far end | `ringback` | Live only |
| Outgoing call connects | `pickup` | Live only |
| Outgoing call disconnects | `hangup` | Live only |

```luau
if vise.events and vise.events.emit then
    pcall(vise.events.emit, "ifruit:sound_v1", {cue = "message"})
end
```

Help Me 1.1.0-pengvin.1 does this automatically for its ring, pickup and hangup effects when `play_at` returns a valid handle. Its in-game 911 app goes straight to pickup. Back may play a spoken goodbye, which stays in the game. A handle confirms that VISE accepted the request. The mod still owns playback and cancellation.

Help Me uses a row on the game’s Settings page for Ambulance. The game can assign the row just once while iFruit is open. The adapter keeps one passive label watch until iFruit closes, so reopening 911 can find that same row. It restores the original label and row visibility on exit. If the watch or label is unavailable, Help Me skips the row and ignores its service action.

Android uses its own short effects. The companion accepts only the cue name in a JSON object of up to 64 UTF-8 bytes. It rejects filenames, extra fields and unknown cues. Native mods can use the [PengVIn event bus](sdk/README.md#phone-sounds) without VISE. Send each sound through one bus only. There is no action to poll, replay or acknowledge.

### Stopping an incoming ring

PhoneComms and ViceHustling already stop their standard ringtone on Android when the call connects or the mod releases the sound. Custom phone systems that know when ringing stops can use `ifruit:ring_v1` in place of the one-shot `ring` cue. Older companions ignore this optional event.

```luau
local function reportRing(id, playing)
    if vise.events and vise.events.emit then
        pcall(vise.events.emit, "ifruit:ring_v1", {app="Dispatch", id=id, playing=playing})
    end
end

-- After the game accepts the standard incoming ring
reportRing(42, true)
-- In the answer, decline or cleanup handler for that ring
reportRing(42, false)
```

Use a distinct app label of 1–24 ASCII letters, digits, underscores or hyphens. Assign a positive 32-bit unsigned ID to the sound or call. Use the same label and ID to release it. Emit one start per audible pulse. Send only those three fields in an object of up to 96 UTF-8 bytes. Leave out caller information. A release can stop only the latest matching ring. It plays no tone, leaves message sounds alone and grants no control over calls.

## Compatibility checks

1. Run the app with and without the companion. Physical controls should work in both cases.
2. Open the page while paired. Confirm `menu_touch` is true only for the interactive custom display. Tap the first and last visible items, swipe a long list and try a disabled row.
3. Keep a finger down while leaving the page with a physical control. Lifting must take no action on the next page. Background and resume Android, then verify the same menu is visible.
4. Return to the home grid, open a stock app and stow. Check that the title receives no extra press.

To exercise the built-in adapters with locally installed sources, run the following from `pengvin/ifruit-companion`. Supply a directory containing the supported versions of VISE, ViceGarage, The Contractor and Help Me.

```sh
IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_adapters -- --ignored
```

With ViceGarage Boats and Pics installed too, run the same command with the filter `installed_vicegarage_family` to check the shared menu and separate boat delivery app. The tests copy only the required sources into a temporary directory and simulate a changed module there. The repository contains no copies of the installed apps.

For the six additional [catalog apps](README.md#third-party-phone-apps), use a directory containing those versions. The optional interpreter runs interactive replays for Palmshift, TRAP, VI-Stance and both Sunshine input modes. Set `IFRUIT_LUAU_COMPILE` to an executable accepting a script path to compile all six.

```sh
IFRUIT_LUAU=/path/to/luau IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_catalog_apps -- --ignored
```

With a Luau interpreter on your path, run `tests/test-vise-protocol.sh` from the source tree to test an unlisted menu without launching the game. Set `LUAU` to choose another interpreter.
