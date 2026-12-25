# Shared Host Relay (`ifruit-relay.py`)

## Automatic setup in v0.4.1

The game starts the embedded Go relay automatically. Scan the QR at [desktop setup](http://127.0.0.1:18767/), install the local APK if needed and return to the page to pair. A short-lived code is consumed only after confirmation. One code pairs one client. The managed process stops with the game.

For a standalone native build run `go build -o ifruit-relay .` in `pengvin/ifruit-companion/native`. Pass `--config` with the game’s pairing file and either `--socket` for PengVIn or `--vodka-port 8769` for Vodka. Use `--address` to select a private IPv4 address. For a managed-by-you installation, set `IFRUIT_AUTO_RELAY=0` on the game.

## Optional Python compatibility service

The following instructions apply to the separate Python relay. Its older QR format embeds persistent credentials. Keep the terminal output private.

The relay gives the Android companion app **one stable HTTP endpoint** (default port `8768`) whether you launch **PengVIn** or **Vodka**.

## Why use the relay?

1. **Preserves PengVIn's network isolation** — PengVIn runs GTA VI inside an isolated network namespace. The native mod exposes a private Unix socket (`$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock`, mode `0600`) instead of opening a network port inside the game.
2. **Avoids the ViceLauncher MCP port conflict** — ViceLauncher's built-in MCP server listens on `127.0.0.1:8765`, which is FruitBowl's default HTTP port. Moving Vodka to `8769` and exposing the relay on `8768` keeps all three services conflict-free.
3. **One pairing for both ports** — When PengVIn is running, the relay connects to its Unix socket; otherwise it forwards to Vodka at `127.0.0.1:8769`. If neither game is running, it returns `503 Service Unavailable`.

## Install as a user systemd service (Linux)

```sh
chmod +x relay/install-relay.sh
./relay/install-relay.sh --address <YOUR_TAILSCALE_OR_LAN_IP>
```

Use `--dry-run` first if you want to preview the generated unit file. You can also copy `relay/ifruit-companion.service.example` manually to `~/.config/systemd/user/ifruit-companion.service` and replace `<PC_IP>`.

## Run manually (foreground)

```sh
python3 relay/ifruit-relay.py --address <YOUR_TAILSCALE_OR_LAN_IP> --port 8768 --vodka-port 8769
```

Optional flags:

- `--socket /path/to/pengvin.sock` — override the default `$XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock`.
- `--show-qr` — print terminal QR codes for the built-in Web Companion URL (`http://<addr>:<port>/#t=...&pin=...`) and Android deep-link (`ifruit://pair?host=...&t=...&pin=...`), reading credentials from `--config <path>` (auto-checks standard PengVIn/Vodka paths), `--token`, and `--pin`.

Without a runtime directory or Unix socket support, the relay connects directly to Vodka. The relay serves the built-in single-page **Universal Web Companion** at `GET /` (even before a game launches, with CSP and `#t=&pin=` URL fragment pairing), tunnels RFC 6455 WebSockets at `GET /api/ws`, and forwards `GET /api/status`, `GET /stream`, and `POST` requests to `/api/config`, `/api/unlock`, `/api/lock`, `/api/input`, `/api/input/seq`, `/api/touch`, `/api/look`, `/api/camera`, `/api/aim`, and `/api/resync`. Use the game itself for local administration.

The relay retries a status read when a reused game connection closes. It never replays a tap or a sequence after a lost reply. When connected to Vodka, the relay checks the pairing and the game's status before acknowledging a stow. A successful response means it accepted the request. Each Back press also requires a new frame while the phone is visible.

Run `python3 -m unittest discover -s relay -v` in the repository root to test the relay against a local stand-in for the game.

## Share one pairing between PengVIn and Vodka

Both ports accept the same `token` (16+ characters) and `pin` (4 digits) via `Authorization: Bearer <token>:<pin>` or `X-iFruit-Token` + `X-iFruit-Pin` headers, or legacy `?t=<token>&pin=<pin>` query parameters:

- **PengVIn:** `<mods-dir>/.pengvin/data/ifruit-companion/companion.json`
  ```json
  {
    "token": "<same-token>",
    "pin": "<same-pin>"
  }
  ```
- **Vodka:** `<prefix>/AppData/Local/larp/ifruit_companion.json` (`LARP_PHONE_PORT` defaults to 8769 and must match `--vodka-port`).

Copy the `token` and `pin` from whichever one you want as the source of truth into the other, then pair your Android APK once to `http://<YOUR_TAILSCALE_OR_LAN_IP>:8768`.

> Security note: HTTP is unencrypted. The current Android app uses authentication headers by default. Browser and legacy requests can expose credentials in URLs. Prefer binding the relay to a Tailscale IP or private interface and avoid `0.0.0.0` on untrusted networks.
>
> Tip: Keep `companion.json` and `ifruit_companion.json` private (`chmod 600` on Linux). Prefer a Tailscale address if your Wi-Fi router blocks peer-to-peer LAN TCP connections.
