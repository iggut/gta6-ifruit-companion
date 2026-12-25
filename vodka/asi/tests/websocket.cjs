// SPDX-License-Identifier: GPL-3.0-or-later
// Credentials arrive over stdin and never appear in the command line.
const headers = JSON.parse(require('node:fs').readFileSync(0, 'utf8'));
const query = new URLSearchParams({t: headers['X-iFruit-Token'], pin: headers['X-iFruit-Pin']});
const socket = new WebSocket('ws://127.0.0.1:8768/api/ws?' + query);
const timer = setTimeout(() => process.exit(1), 5000);
socket.onopen = () => socket.send(JSON.stringify({t: 'config', fps: 24, quality: 73}));
socket.onmessage = event => {
    const s = JSON.parse(event.data);
    if (s.stream_fps === 24 && s.jpeg_quality === 73) {
        clearTimeout(timer);
        socket.close();
        console.log('WebSocket configuration and pushed status passed');
    }
};
