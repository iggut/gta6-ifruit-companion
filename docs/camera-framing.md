# Camera Pro framing and motion

Open the in-game camera, tap the gear next to **Gyro** and choose **OK** to apply changes. Adjust your settings before you record. Leaving the viewfinder or opening a dialog while recording ends the clip.

## Stabilization

| Gyro preset | Use it for |
| --- | --- |
| Off | Direct sensor movement without smoothing |
| Steady | The original adaptive filter, with fast turns and fine corrections |
| Cinema | Smoother tracking alongside a moving subject |
| Glide | Slow establishing pans with a longer ease into a stop |

Sensitivity sets the amount of rotation. Cinema and Glide smooth the timing of a pan while preserving its angle as the filter settles. The phone still needs to send updates and the game can limit how fast it turns. **Stabilize gyro camera** in Setup switches the last selected filter off and on.

**Horizon lock** holds the current tilt during gyro pans. Frame the shot with a vertical drag first. You can still drag to adjust height and pinch to zoom. The game accepts horizontal and vertical aiming. It controls its own roll, shake and pitch limits. This lock cannot straighten a tilted in-game camera or remove movement from an existing recording.

## Framing

Choose **Rule of thirds**, **Golden ratio** or **Center cross** for a guide over the picture. The guide stays on Android and never enters a photo or either video copy.

**Hide controls** fits the complete square picture to the short edge of the screen. Any unused space stays outside the picture. Drag and pinch still work. Tap the picture or press Android Back once to restore the controls. The Photo taken prompt and hardware recording shortcut restore the controls automatically so the decision buttons and the recording indicator remain visible. Each new camera session starts with the controls visible.

## Verification

Run `bash android/tests/run.sh` for the motion and viewport tests. These simulate hand tremor and a deliberate pan at five sampling rates, check the original Steady response, reset motion after a sensor gap, and check the fit and hit bounds on tall and wide screens.

For a live check on each runner, use a stationary landmark. Start a slow pan, lift the phone slightly and verify that Horizon lock prevents the gyro from changing the angle vertically. Compare the three filters after the pan stops. Check that a guide divides the actual square rather than the whole device. Hide controls, drag and pinch, restore with Back and then try a single tap. With the volume shortcuts enabled, check that taking a photo and starting a video each restore their controls. Reopen Camera after leaving it and verify that the controls are back. Check the saved clip for unwanted guide lines.

## Optional ARCore preview

The [separate Android build](../android/arcore/README.md) can use the real phone camera to steer a pan when you lean left, right, up or down. The standard app uses no camera permission. The preview needs a supported Android device, explicit permission and a fresh opt-in from Camera Pro. Physical movement maps to existing aim controls. It cannot move the in-game camera to a new position.
