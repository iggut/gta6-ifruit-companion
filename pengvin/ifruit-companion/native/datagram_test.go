package main

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/binary"
	"encoding/hex"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

func fragment(size, i int, stamp uint64) []byte {
	data := make([]byte, 12+min(fragmentSize, size-i*fragmentSize))
	binary.BigEndian.PutUint64(data, stamp)
	binary.BigEndian.PutUint32(data[8:], uint32(size))
	data[12] = byte(i + 1)
	return data
}

func TestPictureBoundsAndReorder(t *testing.T) {
	var p pictureAssembly
	for _, b := range [][]byte{nil, {1}, fragment(1, 0, 0), fragment(pictureLimit+1, 0, 1), fragment(44, 0, 1)[:23]} {
		if picture, _ := p.add(1, 0, b); picture != nil || p.number != 0 {
			t.Fatal("invalid fragment advanced receiver")
		}
	}
	n := fragmentSize + 3
	p.add(1, 1, fragment(n, 1, 1))
	p.add(1, 1, fragment(n, 1, 1))
	p.add(1, ^uint32(0), fragment(n, 0, 1))
	p.add(1, 0, fragment(n, 0, 2))
	if p.received != 3 {
		t.Fatal("conflicting or duplicate fragment counted")
	}
	b, gap := p.add(1, 0, fragment(n, 0, 1))
	if len(b) != n || gap || b[0] != 1 || b[fragmentSize] != 2 {
		t.Fatal("reorder")
	}
	p.add(2, 0, fragment(n, 0, 1))
	if b, gap := p.add(3, 0, fragment(1, 0, 3)); !gap || len(b) != 1 {
		t.Fatal("missing gap")
	}
	if b, _ := p.add(2, 1, fragment(n, 1, 1)); b != nil {
		t.Fatal("old partial delivered")
	}
	if b, _ := p.add(3, 0, fragment(1, 0, 3)); b != nil {
		t.Fatal("duplicate delivered")
	}
}

func TestDatagramSession(t *testing.T) {
	t.Run("legacy", func(t *testing.T) { datagramSession(t, false) })
	t.Run("delivery", func(t *testing.T) { datagramSession(t, true) })
}

func datagramSession(t *testing.T, delivery bool) {
	const id = "12345678901234567890123456789012"
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("X-iFruit-Share") != id {
			t.Error("session lost")
		}
		if r.URL.Path == "/internal/android/avc" {
			b, _ := io.ReadAll(r.Body)
			if !bytes.Equal(b, []byte{0, 0, 1, 0x65}) {
				t.Error("unexpected picture")
			}
		}
		w.WriteHeader(204)
	}))
	defer game.Close()
	s := &relay{creds: credentials{"test", "pin"}}
	s.connect("tcp4", game.Listener.Addr().String())
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	a := &androidRelay{videoContext: ctx, parent: s, public: "127.0.0.1:0"}
	request := func(path string, auth bool) *httptest.ResponseRecorder {
		r := httptest.NewRequest("POST", "/api/share/"+path, nil)
		r.Host = a.public
		r.TLS = &tls.ConnectionState{}
		r.RemoteAddr = "127.0.0.1:5555"
		r.Header.Set("X-iFruit-Share", id)
		if auth {
			r.Header.Set("Authorization", a.bearer())
		}
		r.Header.Set(datagramHeader, "1")
		if delivery {
			r.Header.Set("X-iFruit-Delivery", "1")
		}
		w := httptest.NewRecorder()
		a.ServeHTTP(w, r)
		return w
	}
	if w := request("frame", false); w.Code != 403 || w.Header().Get(datagramHeader) != "" {
		t.Fatal("unpaired offer")
	}
	if w := request("start", true); w.Code != http.StatusNoContent {
		t.Fatal("could not start the share")
	}
	w := request("frame", true)
	secret, err := hex.DecodeString(w.Header().Get(datagramHeader))
	if err != nil || len(secret) != 64 || w.Code != 204 {
		t.Fatal("missing offer")
	}
	tx, _ := videoCipher(secret[:32])
	rx, _ := videoCipher(secret[32:])
	a.videoMu.Lock()
	v := a.udp
	a.videoMu.Unlock()
	c, err := net.DialUDP("udp4", nil, v.conn.LocalAddr().(*net.UDPAddr))
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close()
	c.SetDeadline(time.Now().Add(2 * time.Second))
	send := func(n uint64, unit []byte, code int) {
		nonce := make([]byte, 12)
		binary.BigEndian.PutUint64(nonce, n)
		var body []byte
		if unit != nil {
			body = fragment(len(unit), 0, 123)
			copy(body[12:], unit)
		}
		packet := tx.Seal(nonce, nonce, body, nil)
		corrupted := bytes.Clone(packet)
		corrupted[len(packet)-1] ^= 1
		c.Write(corrupted)
		c.Write(packet)
		c.Write(packet) // Replay cannot trigger another reply.
		var ack [55]byte
		expected := 30
		if delivery && n != 0 && code == 204 {
			expected = 54
		}
		count, err := c.Read(ack[:])
		if err != nil || count != expected || !bytes.Equal(ack[:12], nonce) {
			t.Fatalf("feedback %d: %v", n, err)
		}
		b, err := rx.Open(nil, nonce, ack[12:count], nil)
		if err != nil || int(binary.BigEndian.Uint16(b)) != code {
			t.Fatalf("status for %d", n)
		}
		if expected == 54 {
			want := uint32(0)
			if n == 5 {
				want = 1
			}
			if got := binary.BigEndian.Uint32(b[2:]); got != want {
				t.Fatalf("interval count %d on frame %d, want %d", got, n, want)
			}
		}
	}
	send(0, nil, 204)
	key := []byte{0, 0, 1, 0x65}
	send(1, key, 204)
	send(3, []byte{0, 0, 1, 0x41}, 205)
	send(4, []byte{0, 0, 1, 0x41}, 205)
	send(5, key, 204)
	request("stop", true)
	if a.deliverVideo(v, key, 123, false) != 409 {
		t.Fatal("retired UDP session still active")
	}
}

func TestVideoInboxBoundedChain(t *testing.T) {
	for _, tc := range []struct {
		name            string
		numbers, stamps []uint64
		key             uint64
		want            []uint64
	}{
		{"short burst", []uint64{1, 2, 3, 4}, []uint64{10, 43, 76, 110}, 1, []uint64{1, 2, 3, 4}},
		{"new IDR", []uint64{1, 2, 3, 4}, []uint64{10, 43, 76, 110}, 3, []uint64{3, 4}},
		{"gap", []uint64{1, 2, 4}, []uint64{10, 43, 110}, 1, []uint64{4}},
		{"age overflow", []uint64{1, 2, 3}, []uint64{10, 60, 111}, 1, []uint64{3}},
		{"count overflow", []uint64{1, 2, 3, 4, 5}, []uint64{10, 20, 30, 40, 50}, 1, []uint64{5}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			q := newVideoInbox()
			for i, n := range tc.numbers {
				kind := byte(0x41)
				if n == tc.key {
					kind = 0x65
				}
				q.push(videoPicture{n, tc.stamps[i], []byte{0, 0, 0, 1, kind}, time.Time{}})
			}
			for _, want := range tc.want {
				select {
				case <-q.ready:
				case <-time.After(time.Second):
					t.Fatal("lost wakeup")
				}
				if got := q.pop().number; got != want {
					t.Fatalf("got %d, want %d", got, want)
				}
			}
			select {
			case <-q.ready:
				t.Fatal("stale wakeup")
			default:
			}
		})
	}
}

// Hold the first request while a burst of predicted pictures completes.
// Every link must reach the decoder, then a real loss must still require IDR.
func TestVideoPublisherPreservesDependentBurst(t *testing.T) {
	entered := make(chan struct{})
	resume := make(chan struct{})
	delivered := make(chan byte, 8)
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		delivered <- b[len(b)-1]
		if b[len(b)-1] == 1 {
			close(entered)
			<-resume
		}
		if b[len(b)-1] == 7 {
			w.WriteHeader(http.StatusResetContent)
			return
		}
		w.WriteHeader(204)
	}))
	defer game.Close()
	s := &relay{creds: credentials{"test", "pin"}}
	s.connect("tcp4", game.Listener.Addr().String())
	host := &net.UDPAddr{IP: net.IPv4(127, 0, 0, 1)}
	sender, err := net.ListenUDP("udp4", host)
	if err != nil {
		t.Fatal(err)
	}
	defer sender.Close()
	peer, err := net.ListenUDP("udp4", host)
	if err != nil {
		t.Fatal(err)
	}
	defer peer.Close()
	feedback, err := videoCipher(make([]byte, 32))
	if err != nil {
		t.Fatal(err)
	}
	v := &packetVideo{id: "test", conn: sender, peer: peer.LocalAddr().(*net.UDPAddr).AddrPort(), tx: feedback, needIDR: true}
	a := &androidRelay{parent: s, videoContext: context.Background(), udp: v}
	q := newVideoInbox()
	done := make(chan struct{})
	defer close(done)
	go a.publishVideo(v, q, done)
	picture := func(n, kind byte) videoPicture {
		return videoPicture{uint64(n), uint64(n) * 40, []byte{0, 0, 1, kind, n}, time.Time{}}
	}
	q.push(picture(1, 0x65))
	select {
	case <-entered:
	case <-time.After(2 * time.Second):
		close(resume)
		t.Fatal("game did not receive the first picture")
	}
	q.push(picture(2, 0x41))
	q.push(picture(3, 0x41))
	close(resume)
	peer.SetReadDeadline(time.Now().Add(2 * time.Second))
	expect := func(number uint64, status uint16) {
		t.Helper()
		var buf [31]byte
		n, _, err := peer.ReadFromUDP(buf[:])
		if err != nil || n != 30 || binary.BigEndian.Uint64(buf[:8]) != number {
			t.Fatalf("feedback for picture %d: %v", number, err)
		}
		reply, err := feedback.Open(nil, buf[:12], buf[12:n], nil)
		if err != nil || binary.BigEndian.Uint16(reply) != status {
			t.Fatalf("unexpected feedback for %d", number)
		}
	}
	expect(1, 204)
	expect(2, 204)
	expect(3, 204)
	q.push(picture(5, 0x41))
	expect(5, 205)
	q.push(picture(6, 0x65))
	expect(6, 204)
	if len(delivered) != 4 || <-delivered != 1 || <-delivered != 2 || <-delivered != 3 || <-delivered != 6 {
		t.Fatal("published dependent picture or lost IDR")
	}

	// A refresh requested by the game must also suppress dependent pictures.
	q.push(picture(7, 0x41))
	expect(7, 205)
	q.push(picture(8, 0x41))
	expect(8, 205)
	q.push(picture(9, 0x65))
	expect(9, 204)
	if len(delivered) != 2 || <-delivered != 7 || <-delivered != 9 {
		t.Fatal("ignored decoder refresh request")
	}
}
