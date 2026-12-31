package main

import (
	"context"
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/binary"
	"encoding/hex"
	"net"
	"net/http"
	"net/netip"
	"strconv"
	"sync"
	"time"
)

// AVC datagram v1. A fresh pair of directional keys travels only over the
// authenticated HTTPS connection, once per burst. The 12-byte GCM nonce is
// (picture number, fragment index), big endian. No retransmission or wrap.
const (
	packetLimit    = 1200
	fragmentSize   = packetLimit - 12 - 16 - 12 // nonce, tag, sealed timestamp + size
	pictureLimit   = 512 << 10
	datagramHeader = "X-iFruit-Datagram"
)

type packetVideo struct {
	conn     *net.UDPConn
	id       string
	peer     netip.AddrPort
	rx, tx   cipher.AEAD
	assembly pictureAssembly
	needIDR  bool
	delivery *deliveryStats
}

func videoCipher(key []byte) (cipher.AEAD, error) {
	block, err := aes.NewCipher(key)
	if err != nil {
		return nil, err
	}
	return cipher.NewGCM(block)
}

// Called with videoMu held. A late packet must never overwrite a still,
// resurrect an old session, or race a TCP decoder reset.
func (a *androidRelay) closeVideo() {
	if a.udp != nil {
		a.udp.conn.Close()
		a.udp = nil
	}
}

func (a *androidRelay) offerVideo(r *http.Request, id string) string {
	peer, err := netip.ParseAddrPort(r.RemoteAddr)
	if err != nil || a.videoContext == nil || a.videoContext.Err() != nil {
		return ""
	}
	addr, err := net.ResolveUDPAddr("udp4", a.public)
	if err != nil {
		return ""
	}
	key := make([]byte, 64)
	if _, err = rand.Read(key); err != nil {
		return ""
	}
	rx, err := videoCipher(key[:32])
	if err != nil {
		return ""
	}
	tx, err := videoCipher(key[32:])
	if err != nil {
		return ""
	}
	conn, err := net.ListenUDP("udp4", addr)
	if err != nil {
		return ""
	}
	_ = conn.SetReadBuffer(2 << 20)
	v := &packetVideo{conn: conn, id: id, peer: peer, rx: rx, tx: tx, needIDR: true}
	if values := r.Header.Values("X-iFruit-Delivery"); len(values) == 1 && values[0] == "1" {
		v.delivery = new(deliveryStats)
	}
	a.udp = v
	go a.receiveVideo(v)
	return hex.EncodeToString(key)
}

type pictureAssembly struct {
	number, delivered uint64
	stamp             uint64
	picture           []byte
	seen              []bool
	received          int
}

// At most one incomplete picture. Reordering within a picture is fine. The
// first fragment of a newer picture retires any older incomplete picture.
func (p *pictureAssembly) add(number uint64, index uint32, data []byte) ([]byte, bool) {
	if number == 0 || number <= p.delivered || number < p.number || len(data) < 13 {
		return nil, false
	}
	stamp := binary.BigEndian.Uint64(data)
	size := int(binary.BigEndian.Uint32(data[8:]))
	if size <= 0 || size > pictureLimit || stamp == 0 || stamp > 1<<62 {
		return nil, false
	}
	offset := int64(index) * fragmentSize
	if offset >= int64(size) || len(data)-12 != min(fragmentSize, size-int(offset)) {
		return nil, false
	}
	if number != p.number {
		p.number, p.stamp = number, stamp
		p.picture = make([]byte, size)
		p.seen = make([]bool, (size+fragmentSize-1)/fragmentSize)
		p.received = 0
	}
	if stamp != p.stamp || size != len(p.picture) || p.seen[index] {
		return nil, false
	}
	copy(p.picture[offset:], data[12:])
	p.seen[index] = true
	p.received += len(data) - 12
	if p.received != size {
		return nil, false
	}
	gap := number != p.delivered+1
	p.delivered = number
	return p.picture, gap
}

// Feedback uses the independent return key and is sent only once per
// complete picture. Frame zero is a one-time authenticated reachability test.
func (v *packetVideo) reply(n uint64, code int) {
	var packet [54]byte
	binary.BigEndian.PutUint64(packet[:], n)
	var status [26]byte
	binary.BigEndian.PutUint16(status[:], uint16(code))
	payload := status[:2]
	if v.delivery != nil && n != 0 && code == http.StatusNoContent {
		v.delivery.put(status[2:])
		payload = status[:]
	}
	out := v.tx.Seal(packet[:12], packet[:12], payload, nil)
	_, _ = v.conn.WriteToUDPAddrPort(out, v.peer)
}

// One writer owns the decoder and sends authenticated feedback. Keep the
// socket draining while a slow game reply is outstanding. A picture owns
// its backing array once assembly completes.
type videoPicture struct {
	number, stamp uint64
	unit          []byte
	assembled     time.Time
}

// Assume every predicted picture may be a reference. At 30 fps a burst
// spanning the freshness budget can contain four pictures (2 MiB max).
// One further picture may be in flight. Never hold mu across a game call.
type videoInbox struct {
	mu      sync.Mutex
	ready   chan struct{}
	pending [4]videoPicture
	count   int
}

func newVideoInbox() *videoInbox {
	return &videoInbox{ready: make(chan struct{}, 1)}
}

func (q *videoInbox) push(p videoPicture) {
	q.mu.Lock()
	defer q.mu.Unlock()
	if q.count == 0 {
		q.ready <- struct{}{}
	} else if q.count == len(q.pending) || p.number != q.pending[q.count-1].number+1 ||
		p.stamp-q.pending[0].stamp > maxTransitLagMS || hasIDR(p.unit) {
		// A fresh IDR supersedes the entire chain. On loss or overflow,
		// keep just the newest picture so the publisher observes a sequence
		// gap and asks for an IDR before decoding any more predictions.
		clear(q.pending[:q.count])
		q.count = 0
	}
	q.pending[q.count] = p
	q.count++
}

// Exactly one consumer calls pop per ready token. A producer replacing a
// chain after the token was taken leaves that consumer responsible for it.
func (q *videoInbox) pop() videoPicture {
	q.mu.Lock()
	defer q.mu.Unlock()
	p := q.pending[0]
	copy(q.pending[:], q.pending[1:q.count])
	q.count--
	q.pending[q.count] = videoPicture{}
	if q.count > 0 {
		q.ready <- struct{}{}
	}
	return p
}

func (a *androidRelay) publishVideo(v *packetVideo, q *videoInbox, done <-chan struct{}) {
	var previous uint64
	for {
		select {
		case <-done:
			return
		case <-q.ready:
			p := q.pop()
			gap := p.number != previous+1
			previous = p.number
			code := a.deliverVideo(v, p.unit, p.stamp, gap)
			if code == http.StatusNoContent && v.delivery != nil {
				v.delivery.accept(p, time.Now())
			}
			v.reply(p.number, code)
			if code != http.StatusNoContent && code != http.StatusResetContent {
				v.conn.Close()
				return
			}
		}
	}
}

func (a *androidRelay) receiveVideo(v *packetVideo) {
	cancel := context.AfterFunc(a.videoContext, func() { v.conn.Close() })
	defer cancel()
	defer func() {
		a.videoMu.Lock()
		defer a.videoMu.Unlock()
		if a.udp == v {
			a.closeVideo()
		}
	}()
	q := newVideoInbox()
	done := make(chan struct{})
	defer close(done)
	var packet [packetLimit + 1]byte
	probed := false
	_ = v.conn.SetReadDeadline(time.Now().Add(3 * time.Second))
	for {
		n, from, err := v.conn.ReadFromUDPAddrPort(packet[:])
		if err != nil {
			return
		}
		if n < 28 || n > packetLimit || from.Addr() != v.peer.Addr() || (probed && from != v.peer) {
			continue
		}
		seq := binary.BigEndian.Uint64(packet[:])
		frag := binary.BigEndian.Uint32(packet[8:])
		if probed && seq <= v.assembly.delivered {
			continue
		}
		data, err := v.rx.Open(packet[12:12], packet[:12], packet[12:n], nil)
		if err != nil {
			continue
		}
		if !probed {
			if seq != 0 || frag != 0 || len(data) != 0 {
				continue
			}
			probed, v.peer = true, from
			v.reply(0, http.StatusNoContent)
			go a.publishVideo(v, q, done)
			continue
		}
		unit, _ := v.assembly.add(seq, frag, data)
		if unit == nil {
			continue
		}
		_ = v.conn.SetReadDeadline(time.Now().Add(3 * time.Second))
		q.push(videoPicture{seq, v.assembly.stamp, unit, time.Now()})
	}
}

func (a *androidRelay) deliverVideo(v *packetVideo, unit []byte, stamp uint64, gap bool) int {
	a.videoMu.Lock()
	defer a.videoMu.Unlock()
	if a.udp != v {
		return http.StatusConflict
	}
	age := a.videoClock.accept(v.id, strconv.FormatUint(stamp, 10), unit, time.Now())
	if age == endStream {
		return http.StatusConflict
	}
	if age == requestRefresh || ((gap || v.needIDR) && !hasIDR(unit)) {
		v.needIDR = true
		return http.StatusResetContent
	}
	ctx, cancel := context.WithTimeout(a.videoContext, 750*time.Millisecond)
	defer cancel()
	if share := a.share.Load(); share != nil {
		var done func()
		ctx, done = share.upload(ctx)
		defer done()
	}
	resp, err := a.game(ctx, "POST", "/avc", v.id, unit)
	if err != nil {
		return http.StatusServiceUnavailable
	}
	defer resp.Body.Close()
	v.needIDR = resp.StatusCode == http.StatusResetContent
	return resp.StatusCode
}
