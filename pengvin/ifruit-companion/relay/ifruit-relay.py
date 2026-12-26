#!/usr/bin/env python3
"""Low-latency relay connecting the paired Android APK to the running GTA VI port.

Features:
- Automatic upstream selection: prefers PengVIn's Unix domain socket, falls back to Vodka HTTP.
- Latest-frame-wins MJPEG pump on GET /stream: drains upstream continuously and drops stale
  intermediate frames so large high-detail Gallery photos never build TCP backlog latency.
- Normalizes chunked upstream /stream responses to unchunked Connection: close HTTP/1.1 so both
  standard HTTP clients (curl, browsers) and the Android APK parse frames cleanly.
- Bounded request headers/bodies, read/write/idle timeouts, and framed HTTP/1.1 keep-alive on
  both PengVIn and Vodka connections to prevent memory exhaustion and connection lockouts.
- Server-side multi-level stow on POST /api/lock when connected to Vodka: checks phone_visible
  and live frame progression before every Back press so locking from inside Gallery/Pictures
  backs out completely and never sends an extra B press that would make the character crouch.
"""

import argparse
import asyncio
import json
import os
import socket
from pathlib import Path
from urllib.parse import parse_qsl, urlencode


UNAVAILABLE = (
    b"HTTP/1.1 503 Service Unavailable\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
BAD_REQUEST = (
    b"HTTP/1.1 400 Bad Request\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
UNAUTHORIZED = (
    b"HTTP/1.1 401 Unauthorized\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
REQUEST_TIMEOUT = (
    b"HTTP/1.1 408 Request Timeout\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
PAYLOAD_TOO_LARGE = (
    b"HTTP/1.1 413 Payload Too Large\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
HEADERS_TOO_LARGE = (
    b"HTTP/1.1 431 Request Header Fields Too Large\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)

MAX_HEADER_BYTES = 16 * 1024
MAX_REQUEST_BODY_BYTES = 64 * 1024
MAX_RESPONSE_BODY_BYTES = 4 * 1024 * 1024
MAX_PART_BYTES = 4 * 1024 * 1024
MAX_CHUNK_LINE_BYTES = 256
MAX_CONNECTIONS = 32
STREAM_READER_LIMIT = 64 * 1024

HEADER_READ_TIMEOUT_S = 5.0
KEEPALIVE_IDLE_TIMEOUT_S = 15.0
BODY_READ_TIMEOUT_S = 10.0
UPSTREAM_IO_TIMEOUT_S = 10.0
STREAM_WRITE_TIMEOUT_S = 15.0

STOW_MAX_PRESSES = 8
STOW_POLL_DELAY_S = 0.22
STOW_TAIL_DELAY_S = 0.20

_HEX_BYTES = frozenset(b"0123456789abcdefABCDEF")

# Vodka sees relay traffic as localhost, including requests from the network.
# Only expose the companion API, never local pairing/administration routes.
COMPANION_ROUTES = {
    "GET": {"/", "/api/status", "/api/ws", "/stream"},
    "POST": {"/api/unlock", "/api/lock", "/api/input", "/api/input/seq", "/api/resync", "/api/touch", "/api/look", "/api/camera", "/api/config"},
}

WEB_COMPANION_CSP = (
    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; "
    "img-src 'self' blob:; connect-src 'self' ws: wss:"
)

WEB_COMPANION_HTML = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,viewport-fit=cover">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="theme-color" content="#070711">
<title>iFruit Companion</title>
<style>
*{box-sizing:border-box;-webkit-tap-highlight-color:transparent;user-select:none}
html,body{margin:0;height:100%;overflow:hidden;background:#070711;color:#fcfaff;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;touch-action:none}
#notice{position:fixed;top:8%;left:50%;transform:translateX(-50%);background:#251c38;color:white;padding:12px 18px;border-radius:14px;z-index:50;pointer-events:none}
#view-only{position:fixed;bottom:calc(24px + env(safe-area-inset-bottom));left:50%;transform:translateX(-50%);padding:5px 11px;background:rgba(12,11,24,.84);color:#eeeafc;border-radius:12px;font-size:12px;white-space:nowrap;pointer-events:none}
#app{position:relative;width:100%;height:100%;display:flex;align-items:center;justify-content:center}
#screen{max-width:100%;max-height:100%;aspect-ratio:1/2;object-fit:contain;display:block;pointer-events:auto}
#standby,#sheet-bg,#setup{position:fixed;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center}
#standby{background:radial-gradient(circle at 30% 15%,#3b2869,#12111e 55%,#070711);gap:10px;text-align:center;padding:24px}
#standby h1{margin:0;font-size:32px;letter-spacing:-0.04em}
#standby p{margin:0;color:#bab8ce;font-size:15px}
.hidden{display:none!important}
#handle{position:fixed;bottom:0;left:50%;transform:translateX(-50%);width:150px;height:40px;display:flex;align-items:flex-end;justify-content:center;padding-bottom:10px;z-index:20}
#handle::after{content:"";width:108px;height:5px;border-radius:3px;background:rgba(255,255,255,.55)}
#sheet-bg{background:rgba(5,5,16,.55);justify-content:flex-end;z-index:30}
#sheet{width:min(520px,calc(100% - 20px));margin:10px;padding:14px;border-radius:22px;background:#171625;border:1px solid rgba(255,255,255,.12)}
.row{display:flex;gap:8px;margin-top:8px;align-items:center}
.row.top{margin-top:0;justify-content:space-between;padding:0 4px 6px}
.stats{color:#bab8ce;font-size:13px}
button{flex:1;min-height:46px;border:0;border-radius:14px;background:rgba(255,255,255,.1);color:#f8f6ff;font-size:15px;font-weight:500;cursor:pointer}
button:disabled{opacity:.4;cursor:default}
button:enabled:active{transform:scale(.97);background:rgba(255,255,255,.18)}
button.primary{background:#c6b6ff;color:#23173b;font-weight:700}
button.close{flex:0 0 42px;min-height:42px;background:transparent;font-size:22px}
#cam-bar{position:fixed;left:0;right:0;bottom:0;padding:10px 12px calc(16px + env(safe-area-inset-bottom));z-index:25;max-width:520px;margin:0 auto}
#setup{background:#12111e;padding:24px;z-index:40}
#setup form{width:min(420px,100%);display:flex;flex-direction:column;gap:10px}
#setup h2{margin:0 0 4px;font-size:26px}
input{width:100%;min-height:48px;border-radius:14px;border:1px solid rgba(255,255,255,.14);background:#1c1a2c;color:#fff;padding:0 14px;font-size:15px}
.msg{color:#ffb8ac;font-size:13px;min-height:18px}
</style>
</head>
<body>
<div id="notice" role="status" class="hidden"></div>
<div id="app">
  <img id="screen" alt="iFruit live screen" draggable="false">
</div>
<div id="standby">
  <h1>iFruit</h1>
  <p id="status-text">Tap to wake</p>
  <button id="standby-setup" style="flex:0;padding:0 20px;background:transparent;color:#e2e0ff">Setup</button>
</div>
<div id="view-only" role="status" class="hidden">View only · Use in-game controls</div>
<div id="handle" class="hidden" aria-label="Controls"></div>
<div id="cam-bar" class="hidden">
  <div class="row">
    <button class="primary" data-cam="take">&#9673; Photo</button>
    <button data-cam="selfie">Selfie</button>
    <button data-cam="light">Light</button>
  </div>
  <div class="row">
    <button data-cam="zoom_out">&minus;</button>
    <button data-cam="zoom_in">+</button>
    <button id="btn-gyro">Gyro off</button>
    <button data-cam="exit">Exit</button>
  </div>
</div>
<div id="sheet-bg" class="hidden">
  <div id="sheet">
    <div class="row top"><strong>iFruit</strong><span class="stats" id="stats"></span><button class="close" id="close-sheet">&times;</button></div>
    <div class="row">
      <button data-btn="LEFT">Left</button><button data-btn="UP">Up</button><button data-btn="DOWN">Down</button><button data-btn="RIGHT">Right</button>
    </div>
    <div class="row">
      <button data-btn="B">Back</button><button data-btn="A">Select</button><button data-btn="X">X</button><button data-btn="Y">Y</button>
    </div>
    <div class="row">
      <button data-btn="LB">LB</button><button data-btn="RB">RB</button><button id="btn-setup">Setup</button><button class="primary" id="btn-stow">Stow</button>
    </div>
    <div class="row">
      <button id="btn-fps">60 FPS</button><button id="btn-qual">Bal 62</button>
    </div>
    <p id="managed-hint" class="stats hidden">Swipe to move the highlight. Tap anywhere to select. Tap with two fingers to go back.</p>
    <p id="back-hint" class="stats hidden">While the app starts, use Back or tap with two fingers to go back.</p>
  </div>
</div>
<div id="setup" class="hidden">
  <form id="setup-form">
    <h2>iFruit Companion</h2>
    <p class="stats" style="margin:0 0 8px">Enter your pairing token and PIN (or scan the relay QR code).</p>
    <input id="in-token" placeholder="Token" autocomplete="off" required>
    <input id="in-pin" placeholder="PIN" inputmode="numeric" autocomplete="off">
    <div class="msg" id="setup-msg"></div>
    <button class="primary" type="submit">Save and connect</button>
  </form>
</div>
<script>
(() => {
  const $ = id => document.getElementById(id);
  const screen = $('screen'), standby = $('standby'), statusText = $('status-text');
  const handle = $('handle'), camBar = $('cam-bar'), sheetBg = $('sheet-bg'), setup = $('setup');
  const stats = $('stats'), btnFps = $('btn-fps'), btnQual = $('btn-qual'), btnGyro = $('btn-gyro');
  const FPS_STEPS = [60, 30, 15], QUAL_STEPS = [[45,'Low 45'],[62,'Bal 62'],[82,'High 82']];
  let creds = {t: localStorage.getItem('ifruit_t') || '', pin: localStorage.getItem('ifruit_pin') || ''};
  if (location.hash.length > 1) {
    const p = new URLSearchParams(location.hash.slice(1));
    if (p.get('t')) {
      creds = {t: p.get('t'), pin: p.get('pin') || ''};
      localStorage.setItem('ifruit_t', creds.t);
      localStorage.setItem('ifruit_pin', creds.pin);
    }
    history.replaceState(null, '', '/');
  }
  let ws = null, wsTimer = null, pollTimer = null, pollGeneration = 0;
  let streamLive = false, streaming = false, retryTimer = null, retryDelay = 350;
  let noticeTimer;
  function declined(reason) {
    const messages = new Map([
      ['busy', 'Input queue full'], ['unfocused', 'Bring the game into focus'],
      ['loading', 'Game still loading'], ['camera_inactive', 'Open the phone camera first'],
      ['phone_app_view_only', 'Use in-game controls for this app'],
      ['phone_app_back_only', 'Only Back is available while the app starts'],
      ['stale_route', 'Phone app changed. Input discarded.'],
      ['uinput_unavailable', 'Camera input unavailable on the PC']
    ]);
    const notice = $('notice');
    notice.textContent = messages.get(reason) || 'Game declined the command';
    notice.classList.remove('hidden');
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => notice.classList.add('hidden'), 3000);
  }
  let st = {phone_visible:false, camera:false, stream_fps:60, jpeg_quality:62};
  // Older hosts scope only registered apps. New hosts scope keyboard, touch
  // and camera commands, including the final release of an interrupted drag.
  const inputRoute = s => (s.scoped_input === true || s.managed_app) ? (s.route_id ?? 0) : 0;
  const withRoute = (query, route) => route ? `${query}${query ? '&' : ''}route_id=${route}` : query;
  let inputGeneration = 0, focused = document.hasFocus?.() ?? true;
  let pointerDown = false, gyroOn = false, lastAim = null, lastSpan = 0, lastOri = null;
  let edgeBack = false, edgeBackReady = false, gesture = null;
  let rafId = 0, pendingTouch = null, pendingLookDx = 0, pendingLookDy = 0, hasPendingLook = false;
  const qs = () => `t=${encodeURIComponent(creds.t)}&pin=${encodeURIComponent(creds.pin)}`;
  const authHeaders = () => ({'Authorization': `Bearer ${creds.t}:${creds.pin}`});
  const send = obj => {
    if (ws && ws.readyState === 1) { ws.send(JSON.stringify(obj)); return true; }
    return false;
  };
  const api = (path, extra='', headers=authHeaders()) => fetch(extra ? `${path}?${extra}` : path,
    {method:'POST', headers, signal:AbortSignal.timeout?.(3000)}).catch(()=>{});
  let httpContact = false, sendingTouch = false, httpPress = null;
  const touchQueue = [];
  async function drainTouches() {
    if (sendingTouch) return;
    sendingTouch = true;
    try {
      while (touchQueue.length) {
        const item = touchQueue.shift();
        httpPress = item.down ? item : null;
        await api('/api/touch', item.extra, item.headers);
      }
    } finally { sendingTouch = false; }
  }
  function allowed(type, btn) {
    if (type === 'config') return true;
    if (st.view_only) return false;
    if (type === 'look' || type === 'camera') {
      return focused && streamLive && st.phone_visible && !st.stowing && st.camera;
    }
    if (st.back_only) return type === 'input' && btn === 'B';
    if (st.managed_app) return type === 'input' && ['UP','DOWN','LEFT','RIGHT','A','B'].includes(btn);
    if (!st.menu_touch) return true;
    return type === 'touch' || (type === 'input' && (['UP','DOWN','LEFT','RIGHT','A','B'].includes(btn)
      || (!st.tap_select && ['LB','RB'].includes(btn))));
  }
  const sendOrHttp = (obj, path, extra='', route=inputRoute(st)) => {
    if (!allowed(obj.t, obj.btn)) return;
    if (['input','seq','touch','look','camera'].includes(obj.t)) {
      if (route !== inputRoute(st)) return;
      if (route) obj = {...obj, route_id:route};
      extra = withRoute(extra, route);
    }
    if (obj.t !== 'touch' || obj.down === undefined) {
      if (!send(obj)) {
        const owner = creds;
        const reply = api(path, extra);
        if (obj.route_id) reply.then(async r => {
          if (r?.status !== 409) return;
          const result = await r.json();
          if (owner === creds) declined(result.error);
        }).catch(()=>{});
      }
      return;
    }
    // A release must never overtake its press, even when the socket opens mid-drag.
    if (!httpContact && send(obj)) return;
    const move = httpContact && !!obj.down;
    httpContact = !!obj.down;
    if (touchQueue.at(-1)?.move) touchQueue.pop();
    touchQueue.push({move, extra, route, down:obj.down, headers:authHeaders()});
    drainTouches();
  };
  function press(btn, route=inputRoute(st)) {
    if (st.menu_touch && gesture) cancelTouches();
    sendOrHttp({t:'input', btn}, '/api/input', `btn=${encodeURIComponent(btn)}&ms=55`, route);
  }
  const scheduleFlush = () => {
    if (rafId) return;
    rafId = requestAnimationFrame(() => {
      rafId = 0;
      if (hasPendingLook) {
        const dx = pendingLookDx, dy = pendingLookDy;
        pendingLookDx = 0; pendingLookDy = 0; hasPendingLook = false;
        if (Math.abs(dx) > 0.05 || Math.abs(dy) > 0.05) {
          sendOrHttp({t:'look', dx, dy}, '/api/look', `dx=${dx.toFixed(2)}&dy=${dy.toFixed(2)}`);
        }
      }
      if (pendingTouch) {
        const {point:[x,y], route} = pendingTouch; pendingTouch = null;
        sendOrHttp({t:'touch', x, y, down:1}, '/api/touch', `x=${x.toFixed(4)}&y=${y.toFixed(4)}&down=1`, route);
      }
    });
  };
  function ensureStream() {
    if (!creds.t || streaming || retryTimer !== null) return;
    streaming = true;
    const owner = creds;
    screen.onload = () => {
      if (owner !== creds) return;
      retryDelay = 350;
      if (!streamLive) {
        streamLive = true;
        renderStatus();
      }
    };
    screen.onerror = () => {
      if (owner !== creds || retryTimer !== null) return;
      cancelTouches();
      streaming = streamLive = false;
      retryTimer = setTimeout(() => {
        retryTimer = null;
        if (owner === creds) ensureStream();
      }, retryDelay);
      retryDelay = Math.min(5000, retryDelay * 2);
      renderStatus();
    };
    screen.src = `/stream?${qs()}&r=${Date.now()}`;
  }
  function changePairing(t, pin) {
    cancelTouches();
    stopPoll();
    clearTimeout(wsTimer);
    clearTimeout(retryTimer);
    retryTimer = null;
    retryDelay = 350;
    streaming = streamLive = false;
    st = {phone_visible:false, camera:false, stream_fps:60, jpeg_quality:62};
    renderStatus();
    creds = {t, pin};
    localStorage.setItem('ifruit_t', t);
    localStorage.setItem('ifruit_pin', pin);
    $('setup-msg').textContent = '';
    setup.classList.add('hidden');
    connect();
  }
  function updateConfigUI() {
    const f = st.stream_fps || 60, q = st.jpeg_quality || 62;
    btnFps.textContent = `${f} FPS`;
    const ql = QUAL_STEPS.find(x => Math.abs(x[0]-q) < 10) || [q, `Q ${q}`];
    btnQual.textContent = ql[1];
    stats.textContent = `${f} fps · Q${q}${st.third_person_phone ? ' · 3P' : ''}`;
  }
  function applyStatus(s) {
    // During a handover a camera flag from the outgoing app can linger.
    const route = inputRoute(s);
    if (!Number.isInteger(route) || route < 0 || route > 0xffffffff
        || (s.scoped_input === true && !route)
        || (s.back_only && (s.scoped_input !== true || !s.menu_touch || !s.touch || s.view_only))
        || (s.managed_app && (s.touch || s.menu_touch || s.view_only))) {
      s = {...s, managed_app:false, back_only:false, view_only:true};
    }
    if (s.view_only || s.menu_touch || s.managed_app) s = {...s, camera:false};
    if (!!s.view_only !== !!st.view_only || !!s.menu_touch !== !!st.menu_touch
        || !!s.managed_app !== !!st.managed_app || !!s.tap_select !== !!st.tap_select
        || !!s.back_only !== !!st.back_only
        || !!s.scoped_input !== !!st.scoped_input || inputRoute(s) !== inputRoute(st)) {
      // Drop queued events. Finish only a contact already handed to the transport,
      // so the host can distinguish the next press from this interrupted drag.
      touchQueue.length = 0;
      if (httpPress) {
        const {headers, route} = httpPress;
        touchQueue.push({extra:withRoute('x=0&y=0&down=0&cancel=1', route), headers});
        drainTouches();
      }
      if (httpContact) pointerDown = false;
      httpContact = false;
      cancelTouches();
    } else if (!s.phone_visible || !!s.camera !== !!st.camera) cancelTouches();
    st = s;
    renderStatus();
    updateConfigUI();
  }
  function renderStatus() {
    const vis = !!st.phone_visible && streamLive, cam = !!st.camera;
    $('view-only').classList.toggle('hidden', !(vis && st.view_only));
    $('btn-stow').disabled = !allowed('lock');
    const directional = st.managed_app || (st.menu_touch && st.tap_select && !st.back_only);
    const restricted = !!(directional || st.back_only);
    $('btn-stow').classList.toggle('hidden', restricted);
    $('managed-hint').classList.toggle('hidden', !directional);
    $('back-hint').classList.toggle('hidden', !st.back_only);
    document.querySelectorAll('[data-btn]').forEach(b => {
      b.disabled = !allowed('input', b.dataset.btn);
      b.classList.toggle('hidden', restricted && b.disabled);
    });
    standby.classList.toggle('hidden', vis);
    camBar.classList.toggle('hidden', !(vis && cam));
    handle.classList.toggle('hidden', !(vis && !cam));
    screen.classList.toggle('hidden', !vis);
    if (!vis) {
      statusText.textContent = st.phone_visible ? 'Reconnecting video…' :
        st.stowing ? 'Putting phone away…' : (!st.game_hooked ? 'Waiting for the game…' : 'Tap to wake');
      sheetBg.classList.add('hidden');
    }
  }
  function stopPoll() {
    ++pollGeneration;
    clearTimeout(pollTimer);
    pollTimer = null;
  }
  function schedulePoll() {
    // Keep the scheduled tick (including its in-flight fetch) across socket retries.
    if (pollTimer !== null || !creds.t || ws?.readyState === 1) return;
    const generation = pollGeneration;
    pollTimer = setTimeout(async () => {
      try {
        const r = await fetch('/api/status', {headers:authHeaders(), signal:AbortSignal.timeout?.(5000)});
        const data = r.ok ? await r.json() : null;
        if (generation !== pollGeneration) return;
        if (data) applyStatus(data);
        else if (r.status === 503) applyStatus({phone_visible:false, game_hooked:false, stream_fps:st.stream_fps, jpeg_quality:st.jpeg_quality});
      } catch {}
      if (generation === pollGeneration) {
        pollTimer = null;
        schedulePoll();
      }
    }, 1500);
  }
  function connect() {
    if (!creds.t) { setup.classList.remove('hidden'); return; }
    setup.classList.add('hidden');
    ensureStream();
    if (ws) {
      ws.onopen = ws.onmessage = ws.onclose = null;
      ws.close();
    }
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const retry = () => {
      schedulePoll();
      clearTimeout(wsTimer);
      wsTimer = setTimeout(connect, 1000);
    };
    try { ws = new WebSocket(`${proto}//${location.host}/api/ws?${qs()}`); }
    catch { ws = null; retry(); return; }
    ws.onopen = () => { stopPoll(); ensureStream(); };
    ws.onmessage = ev => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.t === 'status') applyStatus(msg);
        else if (msg.t === 'error') declined(msg.error);
      } catch {}
    };
    ws.onclose = () => {
      if (!httpContact) {
        // The server cancels this socket's contact on disconnect.
        pointerDown = false;
        cancelTouches();
      }
      retry();
    };
    schedulePoll();
  }
  function norm(ev) {
    const r = screen.getBoundingClientRect();
    return [Math.max(0, Math.min(1, (ev.clientX - r.left) / r.width)), Math.max(0, Math.min(1, (ev.clientY - r.top) / r.height))];
  }
  const activeTouches = new Map();
  const eventTime = ev => ev.timeStamp ?? performance.now();
  const tapSlop = 18;
  function trackMotion(ev) {
    const anchor = ev.pointerId === gesture.id ? gesture : gesture.second;
    const distance = Math.hypot(ev.clientX - anchor.x, ev.clientY - anchor.y);
    if (distance >= tapSlop) gesture.moved = true;
    if (distance >= 8) gesture.hold = false;
  }
  function releaseAt([x,y], cancel = false, heldMs = 0, route = gesture?.route) {
    pointerDown = false;
    pendingTouch = null;
    const msg = {t:'touch', x, y, down:0};
    if (cancel) msg.cancel = 1;
    else if (heldMs >= 800 && heldMs <= 30000) msg.held_ms = heldMs;
    const suffix = cancel ? '&cancel=1' : msg.held_ms ? `&held_ms=${msg.held_ms}` : '';
    sendOrHttp(msg, '/api/touch', `x=${x.toFixed(4)}&y=${y.toFixed(4)}&down=0` + suffix, route);
  }
  function releasePrimary() {
    if (pointerDown && activeTouches.size) {
      const [clientX,clientY] = activeTouches.values().next().value;
      releaseAt(norm({clientX,clientY}), true);
    }
  }
  function cancelTouches() {
    ++inputGeneration;
    releasePrimary();
    activeTouches.clear();
    edgeBack = edgeBackReady = pointerDown = false;
    gesture = pendingTouch = lastAim = lastOri = null;
    lastSpan = pendingLookDx = pendingLookDy = 0;
    hasPendingLook = false;
  }
  window.addEventListener('blur', () => { focused = false; cancelTouches(); });
  window.addEventListener('focus', () => { focused = true; lastOri = null; });
  screen.addEventListener('pointerdown', ev => {
    if (st.view_only) return;
    screen.setPointerCapture(ev.pointerId);
    activeTouches.set(ev.pointerId, [ev.clientX, ev.clientY]);
    if (st.camera) {
      if (activeTouches.size === 1) lastAim = [ev.clientX, ev.clientY];
      if (activeTouches.size === 2) {
        const [a, b] = [...activeTouches.values()];
        lastSpan = Math.hypot(a[0]-b[0], a[1]-b[1]);
        lastAim = null;
      }
      return;
    }
    if (activeTouches.size > 1) {
      edgeBack = edgeBackReady = false;
      releasePrimary();
      // A second finger joining an existing drag or hold is never Back.
      if (activeTouches.size !== 2 || !gesture || gesture.second || gesture.moved
          || eventTime(ev) - gesture.start > 175) gesture = null;
      else gesture.second = {x:ev.clientX, y:ev.clientY};
      return;
    }
    gesture = {id:ev.pointerId, x:ev.clientX, y:ev.clientY, start:eventTime(ev), moved:false,
      route:inputRoute(st), hold:st.menu_touch && st.touch && st.phone_visible && !st.back_only};
    edgeBack = ev.clientX - screen.getBoundingClientRect().left < 24;
    edgeBackReady = false;
    if (edgeBack || st.managed_app || st.back_only) return;
    pointerDown = true;
    const [x, y] = norm(ev);
    sendOrHttp({t:'touch', x, y, down:1}, '/api/touch', `x=${x.toFixed(4)}&y=${y.toFixed(4)}&down=1`);
  });
  screen.addEventListener('pointermove', ev => {
    if (!activeTouches.has(ev.pointerId)) return;
    activeTouches.set(ev.pointerId, [ev.clientX, ev.clientY]);
    if (st.camera) {
      if (activeTouches.size === 2) {
        const [a, b] = [...activeTouches.values()];
        const span = Math.hypot(a[0]-b[0], a[1]-b[1]);
        if (lastSpan && Math.abs(span - lastSpan) >= 28) {
          const act = span > lastSpan ? 'zoom_in' : 'zoom_out';
          sendOrHttp({t:'camera', action:act}, '/api/camera', `action=${act}`);
          lastSpan = span;
        }
      } else if (lastAim) {
        pendingLookDx += (ev.clientX - lastAim[0]) * 1.8;
        pendingLookDy += (ev.clientY - lastAim[1]) * 1.8;
        hasPendingLook = true;
        lastAim = [ev.clientX, ev.clientY];
        scheduleFlush();
      }
      return;
    }
    if (!gesture) return;
    if (gesture.hold) {
      for (const sample of ev.getCoalescedEvents?.() ?? []) trackMotion(sample);
    }
    trackMotion(ev);
    if (gesture.second || st.managed_app) return;
    if (edgeBack) {
      const dx = ev.clientX - gesture.x, dy = ev.clientY - gesture.y;
      if (dx >= 32 && Math.abs(dy) <= 26) { edgeBackReady = true; return; }
      if (Math.abs(dy) > 26) {
        edgeBack = edgeBackReady = false;
        if (st.back_only) return;
        pointerDown = true;
        pendingTouch = {point:norm(ev), route:gesture.route};
        scheduleFlush();
      }
      return;
    }
    if (!pointerDown) return;
    pendingTouch = {point:norm(ev), route:gesture.route};
    scheduleFlush();
  });
  const endPointer = ev => {
    if (!activeTouches.has(ev.pointerId)) return;
    activeTouches.delete(ev.pointerId);
    if (activeTouches.size < 2) lastSpan = 0;
    if (st.camera) {
      if (activeTouches.size === 1) {
        const [rem] = [...activeTouches.values()];
        lastAim = rem.slice();
      } else if (activeTouches.size === 0) {
        lastAim = null;
      }
      return;
    }
    if (!gesture) return;
    trackMotion(ev); // include motion delivered with the first lift
    const start = gesture;
    gesture = null;
    const dt = eventTime(ev) - start.start;
    if (start.second) {
      if (!start.moved && dt < 350) press('B', start.route);
      return;
    }
    const dx = ev.clientX - start.x, dy = ev.clientY - start.y;
    if (edgeBack && (edgeBackReady || (dx >= 32 && Math.abs(dy) <= 26))) {
      press('B', start.route);
    } else if (st.managed_app) {
      // Registered apps accept a direction or Select, never a screen position.
      if (Math.hypot(dx, dy) >= tapSlop) {
        press(Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? 'RIGHT' : 'LEFT') : (dy > 0 ? 'DOWN' : 'UP'), start.route);
      } else if (!start.moved && dt < 420) press('A', start.route);
    } else if (edgeBack && !st.back_only) {
      const [x, y] = norm({clientX:start.x, clientY:start.y});
      sendOrHttp({t:'touch', x, y, down:1}, '/api/touch', `x=${x.toFixed(4)}&y=${y.toFixed(4)}&down=1`, start.route);
      releaseAt([x,y], false, 0, start.route);
    } else if (pointerDown) {
      // Only the original pointer events measure the press. Network delays never extend it.
      const heldMs = start.hold && st.menu_touch && st.touch ? Math.floor(dt) : 0;
      releaseAt(norm(ev), false, heldMs, start.route);
    }
    edgeBack = edgeBackReady = false;
  };
  screen.addEventListener('pointerup', endPointer);
  const cancelPointer = ev => {
    if (activeTouches.has(ev.pointerId)) cancelTouches();
  };
  screen.addEventListener('pointercancel', cancelPointer);
  screen.addEventListener('lostpointercapture', cancelPointer);
  screen.addEventListener('wheel', ev => {
    if (st.menu_touch && gesture) cancelTouches();
    if (st.managed_app) {
      if (ev.deltaY) press(ev.deltaY < 0 ? 'UP' : 'DOWN');
      return;
    }
    if (st.camera) {
      const act = ev.deltaY < 0 ? 'zoom_in' : 'zoom_out';
      sendOrHttp({t:'camera', action:act}, '/api/camera', `action=${act}`);
      return;
    }
    const w = ev.deltaY < 0 ? 1 : -1;
    sendOrHttp({t:'touch', wheel:w}, '/api/touch', `wheel=${w}`);
  }, {passive:true});
  standby.addEventListener('click', () => {
    if (!creds.t) { setup.classList.remove('hidden'); return; }
    if (st.phone_visible || st.stowing || !allowed('unlock')) return;
    sendOrHttp({t:'unlock'}, '/api/unlock');
    statusText.textContent = 'Waking up…';
  });
  $('standby-setup').addEventListener('click', ev => { ev.stopPropagation(); $('in-token').value = creds.t; $('in-pin').value = creds.pin; setup.classList.remove('hidden'); });
  handle.addEventListener('click', () => {
    if (st.menu_touch && gesture) cancelTouches();
    updateConfigUI();
    sheetBg.classList.remove('hidden');
  });
  sheetBg.addEventListener('click', ev => { if (ev.target === sheetBg) sheetBg.classList.add('hidden'); });
  $('close-sheet').addEventListener('click', () => sheetBg.classList.add('hidden'));
  $('btn-setup').addEventListener('click', () => { sheetBg.classList.add('hidden'); $('in-token').value = creds.t; $('in-pin').value = creds.pin; setup.classList.remove('hidden'); });
  $('btn-stow').addEventListener('click', () => {
    if (!allowed('lock')) return;
    sheetBg.classList.add('hidden');
    sendOrHttp({t:'lock'}, '/api/lock');
  });
  function bindAction(b, invoke) {
    // A click can arrive after a different app takes over the same controls.
    let started;
    b.addEventListener('pointerdown', () => { started = inputGeneration; });
    b.addEventListener('keydown', ev => {
      if (ev.key === ' ' || ev.key === 'Enter') started = inputGeneration;
    });
    b.addEventListener('click', () => {
      const stale = started !== undefined && started !== inputGeneration;
      started = undefined;
      if (stale || b.disabled) return;
      invoke();
    });
  }
  document.querySelectorAll('[data-btn]').forEach(b => bindAction(b, () => {
    if (!['UP','DOWN','LEFT','RIGHT'].includes(b.dataset.btn)) sheetBg.classList.add('hidden');
    press(b.dataset.btn);
  }));
  document.querySelectorAll('[data-cam]').forEach(b => bindAction(b, () => {
    sendOrHttp({t:'camera', action:b.dataset.cam}, '/api/camera', `action=${encodeURIComponent(b.dataset.cam)}`);
  }));
  btnFps.addEventListener('click', () => {
    const next = FPS_STEPS[(FPS_STEPS.indexOf(st.stream_fps || 60) + 1) % FPS_STEPS.length];
    sendOrHttp({t:'config', fps:next}, '/api/config', `fps=${next}`);
  });
  btnQual.addEventListener('click', () => {
    const cur = QUAL_STEPS.findIndex(x => Math.abs(x[0] - (st.jpeg_quality || 62)) < 10);
    const next = QUAL_STEPS[(cur + 1) % QUAL_STEPS.length][0];
    sendOrHttp({t:'config', quality:next}, '/api/config', `quality=${next}`);
  });
  btnGyro.addEventListener('click', async () => {
    if (!gyroOn && typeof DeviceOrientationEvent !== 'undefined' && typeof DeviceOrientationEvent.requestPermission === 'function') {
      try { if ((await DeviceOrientationEvent.requestPermission()) !== 'granted') return; } catch { return; }
    }
    gyroOn = !gyroOn; lastOri = null;
    btnGyro.textContent = gyroOn ? 'Gyro on' : 'Gyro off';
  });
  window.addEventListener('deviceorientation', ev => {
    if (!allowed('look') || !gyroOn || ev.alpha == null || ev.beta == null) return;
    if (lastOri) {
      let da = ev.alpha - lastOri[0]; if (da > 180) da -= 360; else if (da < -180) da += 360;
      const db = ev.beta - lastOri[1];
      if (Math.abs(da) < 40 && Math.abs(db) < 40) {
        pendingLookDx += -da * 12;
        pendingLookDy += -db * 12;
        hasPendingLook = true;
        scheduleFlush();
      }
    }
    lastOri = [ev.alpha, ev.beta];
  });
  $('setup-form').addEventListener('submit', async ev => {
    ev.preventDefault();
    const t = $('in-token').value.trim(), pin = $('in-pin').value.trim();
    if (!t) return;
    $('setup-msg').textContent = 'Connecting…';
    try {
      const r = await fetch('/api/status', {headers:{'Authorization':`Bearer ${t}:${pin}`}});
      if (r.status === 401 || r.status === 403) { $('setup-msg').textContent = 'Invalid token or PIN.'; return; }
      if (!r.ok && r.status !== 503) { $('setup-msg').textContent = `HTTP ${r.status}`; return; }
      const next = r.ok ? await r.json() : {phone_visible:false, game_hooked:false};
      changePairing(t, pin);
      applyStatus(next);
    } catch { $('setup-msg').textContent = 'Cannot reach PC relay.'; }
  });
  connect();
})();
</script>
</body>
</html>
""".encode("utf-8")


class HttpClientError(Exception):
    response = BAD_REQUEST


class BadRequestError(HttpClientError):
    response = BAD_REQUEST


class UnauthorizedError(HttpClientError):
    response = UNAUTHORIZED


class RequestTimeoutError(HttpClientError):
    response = REQUEST_TIMEOUT


class PayloadTooLargeError(HttpClientError):
    response = PAYLOAD_TOO_LARGE


class HeadersTooLargeError(HttpClientError):
    response = HEADERS_TOO_LARGE


class IdleTimeoutError(Exception):
    """Raised when a keep-alive client sends no further request before the idle timeout."""


class _StaleUpstreamError(Exception):
    """Raised when a reused upstream socket closes before any response bytes are sent."""


def tune_tcp_socket(sock):
    """Disable Nagle / delayed-ACK stalls and enable TCP keepalive probes on TCP sockets."""
    if sock is None:
        return
    try:
        if sock.family in (socket.AF_INET, socket.AF_INET6):
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            for name, value in (
                ("TCP_KEEPIDLE", 15),
                ("TCP_KEEPINTVL", 5),
                ("TCP_KEEPCNT", 3),
            ):
                opt = getattr(socket, name, None)
                if opt is not None:
                    sock.setsockopt(socket.IPPROTO_TCP, opt, value)
    except OSError:
        pass


def quickack(sock):
    """Best-effort Linux TCP_QUICKACK after reads to prevent delayed ACK pauses."""
    if sock is None:
        return
    opt = getattr(socket, "TCP_QUICKACK", None)
    if opt is None:
        return
    try:
        if sock.family in (socket.AF_INET, socket.AF_INET6):
            sock.setsockopt(socket.IPPROTO_TCP, opt, 1)
    except OSError:
        pass


def tune_stream_output(writer, sock):
    """Keep unsent frames in the replaceable slot instead of the TCP queue."""
    writer.transport.set_write_buffer_limits(high=8192, low=0)
    if sock is None:
        return
    try:
        # Limit unsent bytes while keeping TCP's full window for in-flight data.
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NOTSENT_LOWAT, 8192)
    except (AttributeError, OSError):
        try:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 65536)
        except OSError:
            pass


def _is_ascii_digits(text):
    return bool(text) and text.isascii() and text.isdigit()


def _parse_chunk_size(line):
    size_str = line.split(b";", 1)[0].strip()
    if not size_str or not all(b in _HEX_BYTES for b in size_str):
        return None
    return int(size_str, 16)


def _remaining_timeout(deadline):
    remaining = deadline - asyncio.get_running_loop().time()
    if remaining <= 0:
        raise asyncio.TimeoutError()
    return remaining


async def _await_with_timeout(coro, timeout):
    if timeout is None:
        return await coro
    return await asyncio.wait_for(coro, timeout=timeout)


async def _drain_with_timeout(writer, timeout):
    await _await_with_timeout(writer.drain(), timeout)


async def close_writer(writer, timeout=2.0):
    """Close a stream writer; bound wait_closed and abort a transport that never finishes."""
    if writer is None:
        return
    transport = getattr(writer, "transport", None)
    try:
        writer.close()
    except OSError:
        pass
    try:
        await asyncio.wait_for(writer.wait_closed(), timeout=timeout)
    except (OSError, asyncio.TimeoutError):
        if transport is not None:
            transport.abort()
    except asyncio.CancelledError:
        if transport is not None:
            transport.abort()
        raise


async def copy(source, destination, src_sock=None, *, read_timeout=None, write_timeout=None):
    while True:
        data = await _await_with_timeout(source.read(65536), read_timeout)
        if not data:
            break
        if src_sock is not None:
            quickack(src_sock)
        destination.write(data)
        await _drain_with_timeout(destination, write_timeout)
    if destination.can_write_eof():
        try:
            destination.write_eof()
        except OSError:
            pass


async def read_http_head(
    reader,
    sock=None,
    *,
    first_line_timeout=HEADER_READ_TIMEOUT_S,
    header_timeout=HEADER_READ_TIMEOUT_S,
    is_client=True,
    idle_ok=False,
):
    """Read HTTP start-line + headers ending with CRLFCRLF within bounded size and timeouts.

    Returns (raw_bytes, start_line, headers) or None on clean EOF before the start line.
    """
    try:
        first_line = await asyncio.wait_for(reader.readline(), timeout=first_line_timeout)
    except asyncio.TimeoutError as exc:
        if idle_ok:
            raise IdleTimeoutError() from exc
        if is_client:
            raise RequestTimeoutError("client header timeout") from exc
        raise TimeoutError("upstream header timeout") from exc
    except (ValueError, asyncio.LimitOverrunError) as exc:
        if is_client:
            raise HeadersTooLargeError("HTTP header line too large") from exc
        raise ValueError("HTTP header line too large") from exc

    if not first_line:
        return None
    if first_line in (b"\r\n", b"\n"):
        if is_client:
            raise BadRequestError("empty HTTP start line")
        raise ValueError("empty HTTP start line")
    if len(first_line) > MAX_HEADER_BYTES:
        if is_client:
            raise HeadersTooLargeError("HTTP headers too large")
        raise ValueError("HTTP headers too large")

    buf = bytearray(first_line)
    deadline = asyncio.get_running_loop().time() + header_timeout

    while True:
        try:
            remaining = _remaining_timeout(deadline)
            line = await asyncio.wait_for(reader.readline(), timeout=remaining)
        except asyncio.TimeoutError as exc:
            if is_client:
                raise RequestTimeoutError("client header timeout") from exc
            raise TimeoutError("upstream header timeout") from exc
        except (ValueError, asyncio.LimitOverrunError) as exc:
            if is_client:
                raise HeadersTooLargeError("HTTP header line too large") from exc
            raise ValueError("HTTP header line too large") from exc

        if not line:
            return None
        buf.extend(line)
        if len(buf) > MAX_HEADER_BYTES:
            if is_client:
                raise HeadersTooLargeError("HTTP headers too large")
            raise ValueError("HTTP headers too large")
        if line in (b"\r\n", b"\n"):
            break

    if sock is not None:
        quickack(sock)

    raw = bytes(buf)
    if is_client:
        content = raw.replace(b"\r\n", b"")
        if b"\r" in content or b"\n" in content or b"\0" in content:
            raise BadRequestError("invalid line ending or NUL in request")
    lines = raw.decode("latin-1").split("\r\n")
    start_line = lines[0].rstrip("\r\n")
    if is_client:
        parts = start_line.split(" ", 2)
        if len(parts) < 2 or not parts[0] or not parts[1]:
            raise BadRequestError("malformed HTTP request line")

    headers = {}
    for hdr in lines[1:]:
        if not hdr:
            continue
        if ":" not in hdr:
            if is_client:
                raise BadRequestError("malformed HTTP header")
            continue
        k, v = hdr.split(":", 1)
        if is_client and (not k or any(c.isspace() for c in k)):
            raise BadRequestError("invalid header name")
        key = k.strip().lower()
        val = v.strip()
        if key == "content-length":
            if not _is_ascii_digits(val):
                if is_client:
                    raise BadRequestError("invalid Content-Length")
                raise ValueError("invalid Content-Length")
            if key in headers and headers[key] != val:
                if is_client:
                    raise BadRequestError("conflicting Content-Length headers")
                raise ValueError("conflicting Content-Length headers")
        elif key == "transfer-encoding" and key in headers:
            val = f"{headers[key]}, {val}"
        headers[key] = val

    if is_client and "transfer-encoding" in headers and "content-length" in headers:
        raise BadRequestError("both Transfer-Encoding and Content-Length present")

    return raw, start_line, headers


def parse_request_target(start_line, *, is_vodka=False):
    parts = start_line.split(" ")
    if len(parts) != 3 or parts[2] not in ("HTTP/1.0", "HTTP/1.1"):
        raise BadRequestError("malformed HTTP request line")
    method = parts[0]
    path, _, query = parts[1].partition("?")
    fruitbowl_aim = is_vodka and method == "POST" and path == "/api/aim"
    if path not in COMPANION_ROUTES.get(method, ()) and not fruitbowl_aim:
        raise BadRequestError("unknown companion route")
    return method, path, query


def parse_status_code(status_line):
    parts = status_line.split(" ", 2)
    return int(parts[1]) if len(parts) >= 2 and _is_ascii_digits(parts[1]) else 0


async def read_http_body(
    reader,
    headers,
    sock=None,
    *,
    max_bytes=MAX_REQUEST_BODY_BYTES,
    timeout=BODY_READ_TIMEOUT_S,
    is_client=True,
    dechunk=False,
):
    """Read a bounded HTTP message body using Content-Length or Transfer-Encoding: chunked.

    Limits are enforced BEFORE allocating or reading payload bytes.
    """
    deadline = asyncio.get_running_loop().time() + timeout
    te = headers.get("transfer-encoding", "").strip().lower()
    if te:
        if "chunked" not in te or (is_client and te != "chunked"):
            if is_client:
                raise BadRequestError("unsupported Transfer-Encoding")
            raise ValueError("unsupported Transfer-Encoding")
        out = bytearray()
        total = 0
        while True:
            try:
                remaining = _remaining_timeout(deadline)
                size_line = await asyncio.wait_for(reader.readline(), timeout=remaining)
            except asyncio.TimeoutError as exc:
                if is_client:
                    raise RequestTimeoutError("client body timeout") from exc
                raise TimeoutError("upstream body timeout") from exc
            except (ValueError, asyncio.LimitOverrunError) as exc:
                if is_client:
                    raise BadRequestError("chunk size line too long") from exc
                raise ValueError("chunk size line too long") from exc

            if not size_line:
                if is_client:
                    raise BadRequestError("unexpected EOF in chunked body")
                raise asyncio.IncompleteReadError(bytes(out), None)
            if len(size_line) > MAX_CHUNK_LINE_BYTES:
                if is_client:
                    raise BadRequestError("chunk size line too long")
                raise ValueError("chunk size line too long")
            if sock is not None:
                quickack(sock)
            # Chunk framing, extensions and trailers count toward the same budget.
            total += len(size_line)
            if total > max_bytes:
                if is_client:
                    raise PayloadTooLargeError("HTTP body too large")
                raise ValueError("HTTP body too large")

            size = _parse_chunk_size(size_line)
            if size is None:
                if is_client:
                    raise BadRequestError("invalid chunk size")
                raise ValueError("invalid chunk size")
            if size > max_bytes or (size > 0 and total + size + 2 > max_bytes):
                if is_client:
                    raise PayloadTooLargeError("HTTP body too large")
                raise ValueError("HTTP body too large")

            if not dechunk:
                out.extend(size_line)
            if size == 0:
                trailer_bytes = 0
                while True:
                    try:
                        remaining = _remaining_timeout(deadline)
                        trailer = await asyncio.wait_for(reader.readline(), timeout=remaining)
                    except asyncio.TimeoutError as exc:
                        if is_client:
                            raise RequestTimeoutError("client trailer timeout") from exc
                        raise TimeoutError("upstream trailer timeout") from exc
                    if not trailer:
                        if is_client:
                            raise BadRequestError("unexpected EOF in chunk trailer")
                        raise asyncio.IncompleteReadError(bytes(out), None)
                    total += len(trailer)
                    if total > max_bytes:
                        if is_client:
                            raise PayloadTooLargeError("HTTP body too large")
                        raise ValueError("HTTP body too large")
                    trailer_bytes += len(trailer)
                    if trailer_bytes > MAX_HEADER_BYTES:
                        if is_client:
                            raise HeadersTooLargeError("chunk trailers too large")
                        raise ValueError("chunk trailers too large")
                    if not dechunk:
                        out.extend(trailer)
                    if trailer in (b"\r\n", b"\n"):
                        break
                break

            try:
                remaining = _remaining_timeout(deadline)
                chunk = await asyncio.wait_for(reader.readexactly(size + 2), timeout=remaining)
            except asyncio.TimeoutError as exc:
                if is_client:
                    raise RequestTimeoutError("client body timeout") from exc
                raise TimeoutError("upstream body timeout") from exc
            if sock is not None:
                quickack(sock)
            if not chunk.endswith(b"\r\n"):
                if is_client:
                    raise BadRequestError("missing CRLF after chunk")
                raise ValueError("missing CRLF after chunk")
            total += size + 2
            out.extend(chunk[:-2] if dechunk else chunk)
        return bytes(out)

    cl_raw = headers.get("content-length")
    if cl_raw is not None:
        cl_str = cl_raw.strip()
        if not _is_ascii_digits(cl_str):
            if is_client:
                raise BadRequestError("invalid Content-Length")
            raise ValueError("invalid Content-Length")
        cl = int(cl_str)
        if cl > max_bytes:
            if is_client:
                raise PayloadTooLargeError("HTTP body too large")
            raise ValueError("HTTP body too large")
        if cl == 0:
            return b""
        try:
            remaining = _remaining_timeout(deadline)
            data = await asyncio.wait_for(reader.readexactly(cl), timeout=remaining)
        except asyncio.TimeoutError as exc:
            if is_client:
                raise RequestTimeoutError("client body timeout") from exc
            raise TimeoutError("upstream body timeout") from exc
        if sock is not None:
            quickack(sock)
        return data

    return b""


class ChunkedStreamReader:
    """Incrementally decodes an HTTP/1.1 Transfer-Encoding: chunked response stream."""

    def __init__(self, source, src_sock=None):
        self._source = source
        self._src_sock = src_sock
        self._buf = bytearray()
        self._chunk_remaining = 0
        self._eof = False

    async def _fill(self, timeout=None):
        if self._eof:
            return False
        if self._chunk_remaining == 0:
            size_line = await _await_with_timeout(self._source.readline(), timeout)
            if not size_line:
                self._eof = True
                return False
            if len(size_line) > MAX_CHUNK_LINE_BYTES:
                raise ValueError("chunk size line too long")
            if self._src_sock is not None:
                quickack(self._src_sock)
            size = _parse_chunk_size(size_line)
            if size is None:
                raise ValueError("invalid chunk size in upstream stream")
            if size == 0:
                trailer_bytes = 0
                while True:
                    trailer = await _await_with_timeout(
                        self._source.readline(),
                        UPSTREAM_IO_TIMEOUT_S if timeout is None else timeout,
                    )
                    if not trailer:
                        break
                    trailer_bytes += len(trailer)
                    if trailer_bytes > MAX_HEADER_BYTES:
                        raise ValueError("chunk trailers too large")
                    if trailer in (b"\r\n", b"\n"):
                        break
                self._eof = True
                return False
            self._chunk_remaining = size

        to_read = min(self._chunk_remaining, 65536)
        data = await _await_with_timeout(self._source.read(to_read), timeout)
        if not data:
            self._eof = True
            return False
        if self._src_sock is not None:
            quickack(self._src_sock)
        self._buf.extend(data)
        self._chunk_remaining -= len(data)
        if self._chunk_remaining == 0:
            crlf = await _await_with_timeout(
                self._source.readexactly(2),
                UPSTREAM_IO_TIMEOUT_S if timeout is None else timeout,
            )
            if crlf != b"\r\n":
                raise ValueError("missing CRLF after upstream chunk")
            if self._src_sock is not None:
                quickack(self._src_sock)
        return True

    async def readline(self, max_len=MAX_HEADER_BYTES, timeout=None):
        while True:
            nl = self._buf.find(b"\n")
            if nl != -1:
                if nl + 1 > max_len:
                    raise ValueError("MJPEG header line too long")
                line = bytes(self._buf[: nl + 1])
                del self._buf[: nl + 1]
                return line
            if len(self._buf) > max_len:
                raise ValueError("MJPEG header line too long")
            if not await self._fill(timeout=timeout):
                if self._buf:
                    line = bytes(self._buf)
                    self._buf.clear()
                    return line
                return b""

    async def readuntil(self, marker):
        offset = 0
        while True:
            i = self._buf.find(marker, offset)
            if i >= 0:
                return await self.readexactly(i + len(marker))
            if len(self._buf) > MAX_PART_BYTES:
                raise ValueError("MJPEG frame too large")
            offset = max(0, len(self._buf) - len(marker) + 1)
            if not await self._fill():
                raise asyncio.IncompleteReadError(bytes(self._buf), None)

    async def readexactly(self, n, timeout=None):
        while len(self._buf) < n:
            if not await self._fill(timeout=timeout):
                partial = bytes(self._buf)
                self._buf.clear()
                raise asyncio.IncompleteReadError(partial, n)
        data = bytes(self._buf[:n])
        del self._buf[:n]
        return data


def format_mjpeg_response_head(raw_resp):
    """Strip Transfer-Encoding / Content-Length / Connection and enforce Connection: close."""
    lines = raw_resp.decode("latin-1").split("\r\n")
    status_line = lines[0]
    out_headers = []
    saw_content_type = False
    for hdr in lines[1:]:
        if not hdr or ":" not in hdr:
            continue
        k, v = hdr.split(":", 1)
        name = k.strip().lower()
        if name in ("transfer-encoding", "content-length", "connection"):
            continue
        if name == "content-type":
            saw_content_type = True
            out_headers.append("Content-Type: multipart/x-mixed-replace; boundary=frame")
            continue
        out_headers.append(f"{k.strip()}: {v.strip()}")
    if not saw_content_type:
        out_headers.append("Content-Type: multipart/x-mixed-replace; boundary=frame")
    out_headers.append("Connection: close")
    return (status_line + "\r\n" + "\r\n".join(out_headers) + "\r\n\r\n").encode("latin-1")


async def _src_readline(source, src_sock, timeout):
    if isinstance(source, ChunkedStreamReader):
        return await source.readline(timeout=timeout)
    line = await _await_with_timeout(source.readline(), timeout)
    if line and src_sock is not None:
        quickack(src_sock)
    return line


async def read_unframed_jpeg(source):
    # readuntil leaves the next part in the stream, including when both
    # frames arrive in one TCP read. StreamReader's line limit can be smaller
    # than a single Gallery photo, so consume scanned prefixes as we go.
    if await source.readexactly(2) != b"\xff\xd8":
        raise ValueError("expected JPEG start")
    jpeg = bytearray(b"\xff\xd8")
    while len(jpeg) <= MAX_PART_BYTES:
        try:
            jpeg.extend(await source.readuntil(b"\xff\xd9"))
        except asyncio.LimitOverrunError as exc:
            jpeg.extend(await source.readexactly(exc.consumed))
            continue
        if len(jpeg) <= MAX_PART_BYTES:
            return bytes(jpeg)
    raise ValueError("MJPEG frame too large")


async def _src_readexactly(source, src_sock, n, timeout):
    if isinstance(source, ChunkedStreamReader):
        return await source.readexactly(n, timeout=timeout)
    data = await _await_with_timeout(source.readexactly(n), timeout)
    if src_sock is not None:
        quickack(src_sock)
    return data


async def read_mjpeg_part(source, src_sock=None):
    """Read one multipart JPEG part and return a normalized --frame part with Content-Length.

    Waits without timeout for the first non-empty line of the next part (so idle /stream
    connections stay open while the in-game phone is stowed), then applies UPSTREAM_IO_TIMEOUT_S
    once part headers or payload bytes begin arriving.
    """
    content_length = 0
    saw_header = False
    started_part = False
    header_bytes = 0
    while True:
        timeout = UPSTREAM_IO_TIMEOUT_S if started_part else None
        line = await _src_readline(source, src_sock, timeout)
        if not line:
            return None
        stripped = line.strip()
        if not stripped:
            if saw_header:
                break
            continue
        started_part = True
        header_bytes += len(line)
        if header_bytes > MAX_HEADER_BYTES:
            raise ValueError("MJPEG part headers too large")
        if stripped.startswith(b"--"):
            saw_header = False
            content_length = 0
            continue
        saw_header = True
        if b":" in stripped:
            k, v = stripped.split(b":", 1)
            if k.strip().lower() == b"content-length":
                val = v.strip()
                if val.isdigit():
                    content_length = int(val)
                else:
                    content_length = 0

    if content_length > 0:
        if content_length > MAX_PART_BYTES:
            raise ValueError(f"MJPEG frame too large: {content_length}")
        jpeg = await _src_readexactly(source, src_sock, content_length, UPSTREAM_IO_TIMEOUT_S)
    else:
        jpeg = await asyncio.wait_for(read_unframed_jpeg(source), UPSTREAM_IO_TIMEOUT_S)

    header = (
        f"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {len(jpeg)}\r\n\r\n"
    ).encode("ascii")
    return header + jpeg + b"\r\n"


async def proxy_mjpeg_latest(
    source,
    upstream,
    reader,
    writer,
    client_sock,
    upstream_sock,
    initial_req,
    initial_body=b"",
    on_response_start=None,
    retryable=False,
):
    """Forward /stream with a single-slot latest-frame-wins buffer to eliminate TCP backlog."""
    try:
        upstream.write(initial_req)
        if initial_body:
            upstream.write(initial_body)
        await _drain_with_timeout(upstream, UPSTREAM_IO_TIMEOUT_S)

        resp = await read_http_head(
            source,
            upstream_sock,
            first_line_timeout=UPSTREAM_IO_TIMEOUT_S,
            header_timeout=UPSTREAM_IO_TIMEOUT_S,
            is_client=False,
        )
    except (OSError, asyncio.TimeoutError, TimeoutError) as exc:
        if retryable:
            raise _StaleUpstreamError() from exc
        raise
    if resp is None:
        if retryable:
            raise _StaleUpstreamError("stream closed before response")
        raise ConnectionError("stream closed before response")
    raw_resp, status_line, resp_headers = resp
    status_code = parse_status_code(status_line)

    if status_code != 200:
        if on_response_start is not None:
            on_response_start()
        writer.write(raw_resp)
        await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
        await copy(
            source,
            writer,
            upstream_sock,
            read_timeout=UPSTREAM_IO_TIMEOUT_S,
            write_timeout=STREAM_WRITE_TIMEOUT_S,
        )
        return

    if on_response_start is not None:
        on_response_start()
    tune_stream_output(writer, client_sock)
    writer.write(format_mjpeg_response_head(raw_resp))
    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)

    is_chunked = "chunked" in resp_headers.get("transfer-encoding", "").lower()
    part_source = ChunkedStreamReader(source, upstream_sock) if is_chunked else source

    slot = {"part": None}
    new_frame = asyncio.Event()
    stopped = asyncio.Event()

    async def pump_upstream():
        try:
            while not stopped.is_set():
                part = await read_mjpeg_part(part_source, upstream_sock)
                if part is None:
                    break
                slot["part"] = part
                new_frame.set()
        finally:
            stopped.set()
            new_frame.set()

    async def pump_client():
        try:
            while True:
                await new_frame.wait()
                new_frame.clear()
                part = slot["part"]
                if part is not None:
                    slot["part"] = None
                    writer.write(part)
                    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if stopped.is_set() and slot["part"] is None:
                    break
        finally:
            stopped.set()

    async def watch_client_close():
        try:
            while await reader.read(4096):
                if client_sock is not None:
                    quickack(client_sock)
        finally:
            stopped.set()
            new_frame.set()

    receiving = asyncio.create_task(pump_upstream())
    sending = asyncio.create_task(pump_client())
    watching = asyncio.create_task(watch_client_close())
    try:
        # Upstream EOF signals the sender via new_frame. Let it flush the
        # newest complete part even if an earlier write was backpressured.
        await asyncio.wait((sending, watching), return_when=asyncio.FIRST_COMPLETED)
    finally:
        for task in (receiving, sending, watching):
            task.cancel()
        await asyncio.gather(receiving, sending, watching, return_exceptions=True)


async def vodka_http_request(port, method, path_and_query, timeout=2.5, *, auth_headers=""):
    """Send a single short HTTP/1.1 request to Vodka's local companion API."""
    reader, writer = await asyncio.wait_for(
        asyncio.open_connection("127.0.0.1", port), timeout=timeout
    )
    sock = writer.get_extra_info("socket")
    tune_tcp_socket(sock)
    try:
        req = (
            f"{method} {path_and_query} HTTP/1.1\r\n"
            f"{auth_headers}"
            f"Host: 127.0.0.1:{port}\r\n"
            "Connection: close\r\n"
            "Content-Length: 0\r\n\r\n"
        ).encode("ascii")
        writer.write(req)
        await _drain_with_timeout(writer, timeout)
        resp = await read_http_head(
            reader,
            sock,
            first_line_timeout=timeout,
            header_timeout=timeout,
            is_client=False,
        )
        if resp is None:
            return 0, b""
        _, status_line, headers = resp
        code = parse_status_code(status_line)
        if "content-length" in headers or "chunked" in headers.get("transfer-encoding", "").lower():
            body = await read_http_body(
                reader,
                headers,
                sock,
                max_bytes=MAX_RESPONSE_BODY_BYTES,
                timeout=timeout,
                is_client=False,
                dechunk=True,
            )
        else:
            # Connection: close responses may be split across TCP reads.
            try:
                await asyncio.wait_for(reader.readexactly(MAX_RESPONSE_BODY_BYTES + 1), timeout)
            except asyncio.IncompleteReadError as exc:
                body = exc.partial
            else:
                raise ValueError("HTTP body too large")
        return code, body
    finally:
        await close_writer(writer)


def vodka_auth(raw_query, headers):
    """Keep header credentials out of URLs on the relay's internal stow requests too."""
    auth = headers.get("authorization", "")
    token = headers.get("x-ifruit-token", "")
    pin = headers.get("x-ifruit-pin", "")
    if any(not value.isascii() or not value.isprintable() for value in (auth, token, pin)):
        raise UnauthorizedError()
    if auth.lower().startswith("bearer "):
        return "", f"Authorization: {auth}\r\n"
    if token:
        return "", f"X-iFruit-Token: {token}\r\nX-iFruit-Pin: {pin}\r\n"
    params = [(k, v) for k, v in parse_qsl(raw_query, keep_blank_values=True) if k in ("t", "pin")]
    if not params:
        raise UnauthorizedError()
    return "?" + urlencode(params), ""


async def proxy_websocket(
    source,
    upstream,
    reader,
    writer,
    client_sock,
    upstream_sock,
    initial_req,
    initial_body=b"",
    on_response_start=None,
    retryable=False,
):
    """Upgrade and bidirectionally tunnel RFC 6455 WebSocket frames with minimal latency."""
    try:
        upstream.write(initial_req)
        if initial_body:
            upstream.write(initial_body)
        await _drain_with_timeout(upstream, UPSTREAM_IO_TIMEOUT_S)

        resp = await read_http_head(
            source,
            upstream_sock,
            first_line_timeout=UPSTREAM_IO_TIMEOUT_S,
            header_timeout=UPSTREAM_IO_TIMEOUT_S,
            is_client=False,
        )
    except (OSError, asyncio.TimeoutError, TimeoutError) as exc:
        if retryable:
            raise _StaleUpstreamError() from exc
        raise
    if resp is None:
        if retryable:
            raise _StaleUpstreamError("websocket upstream closed before response")
        raise ConnectionError("websocket upstream closed before response")
    raw_resp, status_line, resp_headers = resp
    status_code = parse_status_code(status_line)
    if on_response_start is not None:
        on_response_start()
    writer.write(raw_resp)
    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)

    if status_code != 101:
        if "content-length" in resp_headers or "chunked" in resp_headers.get("transfer-encoding", "").lower():
            body = await read_http_body(
                source,
                resp_headers,
                upstream_sock,
                max_bytes=MAX_RESPONSE_BODY_BYTES,
                timeout=UPSTREAM_IO_TIMEOUT_S,
                is_client=False,
            )
            if body:
                writer.write(body)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
        return

    async def pipe(src, dst, src_sock):
        try:
            while True:
                data = await src.read(65536)
                if not data:
                    break
                if src_sock is not None:
                    quickack(src_sock)
                dst.write(data)
                await _drain_with_timeout(dst, STREAM_WRITE_TIMEOUT_S)
        except (OSError, asyncio.TimeoutError, ConnectionError):
            pass

    c2u = asyncio.create_task(pipe(reader, upstream, client_sock))
    u2c = asyncio.create_task(pipe(source, writer, upstream_sock))
    try:
        await asyncio.wait((c2u, u2c), return_when=asyncio.FIRST_COMPLETED)
    finally:
        for task in (c2u, u2c):
            task.cancel()
        await asyncio.gather(c2u, u2c, return_exceptions=True)


def web_companion_response():
    return (
        b"HTTP/1.1 200 OK\r\n"
        b"Content-Type: text/html; charset=utf-8\r\n"
        b"Cache-Control: no-store\r\n"
        b"Referrer-Policy: no-referrer\r\n"
        b"X-Content-Type-Options: nosniff\r\n"
        + f"Content-Security-Policy: {WEB_COMPANION_CSP}\r\n".encode("ascii")
        + f"Content-Length: {len(WEB_COMPANION_HTML)}\r\nConnection: close\r\n\r\n".encode("ascii")
        + WEB_COMPANION_HTML
    )


# ---------------------------------------------------------------------------
# Compact pure-Python QR encoder (byte mode, ECC-L, versions 1-6)
# ---------------------------------------------------------------------------
_QR_SPECS = (
    # (version, data_codewords, ec_codewords_per_block, blocks, align_centers)
    (1, 19, 7, 1, ()),
    (2, 34, 10, 1, (6, 18)),
    (3, 55, 15, 1, (6, 22)),
    (4, 80, 20, 1, (6, 26)),
    (5, 108, 26, 1, (6, 30)),
    (6, 136, 18, 2, (6, 34)),
)


def _gf_mul(a, b):
    res = 0
    for _ in range(8):
        if b & 1:
            res ^= a
        hi = a & 0x80
        a = (a << 1) & 0xFF
        if hi:
            a ^= 0x1D
        b >>= 1
    return res


def _rs_gen(deg):
    poly = [1]
    for i in range(deg):
        root = 1
        for _ in range(i):
            root = _gf_mul(root, 2)
        nxt = [0] * (len(poly) + 1)
        for j, c in enumerate(poly):
            nxt[j] ^= c
            nxt[j + 1] ^= _gf_mul(c, root)
        poly = nxt
    return poly


def _rs_remainder(data, ec_len):
    gen = _rs_gen(ec_len)
    rem = list(data) + [0] * ec_len
    for i in range(len(data)):
        coef = rem[i]
        if coef != 0:
            for j in range(1, len(gen)):
                rem[i + j] ^= _gf_mul(gen[j], coef)
    return rem[len(data):]


def qr_matrix(text):
    """Return a square boolean matrix (True = dark module) for a pairing URL (byte mode, ECC-L)."""
    payload = text.encode("utf-8")
    spec = None
    for s in _QR_SPECS:
        # 4-bit mode + 8-bit length + payload bytes + up to 4-bit terminator
        if len(payload) + 2 <= s[1]:
            spec = s
            break
    if spec is None:
        raise ValueError("QR payload too long (max 134 bytes)")
    version, data_cw, ec_len, blocks, aligns = spec
    bits = []
    def push(val, count):
        for i in range(count - 1, -1, -1):
            bits.append((val >> i) & 1)
    push(0b0100, 4)
    push(len(payload), 8)
    for b in payload:
        push(b, 8)
    max_bits = data_cw * 8
    push(0, min(4, max_bits - len(bits)))
    while len(bits) % 8:
        bits.append(0)
    data = [
        sum(bits[i + j] << (7 - j) for j in range(8))
        for i in range(0, len(bits), 8)
    ]
    pad = (0xEC, 0x11)
    idx = 0
    while len(data) < data_cw:
        data.append(pad[idx & 1])
        idx += 1

    blk_size = data_cw // blocks
    data_blocks = [data[i * blk_size:(i + 1) * blk_size] for i in range(blocks)]
    ec_blocks = [_rs_remainder(b, ec_len) for b in data_blocks]
    codewords = []
    for i in range(blk_size):
        for b in data_blocks:
            codewords.append(b[i])
    for i in range(ec_len):
        for e in ec_blocks:
            codewords.append(e[i])

    size = 17 + version * 4
    mat = [[False] * size for _ in range(size)]
    func = [[False] * size for _ in range(size)]

    def set_mod(x, y, val, is_func=True):
        if 0 <= x < size and 0 <= y < size:
            mat[y][x] = bool(val)
            if is_func:
                func[y][x] = True

    def place_finder(cx, cy):
        for dy in range(-4, 5):
            for dx in range(-4, 5):
                d = max(abs(dx), abs(dy))
                set_mod(cx + dx, cy + dy, d in (0, 1, 3) and abs(dx) <= 3 and abs(dy) <= 3)

    place_finder(3, 3)
    place_finder(size - 4, 3)
    place_finder(3, size - 4)

    for i in range(8, size - 8):
        set_mod(i, 6, i % 2 == 0)
        set_mod(6, i, i % 2 == 0)

    for ay in aligns:
        for ax in aligns:
            if (ax == 6 and ay == 6) or (ax == 6 and ay == size - 7) or (ax == size - 7 and ay == 6):
                continue
            for dy in range(-2, 3):
                for dx in range(-2, 3):
                    set_mod(ax + dx, ay + dy, max(abs(dx), abs(dy)) in (0, 2))

    # Reserve format info cells and dark module.
    for i in range(9):
        if not func[8][i]:
            set_mod(i, 8, False)
        if not func[i][8]:
            set_mod(8, i, False)
    for i in range(8):
        set_mod(size - 1 - i, 8, False)
        set_mod(8, size - 1 - i, False)
    set_mod(8, size - 8, True)

    all_bits = []
    for cw in codewords:
        for i in range(7, -1, -1):
            all_bits.append((cw >> i) & 1)

    bi = 0
    up = True
    x = size - 1
    while x > 0:
        if x == 6:
            x -= 1
        ys = range(size - 1, -1, -1) if up else range(size)
        for y in ys:
            for dx in (0, -1):
                cx = x + dx
                if not func[y][cx]:
                    val = bool(all_bits[bi]) if bi < len(all_bits) else False
                    bi += 1
                    mat[y][cx] = val
        up = not up
        x -= 2

    def mask_fn(m, r, c):
        if m == 0: return (r + c) % 2 == 0
        if m == 1: return r % 2 == 0
        if m == 2: return c % 3 == 0
        if m == 3: return (r + c) % 3 == 0
        if m == 4: return ((r // 2) + (c // 3)) % 2 == 0
        if m == 5: return ((r * c) % 2 + (r * c) % 3) == 0
        if m == 6: return (((r * c) % 2 + (r * c) % 3) % 2) == 0
        return (((r + c) % 2 + (r * c) % 3) % 2) == 0

    def format_bits(mask_id):
        data5 = (0b01 << 3) | mask_id  # ECC-L = 01
        d = data5 << 10
        g = 0x537
        for i in range(14, 9, -1):
            if (d >> i) & 1:
                d ^= g << (i - 10)
        return ((data5 << 10) | d) ^ 0x5412

    best = None
    for m in range(8):
        cand = [row[:] for row in mat]
        for y in range(size):
            for x in range(size):
                if not func[y][x] and mask_fn(m, y, x):
                    cand[y][x] = not cand[y][x]
        fmt = format_bits(m)
        for i in range(15):
            bit = bool((fmt >> i) & 1)
            if i < 6: cand[i][8] = bit
            elif i < 8: cand[i + 1][8] = bit
            else: cand[size - 15 + i][8] = bit
            if i < 8: cand[8][size - 1 - i] = bit
            elif i < 9: cand[8][7] = bit
            else: cand[8][14 - i] = bit
        # Simple run-length penalty keeps terminal QR codes clean & scannable.
        pen = 0
        for row in cand:
            run = 1
            for i in range(1, size):
                if row[i] == row[i - 1]:
                    run += 1
                else:
                    if run >= 5: pen += run - 2
                    run = 1
            if run >= 5: pen += run - 2
        for c in range(size):
            run = 1
            for r in range(1, size):
                if cand[r][c] == cand[r - 1][c]:
                    run += 1
                else:
                    if run >= 5: pen += run - 2
                    run = 1
            if run >= 5: pen += run - 2
        if best is None or pen < best[0]:
            best = (pen, cand)
    return best[1]


def render_qr_terminal(text, border=2):
    """Render a QR code using Unicode half-blocks for crisp terminal scanning."""
    mat = qr_matrix(text)
    size = len(mat)
    full = size + border * 2
    def dark(x, y):
        rx, ry = x - border, y - border
        return 0 <= rx < size and 0 <= ry < size and mat[ry][rx]
    lines = []
    for y in range(0, full, 2):
        row = []
        for x in range(full):
            top = dark(x, y)
            bot = dark(x, y + 1) if y + 1 < full else False
            row.append(" " if (top and bot) else "▄" if top else "▀" if bot else "█")
        lines.append("".join(row))
    return "\n".join(lines)


async def _drain_stream(port, credentials):
    """Keep Vodka's asi_clients >= 1 while stowing so on_present() updates phone_visible live."""
    reader, writer = await asyncio.wait_for(
        asyncio.open_connection("127.0.0.1", port), timeout=UPSTREAM_IO_TIMEOUT_S
    )
    sock = writer.get_extra_info("socket")
    tune_tcp_socket(sock)
    try:
        req = (
            f"GET /stream{credentials[0]} HTTP/1.1\r\n"
            f"{credentials[1]}"
            f"Host: 127.0.0.1:{port}\r\n"
            "Connection: close\r\n\r\n"
        ).encode("ascii")
        writer.write(req)
        await _drain_with_timeout(writer, UPSTREAM_IO_TIMEOUT_S)
        while await asyncio.wait_for(reader.read(65536), timeout=UPSTREAM_IO_TIMEOUT_S):
            if sock is not None:
                quickack(sock)
    except asyncio.CancelledError:
        raise
    except (OSError, asyncio.TimeoutError):
        pass
    finally:
        await close_writer(writer)


async def vodka_status(port, credentials):
    """Check pairing and read the backend's current capabilities and phone state."""
    query, headers = credentials
    code, body = await vodka_http_request(port, "GET", "/api/status" + query, auth_headers=headers)
    if code in (401, 403):
        raise UnauthorizedError()
    if code != 200:
        raise ConnectionError("Vodka status unavailable")
    status = json.loads(body)
    if not isinstance(status, dict) or not isinstance(status.get("phone_visible"), bool):
        raise ValueError("invalid Vodka status")
    return status


def visible_frame(status):
    if not status["phone_visible"]:
        return None
    frame = status.get("frames")
    if not isinstance(frame, int) or frame < 0:
        raise ValueError("invalid Vodka frame counter")
    return frame


async def vodka_visible_frame(port, credentials):
    return visible_frame(await vodka_status(port, credentials))


async def vodka_stow_all(port, credentials, baseline):
    """Keep capture active during stow. Only press Back after seeing new frames.

    A stale phone_visible or a counter reset after a restart must not trigger
    another Back in the world, where it can make the character crouch.
    """
    query, headers = credentials
    back_path = "/api/input" + (query + "&" if query else "?") + "btn=B&ms=60"
    keep_stream = asyncio.create_task(_drain_stream(port, credentials))
    try:
        for _ in range(STOW_MAX_PRESSES):
            await asyncio.sleep(STOW_TAIL_DELAY_S)
            current = await vodka_visible_frame(port, credentials)
            if current is None or current <= baseline:
                return
            code, _ = await vodka_http_request(port, "POST", back_path, auth_headers=headers)
            if code != 200:
                return
            await asyncio.sleep(STOW_POLL_DELAY_S)
            baseline = await vodka_visible_frame(port, credentials)
            if baseline is None or baseline < current:
                return
    except (OSError, asyncio.TimeoutError, ValueError, HttpClientError, asyncio.IncompleteReadError):
        return
    finally:
        keep_stream.cancel()
        try:
            await keep_stream
        except (asyncio.CancelledError, Exception):
            pass


def json_keepalive_response(payload, close=False):
    body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    conn = "close" if close else "keep-alive"
    return (
        b"HTTP/1.1 200 OK\r\n"
        b"Content-Type: application/json\r\n"
        + f"Content-Length: {len(body)}\r\nConnection: {conn}\r\n\r\n".encode("ascii")
        + body
    )


def _client_wants_close(start_line, headers):
    conn = headers.get("connection", "").lower()
    if "close" in conn:
        return True
    parts = start_line.split(" ", 2)
    version = parts[2] if len(parts) >= 3 else "HTTP/1.1"
    if version.startswith("HTTP/1.0") and "keep-alive" not in conn:
        return True
    return False


async def handle_http_keepalive(
    reader,
    writer,
    client_sock,
    first_req,
    first_body,
    *,
    is_vodka,
    title_socket,
    vodka_port,
    stow_state,
    source=None,
    upstream=None,
    upstream_sock=None,
    on_response_start=None,
    reset_response_state=None,
):
    """Handle framed, timeout-bounded HTTP/1.1 keep-alive requests for PengVIn or Vodka."""
    pending = (first_req, first_body)

    async def close_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is not None:
            await close_writer(upstream)
        source = None
        upstream = None
        upstream_sock = None

    async def ensure_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is not None and (upstream.is_closing() or source.at_eof()):
            await close_upstream()
        if upstream is None:
            if is_vodka:
                source, upstream = await asyncio.wait_for(
                    asyncio.open_connection("127.0.0.1", vodka_port),
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                )
                upstream_sock = upstream.get_extra_info("socket")
                tune_tcp_socket(upstream_sock)
            else:
                source, upstream = await asyncio.wait_for(
                    asyncio.open_unix_connection(title_socket),
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                )
                upstream_sock = None

    def cancel_stow():
        task = stow_state.get("task")
        if task is not None and not task.done():
            task.cancel()
        stow_state["task"] = None

    try:
        while True:
            if reset_response_state is not None:
                reset_response_state()
            if pending is not None:
                req, req_body = pending
                pending = None
            else:
                req = await read_http_head(
                    reader,
                    client_sock,
                    first_line_timeout=KEEPALIVE_IDLE_TIMEOUT_S,
                    header_timeout=HEADER_READ_TIMEOUT_S,
                    is_client=True,
                    idle_ok=True,
                )
                if req is None:
                    break
                req_body = await read_http_body(
                    reader,
                    req[2],
                    client_sock,
                    max_bytes=MAX_REQUEST_BODY_BYTES,
                    timeout=BODY_READ_TIMEOUT_S,
                    is_client=True,
                )

            raw_req, start_line, req_headers = req
            client_wants_close = _client_wants_close(start_line, req_headers)
            method, path, query = parse_request_target(start_line, is_vodka=is_vodka)

            if method == "GET" and path == "/":
                if on_response_start is not None:
                    on_response_start()
                writer.write(web_companion_response())
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                break

            if path == "/stream":
                for attempt in range(2):
                    reused = upstream is not None and not upstream.is_closing()
                    await ensure_upstream()
                    try:
                        await proxy_mjpeg_latest(
                            source, upstream, reader, writer, client_sock, upstream_sock,
                            raw_req, req_body, on_response_start=on_response_start,
                            retryable=reused and attempt == 0,
                        )
                        break
                    except _StaleUpstreamError:
                        await close_upstream()
                        if not reused or attempt == 1:
                            raise ConnectionError("upstream closed")
                break

            if path == "/api/ws" and req_headers.get("upgrade", "").lower() == "websocket":
                for attempt in range(2):
                    reused = upstream is not None and not upstream.is_closing()
                    await ensure_upstream()
                    try:
                        await proxy_websocket(
                            source, upstream, reader, writer, client_sock, upstream_sock,
                            raw_req, req_body, on_response_start=on_response_start,
                            retryable=reused and attempt == 0,
                        )
                        break
                    except _StaleUpstreamError:
                        await close_upstream()
                        if not reused or attempt == 1:
                            raise ConnectionError("upstream closed")
                break

            if is_vodka and path == "/api/lock":
                credentials = vodka_auth(query, req_headers)
                # Validate with the live game *before* acknowledging or touching
                # an existing stow. Two rapid lock events share the same task.
                status = await vodka_status(vodka_port, credentials)
                if status.get("batch_input") is not True:
                    baseline = visible_frame(status)
                    task = stow_state.get("task")
                    if baseline is not None and (task is None or task.done()):
                        stow_state["task"] = asyncio.create_task(
                            vodka_stow_all(vodka_port, credentials, baseline)
                        )
                    if on_response_start is not None:
                        on_response_start()
                    writer.write(json_keepalive_response(
                        {"ok": True, "stowing": True}, close=client_wants_close,
                    ))
                    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                    if client_wants_close:
                        break
                    continue

            # Only status polling is safe to replay after a lost response.
            # The upstream may already have accepted a tap or a whole sequence.
            resp = None
            for attempt in range(2):
                reused = upstream is not None and not upstream.is_closing()
                await ensure_upstream()
                try:
                    upstream.write(raw_req)
                    if req_body:
                        upstream.write(req_body)
                    await _drain_with_timeout(upstream, UPSTREAM_IO_TIMEOUT_S)
                    resp = await read_http_head(
                        source,
                        upstream_sock,
                        first_line_timeout=UPSTREAM_IO_TIMEOUT_S,
                        header_timeout=UPSTREAM_IO_TIMEOUT_S,
                        is_client=False,
                    )
                    if resp is not None:
                        break
                except (OSError, asyncio.TimeoutError, TimeoutError):
                    pass
                await close_upstream()
                if method != "GET" or not reused or attempt == 1:
                    raise ConnectionError("upstream closed")

            raw_resp, resp_status_line, resp_headers = resp
            status_code = parse_status_code(resp_status_line)
            if is_vodka and 200 <= status_code < 300 and path in (
                "/api/unlock", "/api/input", "/api/input/seq", "/api/touch"
            ):
                cancel_stow()
            no_body = (100 <= status_code < 200) or status_code in (204, 304)
            has_len = "content-length" in resp_headers
            is_chunked = "chunked" in resp_headers.get("transfer-encoding", "").lower()
            upstream_closes = "close" in resp_headers.get("connection", "").lower()

            if no_body:
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if upstream_closes:
                    await close_upstream()
                if client_wants_close or status_code in (401, 403):
                    break
            elif has_len or is_chunked:
                resp_body = await read_http_body(
                    source,
                    resp_headers,
                    upstream_sock,
                    max_bytes=MAX_RESPONSE_BODY_BYTES,
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                    is_client=False,
                )
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                if resp_body:
                    writer.write(resp_body)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if upstream_closes:
                    await close_upstream()
                # A rejected pairing has no business holding a keep-alive slot.
                if client_wants_close or status_code in (401, 403):
                    break
            else:
                # Response length delimited by EOF: stream it through and close both sides cleanly.
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                await copy(
                    source,
                    writer,
                    upstream_sock,
                    read_timeout=UPSTREAM_IO_TIMEOUT_S,
                    write_timeout=STREAM_WRITE_TIMEOUT_S,
                )
                await close_upstream()
                break
    finally:
        await close_upstream()


async def serve(args):
    title_socket = None
    if hasattr(asyncio, "open_unix_connection"):
        if args.socket:
            title_socket = Path(args.socket)
        elif os.environ.get("XDG_RUNTIME_DIR"):
            title_socket = Path(os.environ["XDG_RUNTIME_DIR"]) / "ifruit-companion/pengvin.sock"
    connections = 0
    stow_state = {"task": None}

    async def client(reader, writer):
        nonlocal connections
        if connections >= MAX_CONNECTIONS:
            await close_writer(writer)
            return
        connections += 1
        upstream = None
        response_started = False
        client_sock = writer.get_extra_info("socket")
        tune_tcp_socket(client_sock)

        def mark_response_started():
            nonlocal response_started
            response_started = True

        def reset_response_started():
            nonlocal response_started
            response_started = False

        try:
            first_req = await read_http_head(
                reader,
                client_sock,
                first_line_timeout=HEADER_READ_TIMEOUT_S,
                header_timeout=HEADER_READ_TIMEOUT_S,
                is_client=True,
            )
            if first_req is None:
                return
            _, _, first_headers = first_req
            first_body = await read_http_body(
                reader,
                first_headers,
                client_sock,
                max_bytes=MAX_REQUEST_BODY_BYTES,
                timeout=BODY_READ_TIMEOUT_S,
                is_client=True,
            )
            first_parts = first_req[1].split(" ")
            if len(first_parts) == 3 and first_parts[0] == "GET" and first_parts[1].partition("?")[0] == "/":
                mark_response_started()
                writer.write(web_companion_response())
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                return
            source = None
            if title_socket is not None:
                try:
                    source, upstream = await asyncio.wait_for(
                        asyncio.open_unix_connection(title_socket),
                        timeout=UPSTREAM_IO_TIMEOUT_S,
                    )
                except (FileNotFoundError, ConnectionRefusedError):
                    pass

            await handle_http_keepalive(
                reader,
                writer,
                client_sock,
                first_req,
                first_body,
                is_vodka=upstream is None,
                title_socket=title_socket,
                vodka_port=args.vodka_port,
                stow_state=stow_state,
                source=source,
                upstream=upstream,
                on_response_start=mark_response_started,
                reset_response_state=reset_response_started,
            )
            # handle_http_keepalive closes upstream in its finally block.
            upstream = None
        except IdleTimeoutError:
            pass
        except HttpClientError as exc:
            if not response_started:
                try:
                    writer.write(exc.response)
                    await _drain_with_timeout(writer, 2.0)
                except (OSError, asyncio.TimeoutError):
                    pass
        except (
            OSError,
            ValueError,
            TimeoutError,
            asyncio.TimeoutError,
            asyncio.IncompleteReadError,
            ConnectionError,
        ):
            if not response_started:
                try:
                    writer.write(UNAVAILABLE)
                    await _drain_with_timeout(writer, 2.0)
                except (OSError, asyncio.TimeoutError):
                    pass
        finally:
            if upstream is not None:
                await close_writer(upstream)
            await close_writer(writer)
            connections -= 1

    async with await asyncio.start_server(
        client,
        args.address,
        args.port,
        backlog=64,
        limit=STREAM_READER_LIMIT,
        reuse_address=True,
    ) as server:
        await server.serve_forever()


def format_qr_urls(address, port, token, pin):
    """Build (base_url, web_qr_url, android_deep_link) with IPv6 bracketing and wildcard lookup."""
    host = address
    if host in ("0.0.0.0", "::", ""):
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
                s.connect(("192.0.2.1", 80))
                host = s.getsockname()[0]
        except OSError:
            host = address
    host_fmt = f"[{host}]" if ":" in host and not host.startswith("[") else host
    base_url = f"http://{host_fmt}:{port}"
    frag = urlencode([("t", token), ("pin", pin)])
    web_url = f"{base_url}/#{frag}"
    android_params = [("host", base_url), ("t", token)]
    if pin:
        android_params.append(("pin", pin))
    android_url = f"ifruit://pair?{urlencode(android_params)}"
    return base_url, web_url, android_url


def load_qr_credentials(args):
    token = args.token or ""
    pin = args.pin or ""
    if not token and args.config:
        data = json.loads(Path(args.config).read_text(encoding="utf-8"))
        token = str(data.get("token", "")).strip()
        pin = str(data.get("pin", "")).strip()
    if not token:
        for candidate in (
            Path.home() / ".local/share/PengVIn/mods/.pengvin/data/ifruit-companion/companion.json",
            Path.home() / ".local/share/larp/ifruit_companion.json",
        ):
            if candidate.is_file():
                try:
                    data = json.loads(candidate.read_text(encoding="utf-8"))
                    if data.get("token"):
                        token = str(data["token"]).strip()
                        pin = str(data.get("pin", "")).strip()
                        break
                except (OSError, ValueError):
                    pass
    return token, pin


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", action="version", version="0.6.0")
    parser.add_argument("--address", required=True)
    parser.add_argument("--port", type=int, default=8768)
    parser.add_argument("--vodka-port", type=int, default=8769)
    parser.add_argument(
        "--socket",
        help="Path to PengVIn's Unix socket (default: $XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock)",
    )
    parser.add_argument("--show-qr", action="store_true", help="Print a scannable pairing QR code on startup")
    parser.add_argument("--qr-android", action="store_true", help="Also print a second QR code for the Android ifruit://pair deep-link")
    parser.add_argument("--config", help="Path to companion.json / ifruit_companion.json for --show-qr")
    parser.add_argument("--token", help="Pairing token override for --show-qr")
    parser.add_argument("--pin", help="Pairing PIN override for --show-qr")
    cli_args = parser.parse_args()
    if cli_args.show_qr:
        tok, pin = load_qr_credentials(cli_args)
        if tok:
            base_url, web_url, android_url = format_qr_urls(
                cli_args.address, cli_args.port, tok, pin
            )
            print(f"Web / Universal Pair URL: {base_url}/")
            print(render_qr_terminal(web_url))
            print(f"Android deep-link: {android_url}")
            if cli_args.qr_android:
                print(render_qr_terminal(android_url))
        else:
            print("Warning: --show-qr requested but no pairing credentials found (pass --config or --token/--pin).")
    asyncio.run(serve(cli_args))
