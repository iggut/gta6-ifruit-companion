# SPDX-License-Identifier: GPL-3.0-or-later
"""Run unmodified phone-kit pages on a single local Companion game profile."""

import argparse
import hashlib
import io
import json
import os
import re
import secrets
import shlex
import shutil
import signal
import socket
import time
from contextlib import suppress
from pathlib import Path
from urllib.parse import unquote, urlsplit

HERE = Path(__file__).resolve().parent
SCRIPTS = Path("mod/dazacode.phone-kit/scripts")
RUNTIME = "45bec8c6f4fd820e5e83eb8c7b262f22541ebb065f23773d145cf4be99f48551"
SDK = "ef8c4226497fa39ee60fe780cf2002c2ec619e3284234e4426775841ddc7fa85"
ORIGIN = "https://app.phone-kit"
ENTRY = "ifruit_phone_kit.luau"


def checked(path, digest):
    source = path.read_text(encoding="utf8")
    if hashlib.sha256(source.encode()).hexdigest() != digest:
        raise ValueError(
            f"Unsupported phone-kit source {path}. Expected 0.3.0 from 68df9af."
        )
    return source


def runtime(root):
    source = checked(root / SCRIPTS / "phone_kit_runtime.luau", RUNTIME)
    controls = (HERE / "controls.luau").read_text()

    def edit(old, new):
        nonlocal source
        if source.count(old) != 1:
            raise ValueError(f"Expected a unique phone-kit runtime anchor {old}")
        source = source.replace(old, new)

    edit(
        'vise.events.emit("phone_kit.to_host"', 'vise.events.emit("ifruit:kit_host_v1"'
    )
    edit('vise.events.on("phone_kit.host"', 'vise.events.on("ifruit:kit_page_v1"')
    edit(
        "local function release(key: string)",
        controls + "\nlocal function release(key: string)",
    )
    edit(
        "local function on_frame(path: string, seq: number)",
        "local function on_frame(path: string, seq: number, version: number)",
    )
    edit(
        "{ key = key, name = name, seq = seq }",
        "{ key = key, name = name, seq = seq, version = version, session = session }",
    )
    # Matching dimensions allow PengVIn to reuse an old texture even for
    # distinct keys. Crop the extra columns and rows added in paint().
    edit(
        "D.image(f :: any, 0, 0, D.width(), D.height())",
        """local index = f.seq % 8192
        D.image(f :: any, 0, 0, D.width(), D.height(), nil,
            {0, 0, W/(W+math.floor(index/128)), H/(H+index%128)})""",
    )
    edit(
        "on_frame(msg.path, msg.seq)",
        """if msg.session == session and type(msg.version) == "number" then
            lastSeen = vise.time.clock()
            on_frame(msg.path, msg.seq, msg.version)
        end""",
    )
    # VISE 1.2.2 rejects even apps whose manifest makes the icon optional
    # if the runtime passes a zero picture key.
    edit(
        "local icon_key = nil",
        """local icon_key = nil
            if not a.icon then a.icon = "ifruit-kit-" .. a.id .. ".png" end""",
    )
    edit(
        "local t = msg.t",
        """local t = msg.t
    if t ~= "apps" and t ~= "gone" and (msg.session ~= session or msg.app ~= open_app) then return end""",
    )
    edit(
        'to_host({ t = "close" })',
        """disconnect()
    to_host({ t = "close", session = session })""",
    )
    edit(
        'to_host({ t = "open", app = id })',
        """session += 1
    lastSeen, pingAt = opened_at, opened_at
    vise.events.emit("ifruit:kit_open_v1", "open")
    to_host({ t = "open", app = id, session = session })""",
    )
    edit(
        "for i, p in PAD do",
        """local physical = false
    if t - lastSeen > 4 then close("renderer timeout") return end
    if t >= pingAt then pingAt = t + 0.5 to_host({t="ping",session=session}) end
    for i, p in PAD do
        local checked, heldNow = pcall(vise.input.pad_is_down, p[1])
        if checked and heldNow then physical = true end""",
    )
    edit("if ok and down then", "if ok and down then\n            physical = true")
    edit(
        "run_queued()\n\tlocal now",
        """for k,b in keyboard do
        if vise.input.just_pressed(k) then physical = true to_host({t="pad", b=b}) end
        if vise.input.is_down and vise.input.is_down(k) then physical = true end
    end
    run_queued()
    local now""",
    )
    edit("render(dt)\nend", "render(dt)\n    remoteStep(physical, now)\nend")
    license_text = (root / "LICENSE-MIT").read_text()
    return "--[[\n" + license_text + "\n]]\n" + source


def sdk(root):
    source = checked(root / SCRIPTS / "phone_kit/sdk/phone-kit.js", SDK)
    shim = """
(() => {
    const queue = [];
    const bus = new EventTarget();
    bus.postMessage = m => { if (queue.length < 32) queue.push(JSON.stringify(m)); };
    Object.defineProperty(window, '__ifruitDrain', {value: () => queue.splice(0)});
    window.chrome ??= {};
    Object.defineProperty(window.chrome, 'webview', {value:bus});
})();
"""
    return shim + source.replace(
        "  if (wv) {", (HERE / "touch.js").read_text() + "\n  if (wv) {"
    )


def local(base, relative):
    target = (base / relative).resolve()
    if (
        not target.is_relative_to(base)
        or not target.is_file()
        or target.stat().st_size > 8 << 20
    ):
        raise ValueError("Invalid app resource")
    return target


class Renderer:
    def __init__(self, source, apps, scripts, send):
        from playwright.sync_api import sync_playwright

        self.code = sdk(source)
        self.resources = (source / SCRIPTS / "phone_kit/sdk").resolve()
        self.send, self.scripts = send, scripts
        self.apps, self.meta = {}, {}
        self.page = self.active = self.context = self.session = None
        self.seq = self.revision = 0
        self.paths = []
        self.icons = {}
        self.prefix = "ifruit-kit-" + secrets.token_hex(5)
        for folder in apps:
            name = folder.name
            if not re.fullmatch("[a-z0-9-]{1,40}", name) or name in self.apps:
                raise ValueError(f"Invalid or duplicate app id {name}")
            base = folder.resolve(strict=True)
            meta = json.loads(local(base, "app.json").read_text())
            entry = (
                local(base, meta.get("entry", "index.html"))
                .relative_to(base)
                .as_posix()
            )
            if meta.get("files"):
                raise ValueError(
                    f"{name} needs desktop file access, which this renderer does not grant"
                )
            self.apps[name] = base
            self.meta[name] = {
                "id": name,
                "label": str(meta["label"])[:32],
                "entry": entry,
                "icon": meta.get("icon"),
            }
        self.pw = sync_playwright().start()
        self.browser = self.pw.chromium.launch(
            executable_path=shutil.which("chromium"),
            chromium_sandbox=True,
            args=[
                "--disable-gpu",
                "--disable-background-networking",
                "--disable-component-update",
                "--host-resolver-rules=MAP * ~NOTFOUND",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            ],
        )

    def tiles(self):
        # 1.2.2 requires a nonzero picture key even when app.json has
        # no icon. Keep each renderer's files private and disjoint.
        result = []
        for name, meta in self.meta.items():
            if name not in self.icons:
                if meta["icon"]:
                    data = local(self.apps[name], meta["icon"]).read_bytes()
                    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
                        raise ValueError("Expected a PNG app icon")
                else:
                    page = self.browser.new_page(viewport={"width": 128, "height": 128})
                    try:
                        page.set_content(
                            '<body style="display:grid;place-items:center;margin:0;background:#4d3ae3;color:white;font:bold 72px system-ui">'
                        )
                        page.locator("body").evaluate(
                            "(el,letter) => el.textContent = letter", name[0].upper()
                        )
                        data = page.screenshot(type="png")
                    finally:
                        page.close()
                path = self.scripts / f"{self.prefix}-{name}.png"
                with path.open("xb") as stream:
                    stream.write(data)
                self.icons[name] = path
            result.append(
                {"id": name, "label": meta["label"], "icon": self.icons[name].name}
            )
        return result

    def serve(self, route):
        url = urlsplit(route.request.url)
        path = unquote(url.path)
        if (
            url.scheme != "https"
            or url.netloc != "app.phone-kit"
            or route.request.method != "GET"
        ):
            return route.abort()
        prefixes = {
            "/sdk/": self.resources,
            f"/apps/{self.active}/": self.apps[self.active],
        }
        for prefix, base in prefixes.items():
            if path.startswith(prefix):
                try:
                    file = local(base, path[len(prefix) :])
                except (OSError, ValueError):
                    break
                return route.fulfill(
                    path=file,
                    headers={
                        "Content-Security-Policy": "default-src 'self' data:; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; "
                        "object-src 'none'; connect-src 'self'; form-action 'none'; frame-src 'none'; worker-src 'none'"
                    },
                )
        route.abort()

    def command(self, msg):
        kind = msg.get("t")
        if kind == "hello":
            self.send({"t": "apps", "list": self.tiles()})
        elif kind == "open" and msg.get("app") in self.apps:
            self.close()
            self.active = msg["app"]
            self.session = msg["session"]
            self.prev = self.layout = None
            self.repaint = True
            self.context = self.browser.new_context(
                viewport={"width": 345, "height": 603},
                device_scale_factor=2,
                service_workers="block",
                accept_downloads=False,
            )
            self.context.route("**/*", self.serve)
            self.context.route_web_socket("**/*", lambda ws: ws.close())
            self.context.add_init_script(script=self.code)
            self.page = self.context.new_page()
            self.page.on("popup", lambda page: page.close())
            self.page.set_default_timeout(2500)
            self.page.goto(
                f"{ORIGIN}/apps/{self.active}/{self.meta[self.active]['entry']}"
            )
            self.dispatch({"t": "event", "name": "open", "v": self.active})
        elif not self.page or msg.get("session", self.session) != self.session:
            return
        elif kind == "close":
            self.close()
        elif kind == "touch" and msg.get("revision") == self.revision:
            if self.page.evaluate("m => __ifruit.use(m)", msg):
                self.repaint = True
        elif kind in ("pad", "reply", "event"):
            self.dispatch(msg)
        elif kind == "ping" and self.prev is not None:
            self.frame()

    def dispatch(self, msg):
        self.page.evaluate(
            "m => chrome.webview.dispatchEvent(new MessageEvent('message',{data:m}))",
            msg,
        )

    def frame(self):
        self.send(
            {
                "t": "frame",
                "seq": self.seq,
                "path": self.paths[-1].name,
                "version": self.revision,
                "session": self.session,
                "app": self.active,
            }
        )

    def paint(self):
        if not self.page:
            return
        for body in self.page.evaluate("() => __ifruitDrain()"):
            if not isinstance(body, str) or len(body) > 2048:
                continue
            msg = json.loads(body)
            if isinstance(msg, dict) and msg.get("t") in ("call", "emit", "exit"):
                self.send(dict(msg, session=self.session, app=self.active))
        layout = self.page.evaluate("() => __ifruit.controls()")
        data = self.page.screenshot(type="png")
        if self.prev == data and self.layout == layout and not self.repaint:
            return
        if not self.page.evaluate("v => __ifruit.publish(v)", layout):
            return
        if self.layout != layout or self.repaint:
            self.revision += 1
        self.prev, self.layout, self.repaint = data, layout, False
        self.seq += 1
        path = self.scripts / f"{self.prefix}-{self.seq}.jpg"
        # Avoid displaying an older texture when the game reuses an image
        # allocation. VISE draws just the top-left 690x1206 from these 8192
        # distinct sizes. Neither app layout nor touch coordinates change.
        from PIL import Image

        pad = self.seq % 8192
        with Image.open(io.BytesIO(data)) as screen:
            if screen.size != (690, 1206):
                raise ValueError("Unexpected handset viewport")
            with Image.new("RGB", (690 + pad // 128, 1206 + pad % 128)) as texture:
                texture.paste(screen)
                with path.open("xb") as f:
                    texture.save(f, format="JPEG", quality=88)
        self.paths.append(path)
        if len(self.paths) > 16:
            self.paths.pop(0).unlink(missing_ok=True)
        self.frame()

    def close(self):
        if self.context:
            self.context.close()
            self.context = self.active = self.page = self.session = None

    def shutdown(self):
        self.close()
        self.browser.close()
        self.pw.stop()
        for path in [*self.paths, *self.icons.values()]:
            path.unlink(missing_ok=True)


def run(args):
    from playwright.sync_api import Error

    with socket.socket(
        socket.AF_UNIX if args.pengvin else socket.AF_INET, socket.SOCK_DGRAM
    ) as sock:
        if args.pengvin:
            endpoint = str(args.env.resolve().with_name("pk-" + secrets.token_hex(5)))
            if len(os.fsencode(endpoint)) > 101:
                raise ValueError("Use a shorter directory for --env")
            sock.bind(endpoint)
        else:
            sock.bind(("127.0.0.1", 0))
            endpoint = sock.getsockname()[1]
        tag = secrets.token_hex(32).encode()
        peer = None

        def send(msg):
            body = json.dumps(msg, separators=(",", ":"), ensure_ascii=False).encode()
            if peer and len(body) <= 2048:
                sock.sendto(tag + body, peer)
                if args.verbose and msg["t"] != "frame":
                    print("page", msg["t"], flush=True)

        host = spec = None
        try:
            host = Renderer(
                args.source, args.apps, args.scripts.resolve(strict=True), send
            )
            spec = f"IFRUIT_PHONE_KIT={shlex.quote(str(endpoint))}:{tag.decode()}\n"
            with os.fdopen(
                os.open(args.env, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w"
            ) as f:
                f.write(spec)
            print("Ready for VISE", flush=True)
            deadline = last = time.monotonic()
            while True:
                sock.settimeout(
                    max(0.001, deadline - time.monotonic()) if host.page else 0.5
                )
                try:
                    data, addr = sock.recvfrom(2113)
                except TimeoutError:
                    data = b""
                try:
                    if (
                        data
                        and (not peer or addr == peer)
                        and len(data) <= 2112
                        and secrets.compare_digest(data[:64], tag)
                    ):
                        msg = json.loads(data[64:])
                        if not isinstance(msg, dict) or (
                            not peer and msg.get("t") != "hello"
                        ):
                            continue
                        if peer is None:
                            sock.connect(addr)
                        peer, last = addr, time.monotonic()
                        if args.verbose and msg.get("t") not in ("ping", "reply"):
                            print("VISE", msg.get("t"), msg.get("key", ""), flush=True)
                        host.command(msg)
                    now = time.monotonic()
                    if host.page and now - last > 5:
                        host.close()
                    if host.page and now >= deadline:
                        host.paint()
                        deadline = now + 0.10
                except (Error, ValueError, OSError, KeyError) as err:
                    print(
                        "Renderer stopped the page:",
                        str(err).splitlines()[0][:200],
                        flush=True,
                    )
                    send({"t": "exit", "app": host.active, "session": host.session})
                    host.close()
        except KeyboardInterrupt:
            # The game normally exits (and closes its socket) first.
            if peer:
                with suppress(OSError):
                    send({"t": "gone"})
        finally:
            if host:
                host.shutdown()
            if args.pengvin:
                for name in (endpoint, endpoint + ".game"):
                    if Path(name).is_socket():
                        Path(name).unlink()
            if (
                spec
                and not args.env.is_symlink()
                and args.env.is_file()
                and args.env.read_bytes() == spec.encode()
            ):
                args.env.unlink()


def interrupted(_signal, _frame):
    raise KeyboardInterrupt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("install", "remove", "run"))
    parser.add_argument(
        "--source", type=Path, required=True, help="Pinned phone-kit source directory"
    )
    parser.add_argument(
        "--scripts", type=Path, required=True, help="VISE script directory"
    )
    parser.add_argument(
        "--env", type=Path, help="New private launcher environment file"
    )
    parser.add_argument(
        "--pengvin", action="store_true", help="Use a private Linux filesystem socket"
    )
    parser.add_argument("--verbose", action="store_true")
    parser.add_argument(
        "--apps", nargs="+", type=Path, help="Directories containing app.json"
    )
    args = parser.parse_args()
    if args.action == "run":
        if not args.env or not args.apps or len(args.apps) > 8:
            parser.error("run requires --env and one to eight --apps folders")
        signal.signal(signal.SIGTERM, interrupted)
        run(args)
        return
    path = args.scripts / ENTRY
    body = runtime(args.source).encode()
    if args.action == "remove":
        if path.is_symlink() or path.read_bytes() != body:
            parser.error("Refusing to remove a changed script")
        path.unlink()
    else:
        if (args.scripts / "phone_kit_runtime.luau").exists():
            parser.error("Disable the original phone-kit runtime first")
        with path.open("xb") as f:
            f.write(body)


if __name__ == "__main__":
    main()
