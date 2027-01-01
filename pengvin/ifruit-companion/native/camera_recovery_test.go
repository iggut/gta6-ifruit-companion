// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

// Reproduce a blocked phone socket while timed pictures keep arriving from the game.
type stalledPhone struct {
	*httptest.ResponseRecorder
	first  chan struct{}
	resume chan struct{}
}

func (w *stalledPhone) Write(p []byte) (int, error) {
	if w.Body.Len() == 0 {
		close(w.first)
		<-w.resume
	}
	return w.ResponseRecorder.Write(p)
}

func TestCameraRecoveryDuringBlockedPhoneWrite(t *testing.T) {
	t.Setenv("IFRUIT_CAMERA_PACING", "1")
	const route = "00000031"
	const offer = "X-iFruit-Camera-Recovery"
	// Time offsets of available pictures during the RM9's 415 ms blocked write.
	offsets := []int{0, 90605, 133916, 175478, 240538, 289084, 342540, 413982}
	phone := &stalledPhone{httptest.NewRecorder(), make(chan struct{}), make(chan struct{})}
	game := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get(offer) != "" {
			t.Error("phone recovery offer forwarded to the game")
		}
		w.Header().Set("X-iFruit-Framing", "jpeg-v1")
		for i, offset := range offsets {
			if i != 0 {
				time.Sleep(time.Duration(offset-offsets[i-1]) * time.Microsecond)
			}
			w.Write(timedPart(1+offset, route))
			w.(http.Flusher).Flush()
			if i == 0 {
				select {
				case <-phone.first:
				case <-time.After(2 * time.Second):
					t.Error("first picture buffered")
					return
				}
			}
		}
	}))
	defer game.Close()
	s := &relay{public: "127.0.0.1:8768"}
	s.connect("tcp4", game.Listener.Addr().String())
	req := httptest.NewRequest(http.MethodGet, "/stream", nil)
	req.Host = s.public
	req.Close = true
	req.Header.Set("Accept", "multipart/x-mixed-replace")
	req.Header.Set("X-iFruit-Camera-Timing", "1")
	req.Header.Set(offer, "1")
	c := &client{secure: true}
	req = req.WithContext(context.WithValue(req.Context(), clientKey{}, c))
	finished := make(chan struct{})
	go func() { s.ServeHTTP(phone, req); close(finished) }()
	// All pictures must reach the stream queue without waiting for the phone.
	deadline := time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		if f := c.flow.Load(); f != nil && f.input.Load() == int64(len(offsets)) {
			break
		}
		time.Sleep(time.Millisecond)
	}
	close(phone.resume)
	<-finished
	data := phone.Body.Bytes()
	last := -1
	for _, offset := range offsets {
		part := timedPart(1+offset, route)
		if bytes.HasPrefix(data, part) {
			if offset-last > 200000 {
				t.Errorf("lost real pictures between %d and %d us", last, offset)
			}
			data = data[len(part):]
			last = offset
		}
	}
	if last != offsets[len(offsets)-1] || len(data) != 0 {
		t.Fatalf("last=%d, %d extra bytes", last, len(data))
	}
}

func TestCameraRecoveryOffer(t *testing.T) {
	request := func() *http.Request {
		r := httptest.NewRequest("GET", "/stream", nil)
		r.Close = true
		r.Header.Set("Accept", "multipart/x-mixed-replace")
		r.Header.Set("X-iFruit-Camera-Timing", "1")
		r.Header.Set(cameraRecoveryHeader, "1")
		return r
	}
	if !wantsCameraRecovery(request()) {
		t.Fatal("timed Android subscription rejected")
	}
	for _, change := range []func(*http.Request){
		func(r *http.Request) { r.Close = false },
		func(r *http.Request) { r.Header.Del(cameraRecoveryHeader) },
		func(r *http.Request) { r.Header.Add(cameraRecoveryHeader, "1") },
		func(r *http.Request) { r.Header.Set(cameraRecoveryHeader, "0") },
		func(r *http.Request) { r.Header.Del("X-iFruit-Camera-Timing") },
		func(r *http.Request) { r.Header.Set("Accept", "application/octet-stream") },
		func(r *http.Request) { r.URL.Path = "/api/status" },
	} {
		req := request()
		change(req)
		if wantsCameraRecovery(req) {
			t.Error("accepted unsupported viewer")
		}
	}
}

func TestCameraRecoveryBounds(t *testing.T) {
	start := time.Now()
	s := videoBody{flow: &cameraFlow{recovery: true}, pending: make(chan picture, 1)}
	frame := func(ms int) picture {
		return picture{timedPart(ms*1000, "00000031"), start.Add(time.Duration(ms) * time.Millisecond)}
	}
	if s.skip(frame(0), start) {
		t.Fatal("first sample delayed")
	}
	s.pending <- frame(600)
	now := start.Add(610 * time.Millisecond)
	if !s.skip(frame(100), now) || s.skip(frame(180), now) || !s.skip(frame(215), now) {
		t.Fatal("replayed expired or dense samples, or lost an eligible one")
	}
	if !s.skip(frame(360), now.Add(80*time.Millisecond)) {
		t.Fatal("another blocked write grew backlog")
	}
	latest := <-s.pending
	if s.skip(latest, now.Add(80*time.Millisecond)) {
		t.Fatal("newest sample lost")
	}
}
func TestCameraRecoveryNeverCrossesRoute(t *testing.T) {
	var batch []byte
	for i := 1; i <= 60; i++ {
		batch = append(batch, timedPart(i*20000, "00000031")...)
	}
	for _, end := range [][]byte{nil, testPart(7), timedPart(1300000, "00000032")} {
		body := startStream(io.NopCloser(bytes.NewReader(append(batch, end...))), true, &cameraFlow{recovery: true})
		<-body.done
		if len(body.pending) > recoveryCapacity {
			t.Fatal("unbounded backlog")
		}
		data, err := io.ReadAll(body)
		body.Close()
		if err != nil || (end != nil && !bytes.Equal(data, end)) || (end == nil && !bytes.HasSuffix(data, timedPart(1200000, "00000031"))) {
			t.Fatalf("route transition leaked or tore pictures (%d bytes, %v)", len(data), err)
		}
	}
}
