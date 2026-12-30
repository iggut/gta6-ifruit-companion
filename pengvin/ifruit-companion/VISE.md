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

If the game stalls for 450 ms without a page update, the companion stops accepting input and drops pending gestures. For another 200 ms, the host can keep the picture if the app answers the outstanding check for the same page and the game verifies the same display. These checks can happen in either order. Touch resumes only after both checks and requires a new press. A different menu, revision or control layout needs a fresh picture. Keep calling `step` on each active tick even when the menu has nothing new to draw.

## Confirming navigation sounds and touch feedback

When you enable action receipts, the Android app still shows the touch immediately. On a live WebSocket connection it waits for your confirmation before giving a tactile tick. Only the phone that sent the touch gets the tick. Blank space, disabled controls and cancelled touches stay quiet. Phone sounds and haptics have separate settings. You can use the same callback for both.

The host advertises `confirm_touch: true` on the visible menu. The originating socket receives `confirmed_touch: true` on the corresponding navigation sound. A button press, HTTP input or a mod sound alone never sets this flag. Older hosts keep the original touch-down feedback.

If your menu redraws on a timer or handles input on a worker, pass `{action_receipts = true}` to `bind`. This turns off clicks inferred from page changes. For ordinary presses, `step` returns an optional fourth value, a function that confirms the action. Call it once when the menu accepts the hit, before publishing the next page or closing.

```luau
local kind, item, held, confirm = phone.step(target, drawnKey, currentKey, blocked, allowed, hit)
if kind then
    local handled = dispatch(kind, item, held)
    if handled and confirm then confirm() end
end
```

If your app handles raw input and tests its own touch regions, pass `{poll_receipts = true}` to `bind`. Use `local action, confirm, receipt = phone.poll(target, drawnKey, backOnly)` and confirm only after dispatch succeeds. Without this option, `poll` keeps its original single return value. Older SDKs ignore the option, so check for `confirm` before calling it.

If dispatch closes the page synchronously, confirm inside the handler after the last validation and just before closing. For example, the Apps folder checks that the selected tile exists and is unlocked before it confirms a launch and restores the stock display. A callback invoked after `close()` has no effect.

If a painted Back arrow handles a tap, return `"back"` from your `step` hit test. The confirmation then plays the same sound as Android Back. With raw `poll`, call `confirm("back")` when a tap on that arrow succeeds. Ordinary taps still use `confirm()`. This hint only applies to tap confirmations sent through Luau. It cannot change the sound of a key or swipe.

For a worker, keep the callback with its request and invoke it on the script thread when the matching result arrives. Skip it for a miss, a rejected request or a direction that did nothing. The companion picks the sound from the original input. It accepts one confirmation while the same page still owns the display and less than 450 ms have passed since dispatch. A new action or a page change cancels the previous receipt. Page updates cannot extend this deadline. Older hosts omit the callback. For multi-row swipes, see [Scrolling a list](#scrolling-a-list).

For a native worker running inside the same PengVIn process on Linux x86-64, `step` also returns a fifth value, a read-only receipt. Forward it with the action. After checking the original frame and hit, call `Provider::confirm_action(target, challenge, revision, action_seq)` from [the native SDK](sdk/ifruit_phone.rs) with the four numeric fields from that receipt. This avoids waiting for another script tick. If it returns false, the original script callback can still try to confirm the same action. The host accepts it at most once. The receipt grants no input or display access.

### Keyboard and controller navigation

Call `phone.navigation(kind)` once for an accepted keyboard or controller action on a visible page with action receipts enabled. Use `"move"` when the highlight changes, `"select"` when an item opens or activates, and `"back"` when the user leaves a page. The shorthand `phone.moved()` sends `"move"`. If the menu closes, report the action just after its final check and before detaching the display.

These sounds never confirm a touch or vibrate the handset. Skip redraws, locked items, blocked moves and actions from the handset. The Apps folder, ViceGarage, The Contractor, TRAP, Palmshift, Boat Hoes, Trailer Hoes, VI-Stance and the FruitBridge launcher use this API. TRAP reports Select after combining the keyboard, controller and game phone signals for a single press.

When a physical button takes priority, call `phone.physical(target, drawnKey, currentKey)` **instead of** `step` on every pressed or held tick. Use the same ownership checks and page keys as for touch. This discards pending gestures and keeps Android sound available during a hold. The optional callback works once, until the next poll, close or viewer change. Call it only if the menu accepted the action. Always run your original physical handler, even without a viewer.

```luau
-- Bind with {action_receipts = true}. Run before the ordinary touch step.
if physicalDirectionHeld then
    local play
    if phone and phone.physical then
        play = phone.physical(target, drawnKey, currentKey)
    elseif phone then
        phone.close()
    end
    local before = selected
    handlePhysicalDirection()
    if play and selected ~= before then play("move") end
    return
end
```

Resume `step` when the button is released. Call `close` on loss of ownership. Apps that handle their own page validation can still pass `true` as the fifth argument to `poll` and use `navigation` directly, as ViceGarage does.

## Android keyboard for public catalog filters

A portrait touch menu can offer a search box alongside its existing controls. Use this only for public keywords. Other VISE scripts can read submitted text on the shared handset bus. Keep private messages, credentials and personal data out of this channel.

Define the bounds once in thousandths of the upright picture. Keep the table unchanged while the same field is drawn. Set the option to `nil` on every other page. Include the active field and filter in your page key. Use action receipts, direct taps and a current draw key. Leave paging and other control modes off for this page.

```luau
local field = {left = 45, top = 145, right = 955, bottom = 220}
local options = {action_receipts = true}
local phone = require("ifruit_phone").bind("my_catalog", options)

-- Before calling step on each frame
options.catalog_search = if searching then field else nil
allowed.catalog_search = searching
local kind, item, held, confirm = phone.step(target, drawnKey, currentKey, blocked, allowed, hit)
if kind == "catalog_search" and searching then
    replaceFilter(item)
    confirm()
elseif kind then
    if dispatch(kind, item, held) and confirm then confirm() end
end
```

The handset sends one replacement of up to 20 uppercase ASCII letters, digits, spaces or hyphens. An empty string clears the filter. Keep the search page open and let the player choose when to continue. Keep the original controls available for older clients and for players who prefer them.

**Shared keyboard on PengVIn.** Each successful draw of the attached Palmshift Search page emits `ifruit:palmshift_search_v1` with the string `active`. PengVIn's game input mask alone cannot stop shortcuts that a VISE plugin publishes independently. With the supported scripts installed together, the VICEHUSTLING order and delivery handlers discard pending shortcuts at their next dispatch. They keep explicit menu commands and the original timer. The marker lasts for one dispatch, so closing Search or unloading Palmshift needs no separate unlock event.

**TRAP navigation on PengVIn.** VICEHUSTLING uses its own route without setting the player’s map pin. The supported delivery script reports its fixed destination on the local VISE bus with its normal timer. Companion checks for a player pin first. If there is none, it calculates distance and bearing to the delivery. Road guidance still requires a matching game GPS path. The client receives guidance without coordinates or order details. Completion, a walk-up, unloading or three seconds without an update clears the destination.

To check message delivery while typing, put [catalog-notice.luau](tests/catalog-notice.luau) in a disposable profile’s `.pengvin/data/vise/user-scripts` directory with PhoneComms and Palmshift enabled. Open **Filters → Search**, tap the field and type `comet`. Wait for Marina’s message about six seconds after entering Search. With phone sounds on, expect one chime, a preview above the editor and the draft still focused. Submit from the keyboard and check the filter. Remove the script after testing.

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

If a worker handles the scroll, enable `poll_receipts` or `action_receipts` and call `phone.defer_scroll()` in the tick that receives it. Keep the returned function with that request. Call it on the script thread only when the worker confirms the selection moved. The callback replaces `phone.scrolled()` for that gesture. It expires on the next action, page change or close. The host accepts the result once, less than 450 ms after dispatch while the page is still live. Check that `phone.defer_scroll` exists before enabling row swipes on a worker that also supports older hosts.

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

Use the standard PhoneComms `contact:call_incoming` API and the usual answer, decline and hangup callbacks. The companion recognises the exact PhoneComms sources shipped with VISE 1.2.2-pengvin.2, 1.2.1-pengvin.1, 1.1.0, 0.9.10 and 0.9.7-pengvin.12. Its temporary adapter can offer these actions to Android while the paired app is on standby. Physical input takes priority. The adapter verifies the live call and invokes PhoneComms through the existing script path. It never synthesises gameplay keys or changes installed scripts.

The host accepts taps on the current call report for up to 500 ms. If the same call has already sent its next heartbeat, a tap on the immediately preceding report must reach the host within 100 ms of that renewal. The 100 ms limit applies at host receipt. From receipt, the host has up to 250 ms to deliver either kind of tap to the script. A second renewal since the displayed report invalidates the tap.

PhoneComms checks the tap again on the next input poll. The usual wait for that poll is 100 ms. If at least two of the last four intervals in this phase took 60 to 250 ms, PhoneComms allows 250 ms for the next poll. The same native call must remain active in the same phase. A local button press takes priority and the companion never retries a tap.

A notification, ringtone or `vise.phone.call_started` event alone can only create a preview. For outgoing calls started with `contact:start_call`, Android offers **Cancel** while the game’s call slot is idle. A successful cancellation runs the usual `on_hangup` callback with reason `cancel`. An instant connection can skip this step. Once the game confirms the script owns the connected call, Android offers **End call** with a fresh ID. Releasing a held Cancel button after connection leaves the conversation running. If the mod supplies its own call UI, leave that UI in control.

For a supported call over the native iFruit screen or a readable attached phone display, the companion can pause a single viewer and switch to standby. Keep using the same PhoneComms callbacks. Android waits for the stream to close, the display observer to detach and the host to confirm a current call. A private display or a second viewer prevents this handoff.

A call cancels pending menu input. When the viewer returns, respond to a fresh page probe before accepting input. In Palmshift Search an unsubmitted Android draft closes, and the last applied filter stays in the game. A message preview alone leaves the draft open.

To test with a copied save and a disposable VISE profile, copy [phone-actions.luau](tests/phone-actions.luau) into the profile's `.pengvin/data/vise/user-scripts` directory. Open iFruit and stow it with Android in the foreground. Answer the first test call, end it and decline the second. Check the VISE log for one answer, one hangup and one decline.

To check both directions, use [phone-outgoing.luau](tests/phone-outgoing.luau) by itself in the same disposable setup. Leave the native iFruit screen open for five seconds. Tap **Cancel** on the first attempt. On the second attempt, press and hold **Cancel** until **End call** appears. Release, confirm the timer advances, then tap **End call**. Once the picture returns, put iFruit away and wait for the incoming call. Answer it, then hang up. Check the VISE log for one cancellation, two hangups and an answer only on the incoming call.

### Repeat calls in one session

Use [phone-session.luau](tests/phone-session.luau) as the only test script in the disposable profile above. Connect one Android viewer and leave the native iFruit grid open for 13 seconds. Check for **Companion QA** before tapping. After each of the first four calls the live grid should return for at least four seconds of game time.

| Call | Action | Expected `CALL_QA` entries in the VISE log, in order |
| --- | --- | --- |
| 1 | Answer, then end the call. | `incoming answered hangup` |
| 2 | Decline. | `incoming declined decline` |
| 3 | Cancel while dialing. | `outgoing cancel` |
| 4 | Hold Cancel across the connection at seven seconds. Release, check that the timer advances and tap End call. | `outgoing hangup` |
| 5 | Stow iFruit after the grid returns. Keep Android on standby. Answer and end the call. | `incoming answered hangup` |
| 6 | Decline from standby. | `incoming declined decline` |
| 7 | Wait eight seconds without tapping. Check for **Missed call** on standby. | `incoming timeout unread` |

Expect one log line per entry. A duplicate, `watchdog` or `mismatch` fails the check. The final `unread` means the script found exactly one incoming message with the expected text and one unread item in the PhoneComms thread. The silent follow-up text should not replace the missed-call banner. Check the handset separately for the four video returns and the final banner.

### Repeating standby calls

For the [standby timing check](../../docs/phone-mods.md#standby-call-timing-on-redmagic), run [phone-standby.luau](tests/phone-standby.luau) alone in the disposable profile. Open the game phone once and stow it. Leave the Android preview in the foreground. The script waits four seconds between calls and stops after 15. To reproduce a shorter run, change the limit in `index >= 15` before launching.

Answer each **Companion QA** call and end it once the timer advances. Record whether each tap works the first time. If a tap appears to miss, wait at least two seconds and verify that the same caller and action are still visible before trying again. Compare every attempt with the VISE log. Each call should produce one `incoming`, one `answered` and one `hangup` entry. A `watchdog`, a timeout or a second tap needs investigation even when the call eventually ends.

## Standby previews

If you use PhoneComms, its ordinary notifications already reach the handset. For a custom phone notification, send a [read-only preview](sdk/README.md#standby-previews) once the game displays it.

On supported PhoneComms builds, `contact:notify` and `contact:send_text` with `{vibrate = false}` suppress the Android preview vibration. The sound setting is independent. Use `{silent = true}` on `send_text` for inbox-only delivery.

Use the PhoneComms `seconds` option to set the preview duration. The handset defaults to four seconds and caps long messages at ten seconds. A longer preview does not extend the wait for an incoming call.

In a disposable profile, [phone-notice-timing.luau](tests/phone-notice-timing.luau) sends a two-second notification followed by an eight-second text. Keep the live phone open until both expire, then stow it to repeat the test on standby.

To test vibration in a disposable VISE profile, run [phone-notice-feedback.luau](tests/phone-notice-feedback.luau) with Android phone sounds and haptics enabled. Keep iFruit open until all three messages arrive, then stow it and leave the companion on standby. Each pass should show three previews. The first is quiet, the second chimes, and the last chimes and vibrates.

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

The host checks the tap when it arrives. It accepts the current revision for up to 500 ms, or the immediately preceding revision within 100 ms of a refresh. A reply that arrives in time has up to 250 ms to reach the helper. The mod must still poll within 100 ms of delivery. The same request must remain eligible throughout, and the tap cannot cross a second refresh. Older hosts omit the receipt time, so the helper checks freshness again when the mod polls. These limits never extend the mod’s countdown.

To try it, copy [phone-offers.luau](tests/phone-offers.luau) into a disposable profile's `.pengvin/data/vise/user-scripts` directory with PhoneComms enabled. Open iFruit and stow it. Wait for a call to interrupt the first request, decline the call and choose **Later** on the returning card. Accept the second request and decline the third. Check the VISE log for one reply to each.

## Phone sounds

Menus that use the companion input API get short navigation effects on Android. The default PhoneComms sounds on VISE 1.2.2-pengvin.2, 1.2.1-pengvin.1, 1.1.0, 0.9.10 and 0.9.7-pengvin.12 also work without an extra event. Keep using your normal mute and custom sound options.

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

Help Me 1.1.0-pengvin.1 does this automatically for its ring, pickup and hangup effects when `play_at` returns a valid handle. Its in-game 911 app goes straight to pickup. A handle confirms that VISE accepted the request. The mod still owns desktop playback and cancellation.

The Help Me adapter also signals the seven built-in [operator lines](../../android/README.md#phone-sounds) over a separate VISE event, `ifruit:help_v1`. Each line needs a positive 32-bit playback handle and volume from 1 to 100. A stop for the same handle cancels only the matching Android line. The host replaces the handle with a transient event ID. Strings naming files, arbitrary audio and microphone input are never accepted. Older clients ignore the new event.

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

For the eight additional [catalog apps](README.md#third-party-phone-apps), use a directory containing those versions. The optional interpreter runs interactive replays for Palmshift, TRAP, Trailer Hoes, VI-Stance, Flatbed Bros, Grand Land Lord, FruitBridge and both Sunshine input modes. Flatbed Bros uses a simulated depot. Grand Land Lord uses the original selectors and menu update with simulated properties. Include its scripts/lib folder. FruitBridge uses simulated providers and microphones. Set `IFRUIT_LUAU_COMPILE` to an executable accepting a script path to compile all eight.

```sh
IFRUIT_LUAU=/path/to/luau IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_catalog_apps -- --ignored
IFRUIT_LUAU=/path/to/luau IFRUIT_VISE_TEST_MODS=/path/to/mods cargo test --locked installed_estate -- --ignored
```

With a Luau interpreter on your path, run `tests/test-vise-protocol.sh` from the source tree to test an unlisted menu without launching the game. Set `LUAU` to choose another interpreter.
