#!/usr/bin/env bash
# Installs and enables the user systemd unit for the shared iFruit host relay.
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
address=""
port="8768"
vodka_port="8769"
dry_run=0

usage() {
    cat <<'EOF'
Usage: ./relay/install-relay.sh --address <PC_IP> [--port 8768] [--vodka-port 8769] [--dry-run]

Installs ifruit-relay.py to ~/.local/libexec/ifruit-relay.py and configures
~/.config/systemd/user/ifruit-companion.service so your Android app can connect
to a single address for both PengVIn and Vodka.

Options:
  --address <IP>     Tailscale IP (recommended) or private LAN IP; avoid 0.0.0.0 on untrusted networks (token/PIN travel over plain HTTP)
  --port <PORT>      Relay listen port (default: 8768)
  --vodka-port <P>   Local Vodka/FruitBowl HTTP port (default: 8769)
  --dry-run          Print the unit file and actions without modifying anything
  -h, --help         Show this help message
EOF
}

while (( $# )); do
    case "$1" in
        --address)
            address="${2:-}"
            shift 2
            ;;
        --port)
            port="${2:-}"
            shift 2
            ;;
        --vodka-port)
            vodka_port="${2:-}"
            shift 2
            ;;
        --dry-run)
            dry_run=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            printf 'Unknown option: %s\n\n' "$1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

if [[ -z "$address" ]]; then
    printf 'Error: --address is required.\n\n' >&2
    usage >&2
    exit 1
fi

relay_dst="$HOME/.local/libexec/ifruit-relay.py"
unit_dst="$HOME/.config/systemd/user/ifruit-companion.service"

unit_content=$(cat <<EOF
[Unit]
Description=GTA VI iFruit Companion relay (PengVIn + Vodka)
StartLimitIntervalSec=0

[Service]
Type=simple
RuntimeDirectory=ifruit-companion
RuntimeDirectoryMode=0700
RuntimeDirectoryPreserve=yes
ExecStart=/usr/bin/python3 %h/.local/libexec/ifruit-relay.py --address ${address} --port ${port} --vodka-port ${vodka_port}
Restart=on-failure
RestartSec=5
NoNewPrivileges=yes

[Install]
WantedBy=default.target
EOF
)

if (( dry_run )); then
    printf 'Would install: %s -> %s\n' "$script_dir/ifruit-relay.py" "$relay_dst"
    printf 'Would write:   %s\n\n%s\n\n' "$unit_dst" "$unit_content"
    printf 'Would run:     systemctl --user daemon-reload && systemctl --user enable ifruit-companion.service && systemctl --user restart ifruit-companion.service\n'
    exit 0
fi

install -Dm755 "$script_dir/ifruit-relay.py" "$relay_dst"
mkdir -p "$(dirname -- "$unit_dst")"
printf '%s\n' "$unit_content" > "$unit_dst"

systemctl --user daemon-reload
systemctl --user enable ifruit-companion.service
systemctl --user restart ifruit-companion.service

cat <<EOF
Installed and (re)started ifruit-companion.service on http://${address}:${port}
  PengVIn upstream: \$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock
  Vodka upstream:   http://127.0.0.1:${vodka_port}

Next steps:
  1. Keep the same "token" and "pin" in:
     - PengVIn: <mods-dir>/.pengvin/data/ifruit-companion/companion.json
     - Vodka:   <prefix>/AppData/Local/larp/ifruit_companion.json (with "port_http": ${vodka_port})
  2. Pair the Android APK to http://${address}:${port} using that token and PIN.
EOF
