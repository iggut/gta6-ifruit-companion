# Vodka integration notes

The standalone runtime shares three modules with PengVIn:

- `server.rs` owns pairing, the HTTP routes and the latest-frame stream. PengVIn binds a Unix socket. Vodka binds IPv4 loopback.
- `input_queue.rs` owns tap holds and gaps, request replacement, wake ordering, focus loss, and multi-level stow.
- `phone_touch.rs` owns widget selection and scrolling. Vodka stages the same verified title hooks and runs widget work on the title's UI update thread. The runtime translates the shared logical keys to Vodka gamepad reports.

The renderer takes portrait frames from the title’s 512×1024 render target. The render thread copies completed readbacks to a one-frame queue. A JPEG worker consumes the latest job and publishes it through the shared HTTP server. The title's world frame supplies the camera preview. The adapter uses the recent portrait-target and viewfinder state to guard gameplay input when the phone closes.

The title keeps painting the phone canvas behind the Camera app's viewfinder, so the renderer cannot rely on the portrait target vanishing. While the phone is visible, the runtime watches the title's HUD manager for the camera viewfinder component (`0x85f484de`, read through `mouselook::hud_component_visible`); seeing it switches the capture to the presented frame (viewfinder mode), and losing it returns to the portrait target. Camera buttons map to gamepad reports: shutter `RT`, selfie `R3`, light `LB`, zoom `D-pad`, exit/back `B`, aim is the right stick. Verified live against the Fold7 app: camera flag, viewfinder stream, Photo, Selfie, Light, Zoom, aim, Exit and the return to phone/standby.

The patch is against Vodka `1066fa2b1815`. Keep the shader translator’s transitive dependency versions aligned with that revision when refreshing the lockfile. Features that change tracing dependencies can invalidate its shader-cache identity even for a companion-only change.

The older FruitBowl protocol remains in the relay and Android app for compatibility with already-installed releases. The standalone executable owns its own lock sequence. The relay determines that from the authenticated `batch_input` status before forwarding the lock request.
