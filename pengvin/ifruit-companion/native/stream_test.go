// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"fmt"
	"io"
	"testing"
	"time"
)

func testPart(n int) []byte {
	data := fmt.Sprintf("jpeg-%06d", n)
	return []byte(fmt.Sprintf("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: %d\r\n\r\n%s\r\n", len(data), data))
}

func TestSlowViewerGetsNewestCompletePart(t *testing.T) {
	r, w := io.Pipe()
	stream := latestStream(r)
	defer stream.Close()
	defer w.Close()
	go func() { _, _ = w.Write(testPart(1)) }()
	// Start delivering a frame. The next one must not overwrite the part in flight.
	first := make([]byte, 9)
	if _, err := io.ReadFull(stream, first); err != nil {
		t.Fatal(err)
	}
	go func() {
		for i := 2; i <= 120; i++ {
			if _, err := w.Write(testPart(i)); err != nil {
				return
			}
		}
		w.Close()
	}()
	select {
	case <-stream.done:
	case <-time.After(2 * time.Second):
		t.Fatal("a slow receiver blocked capture")
	}
	rest, err := io.ReadAll(stream)
	if err != nil || !bytes.Equal(append(first, rest...), append(testPart(1), testPart(120)...)) {
		t.Fatal("torn or queued old frames", err, len(rest))
	}
}

func TestStreamCloseCancelsIdleRead(t *testing.T) {
	r, w := io.Pipe()
	defer w.Close()
	stream := latestStream(r)
	stream.Close()
	select {
	case <-stream.done:
	case <-time.After(time.Second):
		t.Fatal("idle read leaked")
	}
}

func TestStreamRejectsTruncatedOrOversizePart(t *testing.T) {
	for _, bad := range [][]byte{testPart(1)[:60], bytes.Replace(testPart(1), []byte("11\r\n"), []byte("99999999\r\n"), 1)} {
		s := latestStream(io.NopCloser(bytes.NewReader(bad)))
		if b, err := io.ReadAll(s); err == nil || len(b) > 0 {
			t.Fatal("forwarded invalid frame", err, len(b))
		}
		s.Close()
	}
}
