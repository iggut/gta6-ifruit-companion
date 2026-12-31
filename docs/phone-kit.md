# Phone-kit touch on PengVIn and Vodka

Companion 1.1 adds an optional local renderer for [phone-kit](https://github.com/dazacode/phone-kit) 0.3.0. Each app gets a tile and keeps its own HTML, button actions and confirmation dialogs. One adapter handles apps built with phone-kit's standard focus controls. It uses the pinned Luau runtime and JavaScript SDK, plus an isolated Chromium window that draws the page without taking over your desktop. Keep your usual Android or web Companion pairing.

## Requirements and limits

- Linux with PengVIn or stock Vodka through Proton, VISE, the matching Companion plugin, a spare VISE tile per app and a working Chromium sandbox. Close the game before installing. Keep the original phone-kit DLL and runtime disabled in this profile. This adapter supplies their rendering and input functions. Installing both would register the same apps twice.
- Use only trusted local apps. An app can issue its regular game calls through VISE, including Wallet transfers. Keep a backup of your save. No money is needed to test switching Wallet tabs and selecting amounts.
- Supported controls include buttons, links, checkboxes, radio groups, `<details>/<summary>` disclosures, text field focus, sliders, selects, directional navigation and Back. Tap a native slider along its horizontal or vertical axis. The adapter respects reversed direction. Dropdown `<select>` controls focus on the first tap and step through enabled visible options on subsequent taps (skipping disabled, hidden, inert, `aria-disabled` and disabled `<optgroup>` options). Listbox `<select size>` and `multiple` selects tap visible rows directly (including after scrolling via `scrollTop` revision tracking) and reject disabled or unchanged rows while repainting focus when tapped unfocused. Controller Left/Right clamps across enabled options while A wraps. Selection state is tracked by `selectedIndex` and `scrollTop`, and `<summary>` disclosures track their parent `<details>.open` state so stale taps are rejected even when options share the same `value` or a disclosure is toggled externally. If a label changes its target or a slider changes direction before the tap arrives, wait for the updated frame and tap again. The selected app still decides what each action does. Apps that draw custom canvases or require their own pad handling need separate support. The renderer does not provide desktop file permissions, arbitrary networking, password entry, persistent browser storage, or a native Android keyboard for page text fields. Closing an app discards its browser session.
- The renderer only serves the selected app's files and the shared SDK. It sends pictures through VISE's local script directory. It does not expose a web server. PengVIn uses a private Unix socket. Vodka uses an ephemeral loopback UDP port. Run a separate renderer for each game process. Keep the generated environment file private.

## Prepare

Run these commands from the directory containing `phonekit/adapter.py`, in the extracted desktop archive or the repository. Keep the Python environment and phone-kit checkout outside the managed installation. The renderer needs Python 3.11+, Pillow and Playwright. It uses the system `chromium` when available.

```bash
work="$HOME/.local/share/ifruit-phone-kit"
mkdir -p "$work"
python3 -m venv "$work/env"
"$work/env/bin/pip" install playwright==1.66.1 Pillow==13.0.0
command -v chromium || "$work/env/bin/playwright" install chromium
git clone https://github.com/dazacode/phone-kit.git "$work/phone-kit"
src="$work/phone-kit"
git -C "$src" checkout --detach 68df9af4c6cd1683506b50d72fdfa47049b6f77d
```

Choose one profile. Replace the example directory with your active profile.

```bash
# PengVIn
vise="/path/to/mods/.pengvin/data/vise"
install_dir="$vise/user-scripts"
frames="$vise/scripts"
mode=(--pengvin)
```

```bash
# Vodka under Proton
install_dir="/path/to/runner/scripts"
frames="$install_dir"
mode=()
```

The following install command writes only `ifruit_phone_kit.luau` and refuses to replace an existing file. VISE needs to have been installed already.

```bash
mkdir -p "$install_dir"
python3 phonekit/adapter.py install --source "$src" --scripts "$install_dir"
```

## Play

Start the renderer before the game. The example uses two upstream apps. You can pass one to eight app folders containing `app.json` and their local page files. The number of free tiles depends on what else is installed.

```bash
session=$(mktemp -d)
"$work/env/bin/python" phonekit/adapter.py run "${mode[@]}" \
  --source "$src" --scripts "$frames" --env "$session/kit.env" \
  --apps "$src/docs/gallery" "$src/examples/dazacode.phone-wallet/scripts/phone_kit/apps/wallet" &
renderer=$!
```

After **Ready for VISE**, launch the game from the same shell so the selected game process inherits the private renderer address. Keep the shell open. Avoid tracing shell commands or publishing the environment file.

```bash
(
  source "$session/kit.env"
  export IFRUIT_PHONE_KIT
  # Run your usual PengVIn or Proton launch command here.
)
```

Open iFruit and look for **Gallery** and **Wallet** on the phone or in Apps. In the shadcn-vi components gallery, switch from Account to Settings, toggle Alerts and tap the slider. In Wallet, choose Withdraw and then an amount. Check the transfer button's label. Pressing that button transfers game money. Use Android Back or the game's Back button to return. A physical press or hold takes priority over remote input. After a page changes, wait for a fresh picture before tapping again.

When you finish, stop the renderer with Ctrl+C in the foreground, or send it SIGTERM using `kill "$renderer"` from the same shell. Use a new private environment file and renderer at each game launch. If a tile is missing, check that both processes use the same profile, the game inherited the environment, VISE has room, and no competing phone-kit plugin is enabled.

## Remove

Close the game and renderer. From the same extracted version, with the same directory variables, run the command below. It checks the generated script against the original source and leaves local edits intact.

```bash
python3 phonekit/adapter.py remove --source "$src" --scripts "$install_dir"
```

## Developer checks

In a source checkout, point `IFRUIT_KIT_SOURCE` at the pinned upstream tree and `IFRUIT_LUAU` at a Luau CLI. The first test executes both runners' dispatch paths in the generated runtime with simulated game services. The browser tests run Chromium with the actual SDK, Gallery and Wallet plus a separate control fixture. The transport test starts both renderer modes without a game or handset. With both variables and `IFRUIT_KIT_PYTHON` set, `scripts/check.sh` includes the same tests.

```bash
export IFRUIT_KIT_SOURCE="$src"
export IFRUIT_KIT_PYTHON="$work/env/bin/python"
"$IFRUIT_KIT_PYTHON" -m unittest discover -s phonekit
```

The upstream runtime and page SDK are by dazacode and are used under the [MIT license](https://github.com/dazacode/phone-kit/blob/68df9af4c6cd1683506b50d72fdfa47049b6f77d/LICENSE-MIT). The generated script includes that notice. Companion ships the adapter separately from the upstream checkout and apps.
