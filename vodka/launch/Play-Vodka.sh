#!/usr/bin/env bash
# Linux / Proton / ViceLauncher reference wrapper for Vodka.
# Shared Vodka entry for the desktop, Steam, and shortcuts.
# Launches the FruitBowl runtime (patched vodka + VISE/iFruit Companion bridge)
# by default; pass --stock (or --vanilla) for the unmodded runtime.
set -euo pipefail

# Steam runs shortcuts inside its runtime. Start Proton on the host so its own
# runtime can select the host's Vulkan driver. Keep the Steam shortcut active
# for the lifetime of the host service and forward Steam's Stop request.
if [[ ${VODKA_HOST_SERVICE:-0} != 1 && (
      ${SteamAppId:-0} != 0 || ${SteamGameId:-0} != 0 ||
      ${XDG_SESSION_DESKTOP:-} == gamescope) ]]; then
    unit="vodka-steam-$BASHPID"
    host_environment=(--setenv=VODKA_HOST_SERVICE=1 "--setenv=VODKA_STEAM_APP_ID=${SteamAppId:-0}")
    for variable in DISPLAY WAYLAND_DISPLAY XAUTHORITY XDG_SESSION_DESKTOP XDG_CURRENT_DESKTOP XDG_SESSION_TYPE HYPRLAND_INSTANCE_SIGNATURE SDL_GAMECONTROLLERCONFIG; do
        if [[ -v "$variable" ]]; then
            host_environment+=("--setenv=$variable=${!variable}")
        fi
    done
    # Gamescope may intentionally pass only an X11 display to games.
    for variable in DISPLAY WAYLAND_DISPLAY XAUTHORITY; do
        if [[ ! -v "$variable" ]]; then host_environment+=("--setenv=$variable="); fi
    done
    stop_vodka() {
        systemctl --user stop "$unit.service" >/dev/null 2>&1 || true
    }
    trap stop_vodka TERM INT HUP
    systemd-run --user --quiet --wait --pipe --collect --service-type=exec \
        --unit="$unit" "${host_environment[@]}" -- /usr/bin/bash "$(realpath -- "${BASH_SOURCE[0]}")" "$@" &
    wait "$!"
    exit $?
fi

launcher_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
vice_launcher="$HOME/.local/bin/vicelauncher"
port_dir="$launcher_dir/../ViceLauncher-ports/vodka"
save_dir="$launcher_dir/../data/7952987A/saves"
prefix_saves="$port_dir/compatdata/pfx/drive_c/users/steamuser/AppData/Local/larp/data/7952987A/saves"

fail() {
    printf 'Vodka: %s\n' "$1" >&2
    if [[ ! -t 2 ]] && command -v notify-send >/dev/null; then
        notify-send Vodka "$1" || true
    fi
    exit 1
}

# The former Games-drive shortcut forwarded this switch. The current title
# already opens fullscreen under Hyprland and the Steam gaming session.
if [[ ${1:-} == --fullscreen ]]; then shift; fi
fruitbowl=1
if [[ ${1:-} == --fruitbowl ]]; then
    shift
elif [[ ${1:-} == --stock || ${1:-} == --vanilla ]]; then
    fruitbowl=0
    shift
fi
if (( $# )); then fail "Use --stock for the unmodded runtime or ViceLauncher for port options."; fi

[[ -x "$vice_launcher" && -f "$port_dir/app/run-vicelauncher.cmd" &&
   -f "$port_dir/app/vodka.exe" && -d "$port_dir/app/mods" ]] ||
    fail "The Vodka install is incomplete. Check it in ViceLauncher."
[[ -d "$save_dir" && "$prefix_saves" -ef "$save_dir" ]] ||
    fail "The ViceLauncher prefix does not point to the shared story saves."

# Keep repeated shortcut clicks from starting simultaneous runs.
exec 9>"${XDG_RUNTIME_DIR:?}/gta-vi-vodka.lock"
flock --nonblock 9 || fail "Vodka is already launching or running."
if pgrep -u "$UID" -ix 'pengvin|larp\.exe|vodka(-fruitbowl)?\.exe|victory(-amd)?\.exe' >/dev/null ||
   pgrep -u "$UID" -if '[\\/](vodka(-fruitbowl)?|larp|victory(-amd)?)\.exe run .*--execute' >/dev/null; then
    fail "Close the running GTA VI port before launching Vodka."
fi

# This entry also runs in Steam sessions where AppImage FUSE mounting can fail.
export APPIMAGE_EXTRACT_AND_RUN=1
unset LARP_MODS_DIR LARP_NO_MODS
export VODKA_FRUITBOWL=$fruitbowl
if (( fruitbowl )); then
    [[ -f "$port_dir/app/vodka-fruitbowl.exe" &&
       -f "$port_dir/app/plugins/ifruit-companion.asi" &&
       -f "$port_dir/app/vise_core.dll" ]] || fail "The FruitBowl runtime is incomplete."
    # VISE is an xinput1_4.dll proxy and Wine only loads it with a native
    # override. ViceLauncher takes WINEDLLOVERRIDES from settings.json
    # (protonExtraEnv) and its cached prefix marker, which both carry the list
    # below. Keep this export as the fallback for an older/unseeded cache: the
    # ViceLauncher --run path only applies cached overrides for an unchanged
    # prefix signature and never records a fresh dump itself.
    overrides=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["overrides"])' \
        "$port_dir/compatdata/.vicelauncher-prefix.json" 2>/dev/null) ||
        fail "Run a normal Vodka launch once so ViceLauncher prepares its prefix."
    [[ -n "$overrides" ]] || fail "The Vodka prefix has no cached DLL overrides."
    case ";$overrides;" in
        *";xinput1_4="*) ;;
        *) overrides="xinput1_4=n,b;$overrides" ;;
    esac
    export WINEDLLOVERRIDES="$overrides"
fi
map_helper="$HOME/.local/share/vice-map-overlay/gamescope-map"
if [[ -x "$map_helper" && -n ${DISPLAY:-} ]] &&
   xprop -root GAMESCOPE_PID 2>/dev/null | grep -q '^GAMESCOPE_PID(CARDINAL) = [0-9]'; then
    "$map_helper" &
    map_pid=$!
    cleanup_map() { kill "$map_pid" 2>/dev/null || true; }
    trap cleanup_map EXIT
    "$vice_launcher" --run vodka
else
    exec "$vice_launcher" --run vodka
fi
