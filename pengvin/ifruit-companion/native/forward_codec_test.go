// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"encoding/binary"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"sync/atomic"
	"testing"
	"time"
)

func buildTestIFV1Header(flags uint16, codec uint8, route uint32, pts uint64, length uint32) []byte {
	b := make([]byte, ifv1HeaderLen)
	copy(b[0:4], "IFV1")
	binary.LittleEndian.PutUint16(b[4:6], flags)
	b[6] = codec
	binary.LittleEndian.PutUint32(b[8:12], route)
	binary.LittleEndian.PutUint64(b[12:20], pts)
	binary.LittleEndian.PutUint32(b[20:24], length)
	return b
}

func TestNegotiateForwardVideo(t *testing.T) {
	if got := NegotiateForwardVideo("application/octet-stream", "avc-v1", true); got != videoModeAVC {
		t.Fatalf("expected avc-v1, got %s", got)
	}
	if got := NegotiateForwardVideo("application/octet-stream", "avc-v1", false); got != videoModeJPEG {
		t.Fatalf("expected fallback jpeg-v1, got %s", got)
	}
	if got := NegotiateForwardVideo("multipart/x-mixed-replace", "avc-v1", true); got != videoModeJPEG {
		t.Fatalf("expected fallback jpeg-v1 without octet-stream, got %s", got)
	}
	if got := NegotiateForwardVideo("application/octet-stream", "", true); got != videoModeJPEG {
		t.Fatalf("expected default jpeg-v1, got %s", got)
	}
}

func TestParseIFV1AndCatchupGate(t *testing.T) {
	raw := buildTestIFV1Header(ifv1FlagKeyframe|ifv1FlagAnnexB, 1, 42, 123456, 8192)
	hdr, err := ParseIFV1Header(raw)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if !hdr.IsKeyframe() || hdr.Codec != 1 || hdr.RouteID != 42 || hdr.PTSUs != 123456 || hdr.PayloadLen != 8192 {
		t.Fatalf("unexpected header: %+v", hdr)
	}
	if _, err := ParseIFV1Header(buildTestIFV1Header(0, 9, 1, 1, 10)); err == nil {
		t.Fatal("expected unsupported codec rejection")
	}
	if _, err := ParseIFV1Header(buildTestIFV1Header(0, 1, 1, 1, 0)); err == nil {
		t.Fatal("expected zero payload rejection")
	}

	var gate catchupGate
	pframe := ifv1Header{Codec: 1, Flags: ifv1FlagAnnexB}
	iframe := ifv1Header{Codec: 1, Flags: ifv1FlagAnnexB | ifv1FlagKeyframe}
	if !gate.ShouldForward(pframe) {
		t.Fatal("expected initial pass-through")
	}
	gate.ResetForDrop()
	if gate.ShouldForward(pframe) {
		t.Fatal("expected P-frame drop while awaiting keyframe")
	}
	if !gate.ShouldForward(iframe) {
		t.Fatal("expected keyframe to clear catchup gate")
	}
	if !gate.ShouldForward(pframe) {
		t.Fatal("expected P-frames to resume after keyframe")
	}
}

func makeIFV1Packet(flags uint16, codec uint8, route uint32, pts uint64, payload []byte) []byte {
	hdr := buildTestIFV1Header(flags, codec, route, pts, uint32(len(payload)))
	return append(hdr, payload...)
}

func TestReadIFV1PacketAndErrors(t *testing.T) {
	payload := []byte{0, 0, 0, 1, 0x65, 0x88, 0x42}
	pkt := makeIFV1Packet(ifv1FlagKeyframe|ifv1FlagAnnexB, 1, 9, 777, payload)
	hdr, got, err := readIFV1Packet(bufio.NewReader(bytes.NewReader(pkt)))
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if !hdr.IsKeyframe() || hdr.RouteID != 9 || !bytes.Equal(got, pkt) {
		t.Fatalf("unexpected packet: hdr=%+v len=%d", hdr, len(got))
	}
	// Truncated payload
	if _, _, err := readIFV1Packet(bufio.NewReader(bytes.NewReader(pkt[:len(pkt)-2]))); err == nil {
		t.Fatal("expected truncated payload error")
	}
	// Bad magic
	bad := append([]byte(nil), pkt...)
	bad[0] = 'X'
	if _, _, err := readIFV1Packet(bufio.NewReader(bytes.NewReader(bad))); err == nil {
		t.Fatal("expected bad magic error")
	}
}

func TestIFV1StreamCatchupDropAndIDRRateLimit(t *testing.T) {
	pr, pw := io.Pipe()
	var idrCalls atomic.Int32
	s := startIFV1Stream(pr, func() { idrCalls.Add(1) })
	defer s.Close()

	// Fill queue (cap 4) plus push 2 more P-frames without reading to force drop + gate reset.
	for i := 0; i < ifv1QueueCapacity+2; i++ {
		p := makeIFV1Packet(ifv1FlagAnnexB, 1, 1, uint64(i), []byte{0, 0, 0, 1, 0x41, byte(i)})
		if _, err := pw.Write(p); err != nil {
			t.Fatalf("write pframe %d: %v", i, err)
		}
	}
	// Give pump time to process congestion and rate-limited IDR calls.
	deadline := time.Now().Add(500 * time.Millisecond)
	for idrCalls.Load() == 0 && time.Now().Before(deadline) {
		time.Sleep(5 * time.Millisecond)
	}
	if got := idrCalls.Load(); got != 1 {
		t.Fatalf("expected exactly 1 rate-limited IDR call, got %d", got)
	}

	// Send another P-frame (should be dropped) followed by an IDR (should pass).
	pDrop := makeIFV1Packet(ifv1FlagAnnexB, 1, 1, 99, []byte{0, 0, 0, 1, 0x41, 0x99})
	if _, err := pw.Write(pDrop); err != nil {
		t.Fatalf("write gated pframe: %v", err)
	}
	idr := makeIFV1Packet(ifv1FlagKeyframe|ifv1FlagAnnexB, 1, 1, 100, []byte{0, 0, 0, 1, 0x65, 0xAA})
	if _, err := pw.Write(idr); err != nil {
		t.Fatalf("write idr: %v", err)
	}
	_ = pw.Close()

	hdr, got, err := readIFV1Packet(bufio.NewReader(s))
	if err != nil {
		t.Fatalf("read resumed IDR: %v", err)
	}
	if !hdr.IsKeyframe() || hdr.PTSUs != 100 || !bytes.Equal(got, idr) {
		t.Fatalf("expected resumed IDR pts=100, got hdr=%+v", hdr)
	}
	if err := s.Close(); err != nil {
		t.Fatalf("close error: %v", err)
	}
}

func TestProxyForwardsIFV1OnlyOnAllowlistedOptIn(t *testing.T) {
	var seenVideo atomic.Value
	var seenIDR atomic.Int32
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/api/resync" && r.URL.Query().Get("idr") == "1" {
			seenIDR.Add(1)
			w.WriteHeader(http.StatusOK)
			return
		}
		if r.URL.Path == "/stream" {
			seenVideo.Store(r.Header.Get(forwardVideoHeader))
			if r.Header.Get(forwardVideoHeader) == videoModeAVC {
				w.Header().Set("Content-Type", "application/octet-stream")
				w.Header().Set("X-iFruit-Framing", "ifv1")
				w.Header().Set(forwardVideoHeader, videoModeAVC)
				w.WriteHeader(http.StatusOK)
				_, _ = w.Write(makeIFV1Packet(ifv1FlagKeyframe|ifv1FlagAnnexB, 1, 3, 123, []byte{0, 0, 0, 1, 0x65, 1}))
				return
			}
			w.Header().Set("Content-Type", "multipart/x-mixed-replace; boundary=frame")
			w.Header().Set("X-iFruit-Framing", "jpeg-v1")
			w.WriteHeader(http.StatusOK)
			return
		}
		http.NotFound(w, r)
	}))
	defer upstream.Close()

	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	r := &relay{public: ln.Addr().String()}
	r.connect("tcp", upstream.Listener.Addr().String())
	srv := httptest.NewServer(r.proxy)
	defer srv.Close()

	// Non-allowlisted header should be stripped.
	req, _ := http.NewRequest("GET", srv.URL+"/stream", nil)
	req.Header.Set("Accept", "multipart/x-mixed-replace")
	req.Header.Set(forwardVideoHeader, "avc-v1")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = resp.Body.Close()
	if got, _ := seenVideo.Load().(string); got != "" {
		t.Fatalf("expected X-iFruit-Video stripped without octet-stream Accept, got %q", got)
	}
	if resp.Header.Get("X-iFruit-Framing") != "jpeg-v1" {
		t.Fatalf("expected jpeg-v1 fallback, got %q", resp.Header.Get("X-iFruit-Framing"))
	}

	// Explicit opt-in should forward avc-v1 and stream IFV1 packet intact.
	req2, _ := http.NewRequest("GET", srv.URL+"/stream", nil)
	req2.Header.Set("Accept", "application/octet-stream")
	req2.Header.Set(forwardVideoHeader, "AVC-V1")
	resp2, err := http.DefaultClient.Do(req2)
	if err != nil {
		t.Fatal(err)
	}
	defer resp2.Body.Close()
	if resp2.Header.Get("X-iFruit-Framing") != "ifv1" {
		t.Fatalf("expected ifv1 framing, got %q", resp2.Header.Get("X-iFruit-Framing"))
	}
	hdr, _, err := readIFV1Packet(bufio.NewReader(resp2.Body))
	if err != nil || !hdr.IsKeyframe() || hdr.RouteID != 3 {
		t.Fatalf("unexpected IFV1 response: hdr=%+v err=%v", hdr, err)
	}
	if got, _ := seenVideo.Load().(string); got != videoModeAVC {
		t.Fatalf("expected normalized avc-v1 upstream, got %q", got)
	}
}
