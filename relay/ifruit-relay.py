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
import ssl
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
    "GET": {"/", "/manifest.json", "/sw.js", "/icon.svg", "/api/status", "/api/handset", "/api/ws", "/stream", "/api/mods", "/api/gallery", "/api/gallery/photo"},
    "POST": {"/api/unlock", "/api/lock", "/api/input", "/api/input/seq", "/api/resync", "/api/touch", "/api/look", "/api/camera", "/api/config", "/api/unpair", "/api/quick/messages"},
}

WEB_COMPANION_CSP = (
    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; "
    "img-src 'self' blob: data:; connect-src 'self' ws: wss:; worker-src 'self'"
)

PWA_MANIFEST = (
    b'{"name":"iFruit Companion","short_name":"iFruit","start_url":"/","display":"standalone",'
    b'"orientation":"portrait","background_color":"#090d17","theme_color":"#090d17",'
    b'"icons":[{"src":"/icon.svg","sizes":"any","type":"image/svg+xml","purpose":"any maskable"}]}'
)

PWA_SW = (
    b"'use strict';\n"
    b"self.addEventListener('install', function(){ self.skipWaiting(); });\n"
    b"self.addEventListener('activate', function(e){ e.waitUntil(self.clients.claim()); });\n"
    b"self.addEventListener('fetch', function(e){\n"
    b"  var u = new URL(e.request.url);\n"
    b"  if (e.request.method !== 'GET' || u.origin !== self.location.origin) return;\n"
    b"  if (u.pathname.startsWith('/api/') || u.pathname === '/stream' || u.pathname === '/pair' || u.pathname === '/setup' || u.pathname === '/iFruitCompanion.apk') return;\n"
    b"  e.respondWith(fetch(e.request).catch(function(){ return new Response('Offline', {status: 503}); }));\n"
    b"});\n"
)

PWA_ICON_SVG = (
    b'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="40" height="40">'
    b'<rect width="40" height="40" rx="9" fill="#101815"/>'
    b'<rect x="11" y="4" width="18" height="32" rx="4" fill="#1d2b24" stroke="#6fe86f" stroke-width="2"/>'
    b'<rect x="14" y="8" width="12" height="21" rx="2" fill="#0b110f"/>'
    b'<circle cx="20" cy="18.5" r="4.5" fill="none" stroke="#6fe86f" stroke-width="1.6"/>'
    b'<circle cx="20" cy="18.5" r="1.6" fill="#6fe86f"/>'
    b'<rect x="17" y="32" width="6" height="1.6" rx="0.8" fill="#6fe86f"/>'
    b'</svg>'
)

WEB_COMPANION_HTML = r"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no,viewport-fit=cover">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="theme-color" content="#070711">
<link rel="manifest" href="/manifest.json">
<link rel="icon" type="image/svg+xml" href="/icon.svg">
<title>iFruit Companion</title>
<style>
:root{--bg:#070711;--fg:#fcfaff;--card:#171625;--btn:rgba(255,255,255,.1);--btn-hi:rgba(255,255,255,.18);--muted:#bab8ce;--border:rgba(255,255,255,.12);--standby-bg:radial-gradient(circle at 30% 15%,#3b2869,#12111e 55%,#070711)}
:root[data-theme="light"]{--bg:#f2f3f8;--fg:#171625;--card:#ffffff;--btn:rgba(23,22,37,.08);--btn-hi:rgba(23,22,37,.16);--muted:#56546b;--border:rgba(23,22,37,.14);--standby-bg:radial-gradient(circle at 30% 15%,#dfd8fb,#eef0f8 55%,#e2e4f0)}
*{box-sizing:border-box;-webkit-tap-highlight-color:transparent;user-select:none}
html,body{margin:0;height:100%;overflow:hidden;background:var(--bg);color:var(--fg);font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;touch-action:none}
#notice{position:fixed;top:8%;left:50%;transform:translateX(-50%);background:#251c38;color:white;padding:12px 18px;border-radius:14px;z-index:50;pointer-events:none}
#view-only{position:fixed;bottom:calc(24px + env(safe-area-inset-bottom));left:50%;transform:translateX(-50%);padding:5px 11px;background:rgba(12,11,24,.84);color:#eeeafc;border-radius:12px;font-size:12px;white-space:nowrap;pointer-events:none}
#app{position:relative;width:100%;height:100%;display:flex;align-items:center;justify-content:center}
#screen{max-width:100%;max-height:100%;aspect-ratio:1/2;object-fit:contain;display:block;pointer-events:auto}
#standby,#sheet-bg,#setup,#gallery-bg,#lightbox{position:fixed;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center}
#standby{background:var(--standby-bg);background-size:cover;background-position:center;gap:10px;text-align:center;overflow-y:auto;touch-action:pan-y;justify-content:safe center;
 padding:max(14px,env(safe-area-inset-top)) max(14px,env(safe-area-inset-right)) max(14px,env(safe-area-inset-bottom)) max(14px,env(safe-area-inset-left))}
#standby.has-wall::before{content:"";position:absolute;inset:0;background:linear-gradient(180deg,rgba(7,7,17,.45),rgba(7,7,17,.65));pointer-events:none}
#standby>*{position:relative;z-index:1;flex-shrink:0}
#standby h1{margin:0;font-size:32px;letter-spacing:-0.04em}
#status-text{flex:none;background:transparent;color:var(--muted);font-size:15px;padding:0 16px}
#standby-actions{display:flex;gap:8px;flex-wrap:wrap;justify-content:center;margin-top:6px}
#standby-actions button{flex:0 0 auto;min-height:46px;padding:0 16px;background:var(--btn-hi);color:var(--fg);font-size:14px;backdrop-filter:blur(8px)}
#standby.has-wall,#standby.has-wall #status-text,#standby.has-wall button{color:#fff}
#standby.has-wall #standby-actions button{background:#252337eb}
#drive{--mint:#80f4d0;flex:none;display:grid;grid-template-columns:32% 68%;align-items:center;width:min(100%,760px);padding:clamp(18px,5vw,36px) 0;border:1px solid #ffffff26;border-radius:24px;background:linear-gradient(120deg,#153238,#171a2c 62%);color:#f6faff;box-shadow:0 12px 40px #07071130;font-family:inherit;font-size:1rem;line-height:1.2;font-variant-numeric:tabular-nums;margin:6px 0}
#drive:focus-visible{outline:3px solid var(--mint);outline-offset:3px}
:root[data-theme="light"] #drive:focus-visible{outline-color:#0c6650}
#drive-gauge,#drive-guide{display:grid;gap:5px;place-items:center}
#drive-speed{font-size:clamp(2.6rem,12vw,5rem);letter-spacing:-.055em;color:var(--mint);line-height:1}
#drive-units,#drive-detail{color:#d1dae9;font-size:clamp(.86rem,3.8vw,1.1rem)}
#drive-route{display:grid;grid-template-columns:26% 1fr;align-items:center;padding:3px 4% 3px 3%;border-left:1px solid #ffffff2b}
#drive svg{width:100%;max-width:68px;justify-self:center;color:var(--mint)}
#drive-heading{color:var(--mint);font-size:clamp(1rem,4.6vw,1.5rem);font-weight:600}
#drive-guide{min-width:0;overflow-wrap:anywhere}
#drive-range{font-size:clamp(1.35rem,6.4vw,2.5rem);letter-spacing:-.035em}
#drive-enabled{width:22px;min-height:22px;accent-color:#8365d3}
#drive-option{display:flex;gap:9px;align-items:center;min-height:46px;cursor:pointer}
@media(min-width:600px){
 #drive{grid-template-columns:45% 45%;column-gap:10%}
 #drive-route{border:0;padding-left:0}
}
@media(max-height:440px){
 #standby{gap:6px}
 #standby h1{font-size:22px}
 #drive{margin:0;padding:10px 0}
 #drive-speed{font-size:3rem}
 #drive-range{font-size:1.5rem}
 #drive-heading{font-size:1.1rem}
 #drive-detail,#drive-units{font-size:.9rem}
}
.hidden{display:none!important}
#handle{position:fixed;bottom:0;left:50%;transform:translateX(-50%);width:150px;height:40px;display:flex;align-items:flex-end;justify-content:center;padding-bottom:10px;z-index:20}
#handle::after{content:"";width:108px;height:5px;border-radius:3px;background:rgba(255,255,255,.55)}
#handle.pill::after{width:64px;height:7px;border-radius:4px;background:rgba(198,182,255,.85);box-shadow:0 2px 10px rgba(0,0,0,.35)}
#sheet-bg{background:rgba(5,5,16,.55);justify-content:flex-end;z-index:30}
#sheet{width:min(520px,calc(100% - 20px));margin:10px;padding:14px;border-radius:22px;background:var(--card);border:1px solid var(--border);color:var(--fg)}
.row{display:flex;gap:8px;margin-top:8px;align-items:center}
.row.top{margin-top:0;justify-content:space-between;padding:0 4px 6px}
.stats{color:var(--muted);font-size:13px}
button{flex:1;min-height:46px;border:0;border-radius:14px;background:var(--btn);color:var(--fg);font-size:15px;font-weight:500;cursor:pointer}
button:disabled{opacity:.4;cursor:default}
button:enabled:active{transform:scale(.97);background:var(--btn-hi)}
button.primary{background:#c6b6ff;color:#23173b;font-weight:700}
button.danger{background:#4d2028;color:#ffb8ac}
button.close{flex:0 0 42px;min-height:42px;background:transparent;font-size:22px}
#cam-bar{position:fixed;left:0;right:0;bottom:0;padding:10px 12px calc(16px + env(safe-area-inset-bottom));z-index:25;max-width:520px;margin:0 auto}
#capture-toast{position:fixed;left:50%;transform:translateX(-50%);bottom:calc(132px + env(safe-area-inset-bottom));z-index:26;display:flex;gap:8px;align-items:center;padding:8px 12px;border-radius:16px;background:rgba(23,22,37,.92);border:1px solid var(--border);color:#fcfaff;font-size:13px}
#capture-toast button{flex:0 0 auto;min-height:36px;padding:0 14px;font-size:13px}
#gallery-bg{background:var(--bg);justify-content:flex-start;z-index:35;padding:12px}
#gallery-head{width:min(720px,100%);display:flex;align-items:center;justify-content:space-between;gap:8px;padding-bottom:10px}
#gallery-grid{width:min(720px,100%);flex:1;overflow-y:auto;touch-action:pan-y;display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:6px;align-content:start;padding-bottom:20px}
.g-tile{position:relative;aspect-ratio:1/1;border-radius:10px;overflow:hidden;background:#1c1a2c;border:0;padding:0;min-height:0}
.g-tile img{width:100%;height:100%;object-fit:cover;display:block}
#lightbox{background:rgba(5,5,12,.96);color:#fff;--muted:#ddd;--fg:#fff;--btn:#303042;z-index:45;padding:12px;justify-content:space-between}
#lb-view{width:100%;min-height:0;flex:1;overflow:hidden;margin:8px 0}
#lb-img{width:100%;height:100%;object-fit:contain;border-radius:10px;transition:transform .12s ease}
#lb-bar{width:min(520px,100%);display:flex;gap:8px;flex-wrap:wrap;flex-shrink:0}
#lb-bar button{flex:1 0 auto;padding:0 10px}
#lb-title{overflow-wrap:anywhere}
#lightbox .row{flex-shrink:0}
#setup{background:var(--bg);padding:24px;z-index:40;justify-content:flex-start;overflow-y:auto;touch-action:pan-y;overscroll-behavior:contain}
#setup form{flex:none;margin-block:auto;width:min(420px,100%);display:flex;flex-direction:column;gap:10px}
#setup h2{margin:0 0 4px;font-size:26px}
input{width:100%;min-height:48px;border-radius:14px;border:1px solid var(--border);background:var(--card);color:var(--fg);padding:0 14px;font-size:15px}
#setup input{user-select:text;font-size:16px}
.msg{color:var(--fg);font-size:14px;min-height:18px;scroll-margin-block:12px}
#gps{position:fixed;inset:0;z-index:25;overflow:auto;touch-action:pan-y;background:var(--bg);
 padding:max(14px,env(safe-area-inset-top)) max(14px,env(safe-area-inset-right)) max(14px,env(safe-area-inset-bottom)) max(14px,env(safe-area-inset-left))}
#gps-panel{max-width:520px;margin:auto}
#gps .row{align-items:center;gap:8px;margin-bottom:10px}
#gps strong{font-size:24px}
#gps-scale{color:var(--muted);flex:1}
#gps-close{max-width:84px}
#gps-map{display:block;width:100%;aspect-ratio:1;background:#192138;border-radius:20px;margin-bottom:10px;cursor:crosshair;touch-action:manipulation}
#gps-hint{min-height:46px;display:flex;align-items:center;line-height:1.35;padding:5px 0}
#gps-find{width:100%;font-size:16px;margin:4px 0}
#gps-results button{display:block;text-align:left;width:100%;margin-top:6px;padding:10px 14px}
@media(min-width:650px){
 #gps-panel{max-width:910px}
 #gps-layout{display:grid;grid-template-columns:1.15fr 1fr;gap:22px}
}
</style>
</head>
<body>
<div id="notice" role="status" class="hidden"></div>
<div id="app">
  <img id="screen" alt="iFruit live screen" draggable="false">
</div>
<div id="standby">
  <h1>iFruit</h1>
  <button id="drive" type="button" class="hidden" title="Switch between kilometres and miles">
    <span id="drive-gauge"><strong id="drive-speed"></strong><span id="drive-units"></span></span>
    <span id="drive-route">
      <svg viewBox="0 0 48 48" aria-hidden="true" focusable="false">
        <path id="drive-icon" fill="none" stroke="currentColor" stroke-width="4.5" stroke-linejoin="round" stroke-linecap="round"/>
      </svg>
      <span id="drive-guide">
        <span id="drive-heading"></span>
        <strong id="drive-range"></strong>
        <span id="drive-detail"></span>
      </span>
    </span>
  </button>
  <button id="status-text" type="button">Tap to wake</button>
  <div id="standby-actions">
    <button id="gps-open" class="hidden">GPS</button>
    <button id="standby-messages">Messages</button>
    <button id="standby-gallery">Gallery</button>
    <button id="standby-setup">Setup</button>
  </div>
</div>
<div id="gps" class="hidden" role="dialog" aria-label="Game GPS">
 <div id="gps-panel">
  <div class="row"><strong>GPS</strong><span id="gps-scale"></span><button id="gps-close">Done</button></div>
  <div id="gps-layout">
   <div>
    <svg id="gps-map" viewBox="0 0 400 400" aria-label="Route and nearby locations, north up">
     <defs><pattern id="gps-grid" width="40" height="40" patternUnits="userSpaceOnUse">
      <path d="M40 0H0V40" fill="none" stroke="#344159" stroke-width="1.5"/>
     </pattern></defs>
     <rect width="400" height="400" fill="url(#gps-grid)"/>
     <path id="gps-route" fill="none" stroke="#b296ff" stroke-linecap="round" stroke-linejoin="round" stroke-width="6"/>
     <path id="gps-pois" stroke="#8bedd7" stroke-linecap="round" stroke-width="9"/>
     <path id="gps-player" fill="#fff" stroke="#243048" stroke-width="2" d="M200 183L211 212L200 207L189 212Z"/>
     <circle id="gps-pin" r="9" fill="#ff9ca4" stroke="white" stroke-width="2" cx="-50"/>
     <circle id="gps-target" r="13" fill="none" stroke="#ffdb84" stroke-width="4" cx="-50"/>
     <text x="13" y="25" fill="#becbe2" font-size="15">↑ N</text>
    </svg>
    <div class="row"><button id="gps-minus" aria-label="Zoom out">−</button>
      <button id="gps-plus" aria-label="Zoom in">+</button><button id="gps-clear">Clear pin</button></div>
   </div>
   <div>
    <div id="gps-hint" role="status"></div>
    <div class="row"><button id="gps-set" class="primary" disabled>Set pin</button>
      <button id="gps-cancel" disabled>Cancel</button></div>
    <input type="search" id="gps-find" placeholder="Search nearby" aria-label="Search nearby" autocomplete="off"/>
    <div id="gps-results"></div>
   </div>
  </div>
 </div>
</div>
<div id="view-only" role="status" class="hidden">View only · Use in-game controls</div>
<div id="handle" class="hidden" aria-label="Controls"></div>
<div id="capture-toast" role="status" class="hidden">
  <span>Photo taken</span>
  <button class="primary" id="toast-save">Save</button>
  <button id="toast-retake">Retake</button>
</div>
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
    <button id="cam-gallery">Gallery</button>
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
      <button data-btn="LB">LB</button><button data-btn="RB">RB</button><button id="btn-gallery">Gallery</button><button class="primary" id="btn-stow">Stow</button>
    </div>
    <div class="row">
      <button id="btn-fps">60 FPS</button><button id="btn-qual">Bal 62</button><button id="btn-setup">Setup</button>
    </div>
    <div class="row">
      <button id="btn-theme">Dark</button><button id="btn-nav-style">Handle</button>
    </div>
    <p id="managed-hint" class="stats hidden">Swipe to move the highlight. Tap anywhere to select. Tap with two fingers to go back.</p>
    <p id="back-hint" class="stats hidden">While the app starts, use Back or tap with two fingers to go back.</p>
  </div>
</div>
<div id="gallery-bg" class="hidden">
  <div id="gallery-head">
    <strong>Snapmatic Gallery</strong>
    <span class="stats" id="gallery-msg" role="status"></span>
    <button class="close" id="close-gallery" aria-label="Close gallery">&times;</button>
  </div>
  <div id="gallery-grid"></div>
</div>
<div id="lightbox" class="hidden">
  <div class="row" style="width:min(520px,100%);justify-content:space-between;margin-top:0">
    <span class="stats" id="lb-title"></span>
    <button class="close" id="lb-close" aria-label="Close photo">&times;</button>
  </div>
  <div id="lb-view"><img id="lb-img" alt="Snapmatic photo"></div>
  <div id="lb-bar">
    <button id="lb-prev">Prev</button>
    <button id="lb-next">Next</button>
    <button class="primary" id="lb-download">Download</button>
    <button id="lb-wall">Wallpaper</button>
    <button id="lb-reset-wall">Reset</button>
  </div>
</div>
<div id="setup" class="hidden">
  <form id="setup-form">
    <h2>iFruit Companion</h2>
    <div id="device-reference" class="stats" hidden></div>
    <p class="stats" style="margin:0 0 8px">Enter your pairing token and PIN (or scan the relay QR code).</p>
    <input id="in-token" placeholder="Token" autocomplete="off" required>
    <input id="in-pin" placeholder="PIN" inputmode="numeric" autocomplete="off">
    <div class="msg" id="setup-msg" role="status"></div>
    <button class="primary" id="save-pairing" type="submit">Save and connect</button>
    <label id="drive-option"><input id="drive-enabled" type="checkbox">Driving dashboard on standby</label>
    <button type="button" id="btn-forget">Forget this browser</button>
    <button class="danger" type="button" id="btn-unpair">Unpair all devices</button>
  </form>
</div>
<script>
(() => {
  const $ = id => document.getElementById(id);
  const screen = $('screen'), standby = $('standby'), statusText = $('status-text');
  const handle = $('handle'), camBar = $('cam-bar'), sheetBg = $('sheet-bg'), setup = $('setup');
  const stats = $('stats'), btnFps = $('btn-fps'), btnQual = $('btn-qual'), btnGyro = $('btn-gyro');
  const FPS_STEPS = [60, 30, 15], QUAL_STEPS = [[45,'Low 45'],[62,'Bal 62'],[82,'High 82']];
  const PHOTO_NAME_RE = /^(GA8|GA411)[0-9_]{1,48}$/;
  const validPhotoName = n => typeof n === 'string' && PHOTO_NAME_RE.test(n);
  const captureToast = $('capture-toast'), galleryBg = $('gallery-bg'), galleryGrid = $('gallery-grid');
  const galleryMsg = $('gallery-msg'), lightbox = $('lightbox'), lbImg = $('lb-img'), lbTitle = $('lb-title');
  const btnTheme = $('btn-theme'), btnNavStyle = $('btn-nav-style');
  let theme = localStorage.getItem('ifruit_theme') === 'light' ? 'light' : 'dark';
  let navStyle = localStorage.getItem('ifruit_nav_style') === 'pill' ? 'pill' : 'handle';
  const rawWall = localStorage.getItem('ifruit_wallpaper') || '';
  let wallpaperName = validPhotoName(rawWall) ? rawWall : '';
  let wallUrl = '', wakeLock = null, toastTimer = null;
  let lastFrameCount = null, lastFrameAt = 0, liveFps = null, lastRttMs = null;
  let galleryPhotos = [], galleryIndex = -1, galleryRequest = null, lbScale = 1, lbLastTap = 0, lbSwipeX = null;
  // Mirror Handset.Drive's limits and distinguish road guidance from a direct bearing.
  const drive = $('drive'), driveEnabled = $('drive-enabled');
  drive.classList.add('hidden');
  driveEnabled.checked = localStorage.getItem('ifruit_drive_enabled') !== '0';
  let miles = localStorage.getItem('ifruit_drive_miles') === '1';
  let reading = null, driveTimer = null, driveDeadline = 0;
  const turns = new Map([
    ['left', 'Turn left'], ['right', 'Turn right'], ['keep_left', 'Keep left'],
    ['keep_right', 'Keep right'], ['u_turn', 'U-turn']
  ]);
  function distanceLabel(m) {
    if (miles) return m < 160.9344 ? Math.round(m / .3048) + ' ft' : (Math.round(m * 100 / 1609.344) / 100).toFixed(2) + ' mi';
    return m < 1000 ? Math.round(m) + ' m' : (Math.round(m / 100) / 10).toFixed(1) + ' km';
  }
  function guidance(d) {
    if (!Number.isFinite(d.bearing) || !Number.isFinite(d.distance) || d.distance < 0 || d.distance >= 100000)
      return ['Navigation', 'Set a waypoint', 'On the game map', 'M24 43S10 29 10 18a14 14 0 1 1 28 0C38 29 24 43 24 43ZM24 14a4 4 0 1 0 .01 0'];
    const road = Number.isFinite(d.road_m) && d.road_m >= 5 && d.road_m < 100000 ? d.road_m : 0;
    if (d.distance < 35 && road < 35)
      return ['Arrived', 'At waypoint', 'Within ' + distanceLabel(35), 'M7 24l11 11L41 12'];
    if (!road) {
      const angle = d.bearing % 360;
      const sides = ['Ahead','Ahead right','Right','Behind right','Behind','Behind left','Left','Ahead left'];
      return ['Direct to pin', distanceLabel(d.distance), sides[Math.round(angle / 45) & 7],
        'M24 5L40 41L24 34L8 41Z', 'rotate(' + angle + ' 24 24)'];
    }
    if (!turns.has(d.turn) || !Number.isFinite(d.turn_m) || d.turn_m < 0 || d.turn_m > road)
      return ['Follow route', distanceLabel(road), 'Remaining', 'M14 6L6 42M34 6L42 42M24 8v5m0 9v6m0 9v5'];
    const icon = d.turn === 'u_turn' ? 'M37 42V19a13 13 0 0 0-26 0v16M3 27l8 8 8-8' :
      d.turn.startsWith('keep_') ? 'M11 42V31Q11 26 15 22L32 6M16 6H32V22' :
      'M10 42V25Q10 16 19 16H40M29 5l11 11-11 11';
    const next = turns.has(d.then) && Number.isFinite(d.then_m) && d.then_m>0 && d.then_m+d.turn_m<=road
      ? 'Then ' + turns.get(d.then).toLowerCase() + ' in ' + distanceLabel(d.then_m) + ' · ' : '';
    return [turns.get(d.turn), distanceLabel(d.turn_m), next + distanceLabel(road) + ' remaining', icon,
      d.turn.endsWith('left') ? 'translate(48 0) scale(-1 1)' : ''];
  }
  function driveLabel(key, value) {
    const field = $('drive-' + key);
    if (field.textContent !== value) field.textContent = value;
  }
  function clearDrive() {
    clearTimeout(driveTimer);
    driveTimer = reading = null;
    if (statusText.textContent === 'Waiting for phone controls…') statusText.textContent = 'Waiting for the game…';
    drive.classList.add('hidden');
    drive.removeAttribute('aria-label');
    for (const key of ['speed','units','heading','range','detail']) driveLabel(key, '');
    $('drive-icon').removeAttribute('d');
    $('drive-icon').removeAttribute('transform');
  }
  function drawDrive() {
    if (!reading || performance.now() >= driveDeadline) { clearDrive(); return; }
    const valid = (v, limit) => Number.isFinite(v) && v >= 0 && v <= limit;
    const measured = valid(reading.vehicle_mps, 150);
    const speed = measured ? reading.vehicle_mps : valid(reading.ground_mps, 120) ? reading.ground_mps : null;
    const value = speed === null ? '—' : String(Math.round(speed * (miles ? 3600 / 1609.344 : 3.6)));
    const estimate = speed !== null && !measured;
    const [heading, distance, detail, icon, transform] = guidance(reading);
    driveLabel('speed', value);
    driveLabel('units', (estimate ? 'Est. ' : '') + (miles ? 'mph' : 'km/h'));
    driveLabel('heading', heading);
    driveLabel('range', distance);
    driveLabel('detail', detail);
    $('drive-icon').setAttribute('d', icon);
    if (transform) $('drive-icon').setAttribute('transform', transform);
    else $('drive-icon').removeAttribute('transform');
    const spoken = speed === null ? 'Speed unavailable' :
      (estimate ? 'Estimated ' : '') + value + (miles ? ' miles per hour' : ' kilometres per hour');
    drive.setAttribute('aria-label', [spoken,heading,distance,detail,'Switch to ' + (miles ? 'kilometres' : 'miles')].join('. '));
    drive.classList.remove('hidden');
  }
  function updateDrive(s, delay) {
    const d = s.drive;
    const ttl = d?.remaining_ms === undefined && s.game_hooked === true ? 3500 : d?.remaining_ms;
    const remaining = Number.isFinite(ttl) ? Math.min(ttl, 3500) - delay : 0;
    if (!driveEnabled.checked || document.hidden || s.phone_visible || d?.vehicle !== true || remaining <= 0) {
      if (reading) clearDrive();
      return;
    }
    clearTimeout(driveTimer);
    driveDeadline = performance.now() + remaining;
    driveTimer = setTimeout(clearDrive, remaining);
    reading = d;
    drawDrive();
  }
  drive.addEventListener('click', ev => {
    ev.stopPropagation();
    if (!reading || performance.now() >= driveDeadline) { clearDrive(); return; }
    miles = !miles;
    localStorage.setItem('ifruit_drive_miles', miles ? '1' : '0');
    drawDrive();
  });
  driveEnabled.addEventListener('change', () => {
    localStorage.setItem('ifruit_drive_enabled', driveEnabled.checked ? '1' : '0');
    if (!driveEnabled.checked) clearDrive();
  });
  function applyPrefs() {
    document.documentElement?.setAttribute?.('data-theme', theme);
    btnTheme.textContent = theme === 'light' ? 'Light' : 'Dark';
    handle.classList.toggle('pill', navStyle === 'pill');
    btnNavStyle.textContent = navStyle === 'pill' ? 'Pill' : 'Handle';
  }
  async function syncWakeLock(want) {
    if (typeof navigator === 'undefined' || !navigator.wakeLock?.request) return;
    if (want && !wakeLock) {
      try { wakeLock = await navigator.wakeLock.request('screen'); wakeLock.addEventListener?.('release', () => { wakeLock = null; }); } catch {}
    } else if (!want && wakeLock) {
      try { await wakeLock.release(); } catch {}
      wakeLock = null;
    }
  }
  function registerSW() {
    if (typeof navigator !== 'undefined' && navigator.serviceWorker?.register) {
      navigator.serviceWorker.register('/sw.js').catch(() => {});
    }
  }
  function hideCaptureToast() {
    clearTimeout(toastTimer);
    toastTimer = null;
    captureToast.classList.add('hidden');
  }
  function showCaptureToast() {
    captureToast.classList.remove('hidden');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(hideCaptureToast, 5000);
  }
  let creds = {t: localStorage.getItem('ifruit_t') || '', pin: localStorage.getItem('ifruit_pin') || ''};
  if (location.hash.length > 1) {
    const p = new URLSearchParams(location.hash.slice(1));
    if (p.get('t')) {
      creds = {t: p.get('t'), pin: p.get('pin') || ''};
      localStorage.setItem('ifruit_t', creds.t);
      localStorage.setItem('ifruit_pin', creds.pin);
      localStorage.setItem('ifruit_device_ref', '');
    }
    history.replaceState(null, '', '/');
  }
  function showDeviceReference(ref) {
    const label = $('device-reference');
    label.textContent = /^[a-f0-9]{6}$/.test(ref) ? 'Device reference · ' + ref : '';
    label.hidden = !label.textContent;
  }
  showDeviceReference(creds.t && localStorage.getItem('ifruit_device_ref'));
  let suspended = !!document.hidden, awaitingStatus = suspended, rejected = false;
  let ws = null, wsTimer = null, heartbeat = null, pollTimer = null, pollGeneration = 0;
  let streamLive = false, video = null, retryTimer = null, retryDelay = 350;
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
  // Only the standby GPS screen subscribes. Offsets are metres east/north
  // from the player at the selected revision, never a device location.
  const gps = $('gps'), gpsOpen = $('gps-open'), gpsMap = $('gps-map');
  let gpsLive=false, gpsReading=null, gpsPoll, gpsExpiry, gpsDeadline=0, span=1000;
  let chosen=null, gpsPending=null, resultKey='', gpsCapable=false;
  function gpsReady() {
    return gpsLive && gpsReading && performance.now() < gpsDeadline && !document.hidden;
  }
  function gpsChoice(target, hint) {
    chosen=target;
    $('gps-hint').textContent=hint;
    $('gps-set').textContent=target?.action === 'clear' ? 'Confirm clear' : 'Set pin';
    $('gps-set').disabled=$('gps-cancel').disabled=!target;
    const mark=$('gps-target');
    mark.setAttribute('cx',target?.action==='set' ? 200+target.x*400/span : -50);
    mark.setAttribute('cy',target?.action==='set' ? 200-target.y*400/span : -50);
  }
  function gpsReset(message) {
    clearTimeout(gpsExpiry);
    gpsReading=gpsPending=null;
    gpsChoice(null,message);
    $('gps-clear').disabled=true;
    $('gps-route').removeAttribute('d');
    $('gps-pois').removeAttribute('d');
    $('gps-pin').setAttribute('cx',-50);
    $('gps-player').setAttribute('visibility','hidden');
    $('gps-results').replaceChildren();
    resultKey='';
  }
  function closeGps() {
    gpsLive=false;
    clearTimeout(gpsPoll);
    gps.classList.add('hidden');
    $('gps-find').value='';
    gpsReset('');
  }
  function gpsStatus(available) {
    gpsCapable=available && ws?.readyState===1;
    gpsOpen.classList.toggle('hidden',!gpsCapable);
    if (!gpsCapable && gpsLive) { closeGps(); if (ws?.readyState===1) ensureStream(); }
  }
  function requestMap() {
    if (!gpsLive || !gpsCapable || document.hidden || !send({t:'gps',action:'map'})) { closeGps(); return; }
    gpsPoll=setTimeout(requestMap,500);
  }
  function pickPoint(x,y,label) {
    if (!gpsReady() || gpsPending || Math.max(Math.abs(x),Math.abs(y))>20000) return;
    const revision=gpsReading.revision;
    gpsChoice({action:'set',revision,x:Math.round(x),y:Math.round(y),until:performance.now()+4500},
      (gpsReading.pin ? 'Replace pin' : 'Set pin') + ' · ' + label);
  }
  function displayPlaces() {
    if (!gpsReady()) return;
    const search=$('gps-find').value.trim().toLowerCase();
    const places=gpsReading.places.filter(p=>p.name.toLowerCase().includes(search))
        .sort((a,b)=>Math.hypot(a.x,a.y)-Math.hypot(b.x,b.y)).slice(0,24);
    const labels=places.map(p=>p.name+' · '+distanceLabel(Math.hypot(p.x,p.y)));
    // Preserve keyboard focus across map refreshes, but resolve the target
    // against its displayed row and revision on every click.
    const list=$('gps-results'), key=JSON.stringify(labels);
    if (key!==resultKey) {
      list.replaceChildren(...labels.map(label=>{
        const btn=document.createElement('button');
        btn.textContent=label;
        return btn;
      }));
      resultKey=key;
      if (!labels.length) list.textContent=search ? 'No matching locations' : 'No nearby locations';
    }
    places.forEach((place,i)=>{
      list.children[i].onclick=()=>pickPoint(place.x,place.y,labels[i]);
    });
  }
  function drawMap() {
    if (!gpsReady()) return;
    const m=gpsReading, px=x=>200+x*400/span, py=y=>200-y*400/span;
    $('gps-scale').textContent=distanceLabel(span)+' across';
    $('gps-route').setAttribute('d',m.route.map(([x,y],i)=>(i?'L':'M')+px(x)+' '+py(y)).join(''));
    $('gps-pois').setAttribute('d',m.places.map(p=>'M'+px(p.x)+' '+py(p.y)+'h.01').join(''));
    $('gps-player').setAttribute('visibility','visible');
    $('gps-player').setAttribute('transform','rotate('+m.heading+' 200 200)');
    $('gps-pin').setAttribute('cx',m.pin ? px(m.pin[0]) : -50);
    $('gps-pin').setAttribute('cy',m.pin ? py(m.pin[1]) : -50);
    $('gps-clear').disabled=!m.pin || !!gpsPending;
    displayPlaces();
  }
  function receiveMap(m,delay) {
    if (!gpsLive) return;
    const ttl=Math.min(m.ttl_ms,1500)-delay;
    const coord=v=>Number.isFinite(v) && Math.abs(v)<=100000;
    const point=p=>Array.isArray(p) && p.length===2 && p.every(coord);
    if (!Number.isSafeInteger(m.revision) || m.revision<=0 || !(ttl>0) || !Number.isFinite(m.heading)
        || !(m.pin===null || point(m.pin)) || !Array.isArray(m.route) || !m.route.every(point)
        || !Array.isArray(m.places) || !m.places.every(p=>p && typeof p.name==='string' && coord(p.x) && coord(p.y))) {
      gpsReset('Waiting for live GPS…'); return;
    }
    const now=performance.now();
    if (!gpsReading) gpsChoice(null,'Tap the map or choose a location.');
    if (chosen && (now>=chosen.until || !!gpsReading.pin!==!!m.pin)) gpsChoice(null,'Select a location again.');
    if (gpsPending) {
      const done=gpsPending.action==='clear' ? !m.pin : m.pin && Math.hypot(m.pin[0]-gpsPending.x,m.pin[1]-gpsPending.y)<50;
      if (done || now>=gpsPending.until) {
        gpsChoice(null,done ? (m.pin ? 'Waypoint visible in game.' : 'Pin cleared.') : 'Check the game map before retrying.');
        gpsPending=null;
      }
    }
    gpsReading=m;
    gpsDeadline=now+ttl;
    clearTimeout(gpsExpiry);
    gpsExpiry=setTimeout(()=>gpsReset('Waiting for live GPS…'),ttl);
    drawMap();
  }
  closeGps();
  gpsOpen.classList.add('hidden');
  gpsOpen.addEventListener('click',ev=>{
    ev?.stopPropagation();
    if (!gpsCapable || gpsLive) return;
    gpsLive=true;
    stopVideo();
    gps.classList.remove('hidden');
    gpsReset('Waiting for live GPS…');
    requestMap();
  });
  $('gps-close').addEventListener('click',()=>{ closeGps(); ensureStream(); });
  $('gps-find').addEventListener('input',displayPlaces);
  gpsMap.addEventListener('click',ev=>{
    const box=gpsMap.getBoundingClientRect();
    const x=(ev.clientX-box.left)/box.width-.5, y=.5-(ev.clientY-box.top)/box.height;
    pickPoint(x*span,y*span,distanceLabel(Math.hypot(x,y)*span)+' from you');
  });
  for (const [id,factor] of [['gps-minus',2],['gps-plus',.5]]) $(id).addEventListener('click',()=>{
    span=Math.min(32000,Math.max(250,span*factor));
    if (chosen) gpsChoice(chosen,$('gps-hint').textContent);
    drawMap();
  });
  $('gps-clear').addEventListener('click',()=>{
    if (gpsReady() && gpsReading.pin && !gpsPending)
      gpsChoice({action:'clear',revision:gpsReading.revision,until:performance.now()+4500},'Clear the current game waypoint?');
  });
  $('gps-cancel').addEventListener('click',()=>gpsChoice(null,'Tap the map or choose a location.'));
  $('gps-set').addEventListener('click',()=>{
    if (!chosen || !gpsReady() || performance.now()>=chosen.until) { gpsChoice(null,'Select a location again.'); return; }
    const {action,revision,x,y}=chosen;
    gpsPending={...chosen,until:performance.now()+3500};
    gpsChoice(null,'Checking the game waypoint…');
    $('gps-clear').disabled=true;
    if (!send({t:'gps',action,revision,x,y})) closeGps();
  });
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
    if (suspended || awaitingStatus || rejected) return false;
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
  // Both relays normalize jpeg-v1. Consume each exact length immediately,
  // including a final static frame with no following boundary.
  function jpegReader(publish) {
    let header = '', jpeg = null, used = 0;
    return bytes => {
      let i = 0;
      while (i < bytes.length) {
        if (!jpeg) {
          header += String.fromCharCode(bytes[i++]);
          if (header === '\r\n') header = '';
          if (header.length > 256) throw Error('Oversized frame header');
          if (!header.endsWith('\r\n\r\n')) continue;
          const match = /^--frame\r\nContent-Type: image\/jpeg\r\nContent-Length: ([0-9]+)\r\n\r\n$/i.exec(header);
          const size = Number(match?.[1]);
          if (!size || size > 4 * 1024 * 1024) throw Error('Invalid frame');
          header = '';
          jpeg = new Uint8Array(size);
          used = 0;
        }
        const count = Math.min(bytes.length - i, jpeg.length - used);
        jpeg.set(bytes.subarray(i, i + count), used);
        used += count;
        i += count;
        if (used === jpeg.length) {
          publish(jpeg);
          jpeg = null;
        }
      }
    };
  }
  const IFV1_HEADER_LEN = 24, IFV1_MAX_PAYLOAD = 2 << 20;
  let avcFallback = false;
  function canUseWebCodecs() {
    try {
      return !avcFallback
        && typeof VideoDecoder === 'function'
        && typeof EncodedVideoChunk === 'function'
        && localStorage.getItem('ifruit_avc') === '1';
    } catch { return false; }
  }
  function parseIfv1Header(u8) {
    if (!u8 || u8.length < IFV1_HEADER_LEN) return null;
    if (u8[0] !== 73 || u8[1] !== 70 || u8[2] !== 86 || u8[3] !== 49) return null;
    const view = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
    const flags = view.getUint16(4, true);
    const codec = u8[6];
    if (codec !== 0 && codec !== 1) return null;
    const routeId = view.getUint32(8, true);
    const lo = view.getUint32(12, true), hi = view.getUint32(16, true);
    const ptsUs = hi * 4294967296 + lo;
    const payloadLen = view.getUint32(20, true);
    if (!payloadLen || payloadLen > IFV1_MAX_PAYLOAD) return null;
    return {flags, codec, keyframe: (flags & 1) !== 0, routeId, ptsUs, payloadLen};
  }
  function ifv1Reader(onPacket) {
    let hdrBuf = new Uint8Array(IFV1_HEADER_LEN), hdrUsed = 0;
    let hdr = null, payload = null, used = 0;
    return bytes => {
      let i = 0;
      while (i < bytes.length) {
        if (!hdr) {
          const take = Math.min(bytes.length - i, IFV1_HEADER_LEN - hdrUsed);
          hdrBuf.set(bytes.subarray(i, i + take), hdrUsed);
          hdrUsed += take;
          i += take;
          if (hdrUsed < IFV1_HEADER_LEN) continue;
          hdr = parseIfv1Header(hdrBuf);
          hdrUsed = 0;
          if (!hdr) throw Error('Invalid IFV1 header');
          payload = new Uint8Array(hdr.payloadLen);
          used = 0;
        }
        const count = Math.min(bytes.length - i, payload.length - used);
        payload.set(bytes.subarray(i, i + count), used);
        used += count;
        i += count;
        if (used === payload.length) {
          const doneHdr = hdr, donePayload = payload;
          hdr = null;
          payload = null;
          onPacket(doneHdr, donePayload);
        }
      }
    };
  }
  async function readVideo(signal, publish) {
    // WebKit rejects multipart fetches. Ask for the same bytes as binary.
    const wantAvc = canUseWebCodecs();
    const headers = {...authHeaders(), Accept:'application/octet-stream'};
    if (wantAvc) headers['X-iFruit-Video'] = 'avc-v1';
    const r = await fetch('/stream', {headers, signal});
    if (signal.aborted || checkRejection(r)) return;
    if (!r.ok) throw Error('Video unavailable');
    const reader = r.body.getReader();
    const framing = r.headers?.get?.('x-ifruit-framing') || '';
    if (wantAvc && framing.toLowerCase() === 'ifv1') {
      let decoder = null, awaitingKey = true, failed = null, canvas = null, ctx = null;
      const closeDec = () => {
        if (decoder) { try { decoder.close(); } catch {} decoder = null; }
      };
      const failAvc = err => {
        avcFallback = true;
        failed = err || Error('WebCodecs error');
        closeDec();
      };
      const ensureDec = () => {
        if (decoder) return decoder;
        decoder = new VideoDecoder({
          output(frame) {
            try {
              if (signal.aborted || failed) return;
              if (typeof document.createElement === 'function') {
                if (!canvas) {
                  canvas = document.createElement('canvas');
                  ctx = canvas.getContext?.('2d') || null;
                }
                if (canvas && ctx) {
                  if (canvas.width !== frame.displayWidth) canvas.width = frame.displayWidth;
                  if (canvas.height !== frame.displayHeight) canvas.height = frame.displayHeight;
                  ctx.drawImage(frame, 0, 0);
                  if (typeof canvas.toBlob === 'function') {
                    canvas.toBlob(blob => {
                      if (blob && !signal.aborted && !failed) {
                        blob.arrayBuffer?.().then(ab => publish(new Uint8Array(ab)), () => {});
                      }
                    }, 'image/jpeg', 0.85);
                  }
                }
              }
            } finally {
              frame.close?.();
            }
          },
          error(err) { failAvc(err); }
        });
        decoder.configure({codec:'avc1.42001E', optimizeForLatency:true});
        return decoder;
      };
      const consume = ifv1Reader((hdr, payload) => {
        if (failed) throw failed;
        if (hdr.codec === 0) {
          awaitingKey = true;
          publish(payload);
          return;
        }
        if (awaitingKey && !hdr.keyframe) return;
        awaitingKey = false;
        try {
          const dec = ensureDec();
          dec.decode(new EncodedVideoChunk({
            type: hdr.keyframe ? 'key' : 'delta',
            timestamp: hdr.ptsUs,
            data: payload
          }));
        } catch (err) {
          failAvc(err);
          throw failed;
        }
      });
      try {
        for (;;) {
          const {done, value} = await reader.read();
          if (done || signal.aborted) return;
          consume(value);
          if (failed) throw failed;
        }
      } finally {
        closeDec();
      }
    }
    const consume = jpegReader(publish);
    for (;;) {
      const {done, value} = await reader.read();
      if (done || signal.aborted) return;
      consume(value);
    }
  }
  function stopVideo() {
    const old = video;
    video = null;
    streamLive = false;
    screen.onload = screen.onerror = null;
    if (old) {
      clearTimeout(old.timer);
      old.controller?.abort();
      screen.removeAttribute('src');
      if (old.url) URL.revokeObjectURL(old.url);
    }
  }
  function ensureStream() {
    if (gpsLive || suspended || rejected || !creds.t || video || retryTimer !== null) return;
    const owner = creds, session = video = {last:performance.now()};
    function lost() {
      if (session !== video) return;
      cancelTouches();
      stopVideo();
      retryTimer = setTimeout(() => {
        retryTimer = null;
        if (owner === creds) ensureStream();
      }, retryDelay);
      retryDelay = Math.min(5000, retryDelay * 2);
      renderStatus();
    }
    // Keep only the latest waiting frame while the browser decodes one.
    function display(bytes) {
      if (session !== video) return;
      if (session.url) { session.next = bytes; return; }
      session.url = URL.createObjectURL(new Blob([bytes], {type:'image/jpeg'}));
      screen.src = session.url;
    }
    screen.onload = () => {
      if (session !== video) return;
      if (session.url) URL.revokeObjectURL(session.url);
      session.url = null;
      session.last = performance.now();
      retryDelay = 350;
      if (!streamLive) {
        streamLive = true;
        renderStatus();
      }
      const next = session.next;
      session.next = null;
      if (next) display(next);
    };
    screen.onerror = lost;
    if (typeof ReadableStream === 'undefined' || typeof AbortController === 'undefined') {
      screen.src = '/stream?' + qs() + '&r=' + Date.now();
      return;
    }
    session.controller = new AbortController();
    // An <img> multipart stream can finish without firing error or load.
    readVideo(session.controller.signal, display).then(lost, lost);
    // During a silent half-open connection only restart if the game is
    // publishing new pictures. A static phone can be silent indefinitely.
    async function checkVideo() {
      const stamp = session.last;
      if (st.phone_visible && !document.hidden && performance.now() - stamp >= 3500) {
        try {
          const r = await fetch('/api/status', {headers:authHeaders(), signal:AbortSignal.timeout?.(3000)});
          if (session !== video || checkRejection(r)) return;
          const sample = r.ok && await r.json();
          if (session !== video) return;
          if (st.phone_visible && sample.phone_visible && stamp === session.last && Number.isFinite(sample.frames)) {
            if (session.probe === stamp && sample.frames > session.frames) return lost();
            session.probe = stamp;
            session.frames = sample.frames;
          }
        } catch {}
      }
      if (session === video) session.timer = setTimeout(checkVideo, 1500);
    }
    session.timer = setTimeout(checkVideo, 3500);
  }
  function disconnect() {
    closeGps();
    gpsStatus(false);
    // Finish a held contact on its original route before retiring the socket.
    cancelTouches();
    clearPillTimer();
    pillStartY = null;
    stopPoll();
    clearTimeout(wsTimer);
    clearTimeout(heartbeat);
    clearTimeout(retryTimer);
    retryTimer = null;
    retryDelay = 350;
    stopVideo();
    if (ws) { ws.onopen = ws.onmessage = ws.onclose = null; ws.close(); ws = null; }
    clearDrive();
    lastFrameCount = liveFps = lastRttMs = null;
    st = {phone_visible:false, camera:false, stream_fps:60, jpeg_quality:62};
  }
  function checkRejection(response) {
    if (response.status !== 401 && response.status !== 403) return false;
    // Keep the saved pairing for the user to manage. Only an acknowledged
    // unpair or an explicit local Forget removes it.
    disconnect();
    closeGallery();
    rejected = true;
    awaitingStatus = false;
    renderStatus();
    setup.classList.remove('hidden');
    if (!unpairing) setupMessage('The PC rejected this pairing. Check the address or scan a new browser code from the PC.');
    return true;
  }
  function changePairing(t, pin) {
    closeGallery();
    disconnect();
    rejected = false;
    renderStatus();
    if (localStorage.getItem('ifruit_t') !== t || localStorage.getItem('ifruit_pin') !== pin)
      localStorage.setItem('ifruit_device_ref', '');
    showDeviceReference(localStorage.getItem('ifruit_device_ref'));
    creds = {t, pin};
    localStorage.setItem('ifruit_t', t);
    localStorage.setItem('ifruit_pin', pin);
    $('setup-msg').textContent = '';
    setup.classList.add('hidden');
    applyPrefs();
    registerSW();
    if (wallpaperName && creds.t) loadWallpaper(wallpaperName);
    connect();
  }
  function updateConfigUI() {
    const f = st.stream_fps || 60, q = st.jpeg_quality || 62;
    btnFps.textContent = `${f} FPS`;
    const ql = QUAL_STEPS.find(x => Math.abs(x[0]-q) < 10) || [q, `Q ${q}`];
    btnQual.textContent = ql[1];
    const parts = [liveFps !== null ? `${liveFps} fps` : `${f} fps`, `Q${q}`];
    if (lastRttMs !== null) parts.push(`${lastRttMs}ms`);
    if (st.third_person_phone) parts.push('3P');
    stats.textContent = parts.join(' · ');
  }
  function updateLiveMetrics(s) {
    if (typeof s.frames !== 'number' || !Number.isFinite(s.frames)) return;
    const now = performance.now();
    if (lastFrameCount !== null && s.frames >= lastFrameCount && now - lastFrameAt >= 500) {
      liveFps = Math.round(((s.frames - lastFrameCount) * 1000) / (now - lastFrameAt));
      lastFrameCount = s.frames;
      lastFrameAt = now;
    } else if (lastFrameCount === null || s.frames < lastFrameCount) {
      lastFrameCount = s.frames;
      lastFrameAt = now;
    }
  }
  function applyStatus(s, deliveryDelay = 0) {
    if (suspended) return;
    awaitingStatus = false;
    gpsStatus(s.interactive_gps===true && !s.phone_visible && !s.stowing && !s.android_tile && !document.hidden);
    updateDrive(s, deliveryDelay);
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
    updateLiveMetrics(s);
    st = s;
    renderStatus();
    updateConfigUI();
  }
  function renderStatus() {
    const vis = !!st.phone_visible && streamLive, cam = !!st.camera;
    const notice = st.native_waiting ? 'Waiting for phone controls…' : 'View only · Use in-game controls';
    if ($('view-only').textContent !== notice) $('view-only').textContent = notice;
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
    if (!(vis && cam)) hideCaptureToast();
    syncWakeLock(vis);
    if (!vis) {
      statusText.disabled = $('standby-messages').disabled = awaitingStatus;
      statusText.textContent = awaitingStatus ? 'Reconnecting…' : st.phone_visible ? 'Reconnecting video…' :
        st.stowing ? 'Putting phone away…' : st.game_hooked ? 'Tap to wake' :
        reading ? 'Waiting for phone controls…' : 'Waiting for the game…';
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
    if (suspended || rejected || pollTimer !== null || !creds.t || ws?.readyState === 1) return;
    const generation = pollGeneration;
    pollTimer = setTimeout(async () => {
      try {
        const t0 = performance.now();
        const r = await fetch('/api/status', {headers:authHeaders(), signal:AbortSignal.timeout?.(5000)});
        if (generation !== pollGeneration || checkRejection(r)) return;
        const data = r.ok ? await r.json() : null;
        if (generation !== pollGeneration) return;
        if (r.ok) lastRttMs = Math.max(0, Math.round(performance.now() - t0));
        if (data) applyStatus(data, performance.now() - t0);
        else if (r.status === 503) applyStatus({phone_visible:false, game_hooked:false, stream_fps:st.stream_fps, jpeg_quality:st.jpeg_quality});
      } catch {}
      if (generation === pollGeneration) {
        pollTimer = null;
        schedulePoll();
      }
    }, 1500);
  }
  function connect(retrying = false) {
    $('btn-unpair').disabled = $('btn-forget').disabled = !creds.t || unpairing;
    if (!creds.t) { setup.classList.remove('hidden'); return; }
    if (!retrying) setup.classList.add('hidden');
    if (suspended || rejected) return;
    ensureStream();
    clearTimeout(heartbeat);
    if (ws) {
      ws.onopen = ws.onmessage = ws.onclose = null;
      ws.close();
    }
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const retry = () => {
      schedulePoll();
      clearTimeout(wsTimer);
      wsTimer = setTimeout(() => connect(true), 1000);
    };
    try { ws = new WebSocket(`${proto}//${location.host}/api/ws?${qs()}`); }
    catch { ws = null; retry(); return; }
    // The game sends changes, not periodic snapshots. A quiet socket
    // deserves a ping before we switch to HTTP and retry the upgrade.
    let opened = false;
    const socket = ws;
    let driveDue = 0, drainingUntil = 0, pongsDue = 0;
    function timedOut() {
      if (ws !== socket) return;
      // Closing a half-open TCP socket can itself take many seconds.
      socket.onopen = socket.onmessage = socket.onclose = null;
      ws = null;
      disconnected();
      socket.close();
    }
    function probe() {
      if (ws !== socket || socket.readyState !== 1) return;
      clearTimeout(heartbeat);
      if (driveDue) {
        // An entire old snapshot can arrive with a fresh event timestamp.
        // Wait for the game's ordered reply before accepting directions.
        clearDrive();
        driveDue = 0;
        drainingUntil = performance.now() + 2000;
      }
      // The JSON protocol has unnumbered replies. An earlier idle ping
      // may still be in flight when a short driving reading expires.
      ++pongsDue;
      heartbeat = setTimeout(timedOut, 2000);
      send({t:'ping'});
    }
    function armHeartbeat() {
      if (drainingUntil) return;
      clearTimeout(heartbeat);
      heartbeat = setTimeout(probe, driveDue ? Math.ceil(driveDue - performance.now()) : 4000);
    }
    ws.onopen = () => { opened = true; stopPoll(); ensureStream(); armHeartbeat(); };
    ws.onmessage = ev => {
      // A busy tab can deliver messages before overdue timers.
      const now = performance.now();
      if (drainingUntil && now >= drainingUntil) { timedOut(); return; }
      const hadPing = pongsDue > 0;
      if (driveDue && now >= driveDue) probe();
      try {
        const msg = JSON.parse(ev.data);
        if (msg.t === 'pong' && hadPing) {
          if (--pongsDue === 0) drainingUntil = 0;
        } else if (msg.t === 'status') {
          if (drainingUntil) delete msg.drive;
          applyStatus(msg, ev.timeStamp > 0 ? Math.max(0, performance.now() - ev.timeStamp) : 0);
          driveDue = reading ? driveDeadline : 0;
        } else if (msg.t === 'gps' && !drainingUntil) {
          receiveMap(msg, ev.timeStamp>0 ? Math.max(0,now-ev.timeStamp) : 0);
        } else if (msg.t === 'error' && msg.command==='gps') {
          if (gpsLive) gpsReset('Waypoint changed. Select again.');
        } else if (msg.t === 'error') declined(msg.error);
      } catch {}
      armHeartbeat();
    };
    ws.onclose = disconnected;
    function disconnected() {
      clearTimeout(heartbeat);
      // A failed upgrade must not discard a fresh HTTP fallback reading.
      gpsStatus(false);
      if (opened) clearDrive();
      if (!httpContact) {
        // The server cancels this socket's contact on disconnect.
        pointerDown = false;
        cancelTouches();
      }
      retry();
    }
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
  $('standby-messages').addEventListener('click', ev => {
    ev.stopPropagation();
    if (!creds.t) { setup.classList.remove('hidden'); return; }
    if (suspended || awaitingStatus || rejected) return;
    if (!send({t:'quick_messages'})) api('/api/quick/messages');
    statusText.textContent = 'Opening Messages…';
  });
  let pillStartY = null, pillLongTimer = null, pillHandled = false;
  function clearPillTimer() { if (pillLongTimer !== null) { clearTimeout(pillLongTimer); pillLongTimer = null; } }
  handle.addEventListener('pointerdown', ev => {
    if (navStyle !== 'pill') return;
    pillStartY = ev.clientY;
    pillHandled = false;
    clearPillTimer();
    pillLongTimer = setTimeout(() => {
      pillLongTimer = null;
      pillHandled = true;
      if (allowed('lock')) sendOrHttp({t:'lock'}, '/api/lock');
    }, 400);
  });
  handle.addEventListener('pointermove', ev => {
    if (navStyle !== 'pill' || pillStartY === null) return;
    if (pillStartY - ev.clientY > 24 && !pillHandled) {
      clearPillTimer();
      pillHandled = true;
      updateConfigUI();
      sheetBg.classList.remove('hidden');
    }
  });
  handle.addEventListener('pointerup', () => {
    if (navStyle !== 'pill') return;
    clearPillTimer();
    const wasHandled = pillHandled;
    pillStartY = null; pillHandled = false;
    if (!wasHandled) press('B');
  });
  handle.addEventListener('pointercancel', () => { clearPillTimer(); pillStartY = null; pillHandled = false; });
  handle.addEventListener('click', () => {
    if (navStyle === 'pill') return;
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
    if (b.dataset.cam === 'take') showCaptureToast();
  }));
  $('toast-save').addEventListener('click', () => { hideCaptureToast(); press('A'); });
  $('toast-retake').addEventListener('click', () => { hideCaptureToast(); press('B'); });
  btnTheme.addEventListener('click', () => {
    theme = theme === 'light' ? 'dark' : 'light';
    localStorage.setItem('ifruit_theme', theme);
    applyPrefs();
  });
  btnNavStyle.addEventListener('click', () => {
    navStyle = navStyle === 'pill' ? 'handle' : 'pill';
    localStorage.setItem('ifruit_nav_style', navStyle);
    applyPrefs();
  });
  async function loadWallpaper(name) {
    if (!validPhotoName(name) || !creds.t || typeof URL === 'undefined' || !URL.createObjectURL) return;
    try {
      const r = await fetch(`/api/gallery/photo?name=${encodeURIComponent(name)}`, {headers:authHeaders()});
      if (!r.ok) return;
      const blob = await r.blob();
      if (wallpaperName !== name || !creds.t) return;
      if (wallUrl) URL.revokeObjectURL?.(wallUrl);
      wallUrl = URL.createObjectURL(blob);
      if (standby.style) standby.style.backgroundImage = `url("${wallUrl}")`;
      standby.classList.add('has-wall');
    } catch {}
  }
  function clearWallpaper() {
    wallpaperName = '';
    localStorage.setItem('ifruit_wallpaper', '');
    if (wallUrl) { URL?.revokeObjectURL?.(wallUrl); wallUrl = ''; }
    if (standby.style) standby.style.backgroundImage = '';
    standby.classList.remove('has-wall');
  }
  function closeLightbox() {
    const selected = galleryPhotos[galleryIndex];
    if (galleryRequest) selected?.img.parentElement?.focus();
    galleryIndex = -1;
    lbSwipeX = null;
    lbLastTap = 0;
    lightbox.classList.add('hidden');
    lbImg.removeAttribute('src');
  }
  function closeGallery() {
    if (!galleryRequest) return;
    galleryRequest.abort();
    galleryRequest = null;
    closeLightbox();
    galleryBg.classList.add('hidden');
    galleryGrid.innerHTML = '';
    for (const item of galleryPhotos) {
      if (item.url) URL.revokeObjectURL(item.url);
    }
    galleryPhotos = [];
  }
  // Each open gallery owns its requests and object URLs. A thumbnail and
  // its viewer share one download, even if the user taps before it arrives.
  function galleryPhoto(item) {
    if (item.pending) return item.pending;
    const {signal} = galleryRequest;
    item.pending = (async () => {
      const r = await fetch(`/api/gallery/photo?name=${encodeURIComponent(item.name)}`, {headers:authHeaders(), signal});
      if (!r.ok) throw Error('Photo unavailable');
      const blob = await r.blob();
      if (signal.aborted) return;
      item.url = URL.createObjectURL(blob);
      item.img.src = item.url;
      return item.url;
    })().catch(() => { item.pending = null; });
    return item.pending;
  }
  function setLbZoom(scale) {
    lbScale = Math.max(1, Math.min(3, scale));
    if (lbImg.style) lbImg.style.transform = lbScale === 1 ? '' : `scale(${lbScale.toFixed(2)})`;
  }
  async function showLightbox(idx) {
    if (!galleryPhotos.length) return;
    galleryIndex = (idx + galleryPhotos.length) % galleryPhotos.length;
    const item = galleryPhotos[galleryIndex];
    lbTitle.textContent = item.name;
    lbImg.removeAttribute('src');
    lbImg.alt = 'Loading photo…';
    $('lb-download').disabled = $('lb-wall').disabled = true;
    setLbZoom(1);
    if (lightbox.classList.contains('hidden')) {
      lightbox.classList.remove('hidden');
      $('lb-close').focus();
    }
    const url = await galleryPhoto(item);
    if (galleryPhotos[galleryIndex] !== item) return;
    if (!url) { lbImg.alt = 'Photo unavailable'; return; }
    lbImg.src = url;
    try {
      await lbImg.decode();
      if (galleryPhotos[galleryIndex] !== item) return;
      lbImg.alt = item.name;
      $('lb-download').disabled = $('lb-wall').disabled = false;
    } catch {
      if (galleryPhotos[galleryIndex] === item) lbImg.alt = 'Photo unavailable';
    }
  }
  async function openGallery() {
    if (!creds.t) { setup.classList.remove('hidden'); return; }
    closeGallery();
    galleryRequest = new AbortController();
    const {signal} = galleryRequest;
    sheetBg.classList.add('hidden');
    galleryBg.classList.remove('hidden');
    $('close-gallery').focus?.();
    galleryMsg.textContent = 'Loading…';
    try {
      const r = await fetch('/api/gallery', {headers:authHeaders(), signal});
      if (signal.aborted) return;
      if (!r.ok) { galleryMsg.textContent = 'Gallery unavailable'; return; }
      const data = await r.json();
      if (signal.aborted) return;
      if (!Array.isArray(data?.photos)) throw Error('Missing photo list');
      galleryPhotos = data.photos.filter(p => validPhotoName(p?.name)).map(p => ({name:p.name}));
      const count = galleryPhotos.length;
      galleryMsg.textContent = count ? `${count} photo${count === 1 ? '' : 's'}` : 'No photos yet';
      if (!document.createElement) return;
      galleryPhotos.forEach((item, idx) => {
        const tile = document.createElement('button');
        tile.className = 'g-tile';
        item.img = document.createElement('img');
        item.img.alt = item.name;
        tile.appendChild(item.img);
        tile.addEventListener('click', () => showLightbox(idx));
        galleryGrid.appendChild(tile);
      });
      // Leave room for status, input and an immediately requested full photo.
      const queue = galleryPhotos.values();
      async function loadTiles() {
        for (const item of queue) {
          if (signal.aborted) return;
          await galleryPhoto(item);
        }
      }
      for (let i = 0; i < Math.min(3, count); ++i) loadTiles();
    } catch {
      if (!signal.aborted) galleryMsg.textContent = 'Could not load gallery';
    }
  }
  $('standby-gallery').addEventListener('click', ev => { ev.stopPropagation(); openGallery(); });
  $('btn-gallery').addEventListener('click', openGallery);
  $('cam-gallery').addEventListener('click', openGallery);
  $('close-gallery').addEventListener('click', closeGallery);
  $('lb-close').addEventListener('click', closeLightbox);
  document.addEventListener('keydown', ev => {
    if (!galleryRequest) return;
    if (ev.key === 'Escape') {
      if (galleryIndex >= 0) closeLightbox();
      else closeGallery();
      ev.preventDefault();
    } else if (galleryIndex >= 0 && (ev.key === 'ArrowRight' || ev.key === 'ArrowLeft')) {
      showLightbox(galleryIndex + (ev.key === 'ArrowRight' ? 1 : -1));
      ev.preventDefault();
    }
  });
  $('lb-prev').addEventListener('click', () => showLightbox(galleryIndex - 1));
  $('lb-next').addEventListener('click', () => showLightbox(galleryIndex + 1));
  $('lb-download').addEventListener('click', () => {
    const item = galleryPhotos[galleryIndex];
    if (!item?.url) return;
    const a = document.createElement('a');
    a.href = item.url;
    a.download = `iFruit_${item.name}.jpg`;
    a.click();
  });
  $('lb-wall').addEventListener('click', () => {
    const item = galleryPhotos[galleryIndex];
    if (!validPhotoName(item?.name)) return;
    wallpaperName = item.name;
    localStorage.setItem('ifruit_wallpaper', wallpaperName);
    loadWallpaper(wallpaperName);
  });
  $('lb-reset-wall').addEventListener('click', clearWallpaper);
  lbImg.addEventListener('pointerdown', ev => {
    const now = performance.now();
    if (now - lbLastTap < 280) { setLbZoom(lbScale > 1 ? 1 : 2); lbLastTap = 0; return; }
    lbLastTap = now;
    lbSwipeX = ev.clientX;
  });
  lbImg.addEventListener('pointerup', ev => {
    if (lbSwipeX === null || lbScale > 1) { lbSwipeX = null; return; }
    const dx = ev.clientX - lbSwipeX;
    lbSwipeX = null;
    if (Math.abs(dx) > 48) showLightbox(galleryIndex + (dx < 0 ? 1 : -1));
  });
  function setupMessage(message) {
    const status = $('setup-msg');
    status.textContent = message;
    status.scrollIntoView?.({block:'nearest'});
  }
  let unpairing = false, pairingAttempt = 0;
  function forgetPairing(message) {
    closeGallery();
    pairingAttempt++;
    // Another tab may have paired with new credentials while this request ran.
    if (localStorage.getItem('ifruit_t') === creds.t && (localStorage.getItem('ifruit_pin') || '') === creds.pin) {
      localStorage.setItem('ifruit_t', '');
      localStorage.setItem('ifruit_pin', '');
      localStorage.setItem('ifruit_device_ref', '');
    }
    showDeviceReference('');
    disconnect();
    awaitingStatus = rejected = false;
    creds = {t:'', pin:''};
    $('btn-unpair').disabled = $('btn-forget').disabled = true;
    $('in-token').value = '';
    $('in-pin').value = '';
    renderStatus();
    setup.classList.remove('hidden');
    setupMessage(message);
  }
  $('btn-forget').addEventListener('click', () => {
    if (!creds.t || unpairing || !window.confirm('Forget this pairing in this browser only? Other devices keep their access.')) return;
    forgetPairing('Forgot this pairing in this browser only.');
  });
  $('btn-unpair').addEventListener('click', async () => {
    if (!creds.t || unpairing || !window.confirm('Unpair all devices from this PC? Every device will need to pair again.')) return;
    unpairing = true;
    pairingAttempt++;
    $('save-pairing').disabled = $('btn-unpair').disabled = $('btn-forget').disabled = true;
    setupMessage('Waiting for the PC to confirm…');
    try {
      const response = await fetch('/api/unpair', {method:'POST', headers:authHeaders(),
        redirect:'error', signal:AbortSignal.timeout?.(6000)});
      const reply = response.status === 200 && await response.json();
      if (reply.ok !== true || reply.unpaired !== true) throw Error();
      forgetPairing('All devices unpaired. Pair again to reconnect.');
    } catch {
      setupMessage('Could not confirm unpairing. Other devices may still have access. Check the game and network, then try again or unpair from the PC.');
    } finally {
      unpairing = false;
      $('save-pairing').disabled = false;
      $('btn-unpair').disabled = $('btn-forget').disabled = !creds.t;
    }
  });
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
    if (unpairing) return;
    const attempt = ++pairingAttempt;
    const t = $('in-token').value.trim(), pin = $('in-pin').value.trim();
    if (!t) return;
    setupMessage('Connecting…');
    const started = performance.now();
    try {
      const r = await fetch('/api/status', {headers:{'Authorization':`Bearer ${t}:${pin}`}});
      if (attempt !== pairingAttempt) return;
      if (r.status === 401 || r.status === 403) { setupMessage('Invalid token or PIN.'); return; }
      if (!r.ok && r.status !== 503) { setupMessage(`HTTP ${r.status}`); return; }
      const next = r.ok ? await r.json() : {phone_visible:false, game_hooked:false};
      if (attempt !== pairingAttempt) return;
      changePairing(t, pin);
      applyStatus(next, performance.now() - started);
    } catch { if (attempt === pairingAttempt) setupMessage('Cannot reach PC relay.'); }
  });
  function suspendPage() {
    if (suspended) return;
    disconnect();
    suspended = true;
    awaitingStatus = !!creds.t && !rejected;
    renderStatus();
  }
  function resumePage() {
    if (!suspended || document.hidden) return;
    suspended = false;
    if (!creds.t) return;
    if (localStorage.getItem('ifruit_t') !== creds.t ||
        (localStorage.getItem('ifruit_pin') || '') !== creds.pin) {
      forgetPairing('Pairing changed in another tab. Reload or enter the current pairing.');
      return;
    }
    if (rejected) return;
    // Status is change-driven. Reopen even a quiet socket for a fresh
    // snapshot, without closing setup or waking the game phone.
    connect(true);
  }
  window.addEventListener('pagehide', suspendPage);
  window.addEventListener('pageshow', resumePage);
  document.addEventListener?.('visibilitychange', () => {
    if (document.hidden) suspendPage();
    else resumePage();
  });
  applyPrefs();
  registerSW();
  if (wallpaperName && creds.t) loadWallpaper(wallpaperName);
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


def _strip_request_header(raw_req, header_name):
    """Remove all occurrences of an HTTP header (case-insensitive) from a raw request head."""
    head, sep, tail = raw_req.partition(b"\r\n\r\n")
    if not sep:
        return raw_req
    lines = head.split(b"\r\n")
    if not lines:
        return raw_req
    target = header_name.lower().encode("ascii") + b":"
    kept = [lines[0]]
    for line in lines[1:]:
        if line.lower().startswith(target):
            continue
        kept.append(line)
    return b"\r\n".join(kept) + sep + tail


def format_mjpeg_response_head(raw_resp, *, binary=False):
    """Strip Transfer-Encoding / Content-Length / Connection and enforce Connection: close."""
    lines = raw_resp.decode("latin-1").split("\r\n")
    status_line = lines[0]
    out_headers = []
    media = "application/octet-stream" if binary else "multipart/x-mixed-replace; boundary=frame"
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
            out_headers.append("Content-Type: " + media)
            continue
        out_headers.append(f"{k.strip()}: {v.strip()}")
    if not saw_content_type:
        out_headers.append("Content-Type: " + media)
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
    binary=False,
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
    if resp_headers.get("x-ifruit-framing", "").strip().lower() == "ifv1":
        # Never feed binary IFV1 packets into the multipart MJPEG parser.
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
    writer.write(format_mjpeg_response_head(raw_resp, binary=binary))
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


def static_asset_response(content_type, body, extra_headers=b""):
    return (
        b"HTTP/1.1 200 OK\r\n"
        + f"Content-Type: {content_type}\r\n".encode("ascii")
        + b"Cache-Control: no-store\r\n"
        + b"X-Content-Type-Options: nosniff\r\n"
        + extra_headers
        + f"Content-Length: {len(body)}\r\nConnection: close\r\n\r\n".encode("ascii")
        + body
    )


def local_static_response(path):
    if path == "/":
        return web_companion_response()
    if path == "/manifest.json":
        return static_asset_response("application/manifest+json; charset=utf-8", PWA_MANIFEST)
    if path == "/sw.js":
        return static_asset_response(
            "application/javascript; charset=utf-8",
            PWA_SW,
            b"Service-Worker-Allowed: /\r\n",
        )
    if path == "/icon.svg":
        return static_asset_response("image/svg+xml; charset=utf-8", PWA_ICON_SVG)
    return None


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

            if method == "GET":
                static_resp = local_static_response(path)
                if static_resp is not None:
                    if on_response_start is not None:
                        on_response_start()
                    writer.write(static_resp)
                    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                    break

            if path == "/stream":
                # Python relay proxies MJPEG; strip X-iFruit-Video so upstream stays on jpeg-v1.
                stream_req = _strip_request_header(raw_req, "X-iFruit-Video")
                for attempt in range(2):
                    reused = upstream is not None and not upstream.is_closing()
                    await ensure_upstream()
                    try:
                        await proxy_mjpeg_latest(
                            source, upstream, reader, writer, client_sock, upstream_sock,
                            stream_req, req_body, on_response_start=on_response_start,
                            retryable=reused and attempt == 0,
                            binary=req_headers.get("accept") == "application/octet-stream",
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
            if len(first_parts) == 3 and first_parts[0] == "GET":
                static_resp = local_static_response(first_parts[1].partition("?")[0])
                if static_resp is not None:
                    mark_response_started()
                    writer.write(static_resp)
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

    ssl_ctx = None
    tls_cert = getattr(args, "tls_cert", None)
    tls_key = getattr(args, "tls_key", None)
    if tls_cert or tls_key:
        if not (tls_cert and tls_key):
            raise ValueError("--tls-cert and --tls-key must be provided together")
        ssl_ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ssl_ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ssl_ctx.load_cert_chain(tls_cert, tls_key)

    async with await asyncio.start_server(
        client,
        args.address,
        args.port,
        backlog=64,
        limit=STREAM_READER_LIMIT,
        reuse_address=True,
        ssl=ssl_ctx,
    ) as server:
        await server.serve_forever()


def format_qr_urls(address, port, token, pin, scheme="http"):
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
    base_url = f"{scheme}://{host_fmt}:{port}"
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
    parser.add_argument("--version", action="version", version="1.2.0")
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
    parser.add_argument("--tls-cert", help="PEM certificate path to enable HTTPS/WSS")
    parser.add_argument("--tls-key", help="PEM private key path to enable HTTPS/WSS")
    cli_args = parser.parse_args()
    if cli_args.show_qr:
        tok, pin = load_qr_credentials(cli_args)
        if tok:
            scheme = "https" if (cli_args.tls_cert and cli_args.tls_key) else "http"
            base_url, web_url, android_url = format_qr_urls(
                cli_args.address, cli_args.port, tok, pin, scheme=scheme
            )
            print(f"Web / Universal Pair URL: {base_url}/")
            print(render_qr_terminal(web_url))
            print(f"Android deep-link: {android_url}")
            if cli_args.qr_android:
                print(render_qr_terminal(android_url))
        else:
            print("Warning: --show-qr requested but no pairing credentials found (pass --config or --token/--pin).")
    asyncio.run(serve(cli_args))
