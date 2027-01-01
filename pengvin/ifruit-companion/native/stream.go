// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"errors"
	"io"
	"net/http"
	"strconv"
	"time"
)

// Normally only one complete part may wait behind the one in flight.
// A recording-capable viewer can also accept a short burst of timestamped
// camera pictures. Never wait to assemble a burst or block the local reader.
type picture struct {
	part []byte
	at   time.Time
}

const cameraWindow = 32 * time.Millisecond
const maxBurst = 8

// The Android reader hands every timed picture to the recording queue before
// replacing the preview. A brief blocked socket write must not erase the entire
// interval. Limit the backlog to 16 small parts and skip dense samples on drain.
const (
	cameraRecoveryHeader = "X-iFruit-Camera-Recovery"
	recoveryCapacity     = 16
	recoveryWindow       = 500 * time.Millisecond
	recoverySpacing      = 85 * time.Millisecond
)

type recoveryKey struct{}

func wantsCameraRecovery(r *http.Request) bool {
	return r.Method == "GET" && r.URL.Path == "/stream" && r.Close &&
		r.ProtoMajor == 1 && r.ProtoMinor == 1 &&
		r.Header.Get("Accept") == "multipart/x-mixed-replace" &&
		r.Header.Get("X-iFruit-Camera-Timing") == "1" &&
		len(r.Header.Values(cameraRecoveryHeader)) == 1 && r.Header.Get(cameraRecoveryHeader) == "1"
}

// Return the eight-byte route tag only for a small, timed camera picture.
// The bridge uses a fixed native part header and a decimal length.
func cameraRoute(part []byte) string {
	if len(part) > 96<<10 {
		return ""
	}
	_, jpeg, ok := bytes.Cut(part, []byte("\r\n\r\n"))
	if !ok || len(jpeg) < 46 || !bytes.HasPrefix(jpeg, []byte("\xff\xd8\xff\xef\x00\x10IFRT1:")) ||
		!bytes.HasPrefix(jpeg[20:], []byte("\xff\xef\x00\x14IFTS1:")) || jpeg[42] != 0xff {
		return ""
	}
	return string(jpeg[12:20])
}

type videoBody struct {
	flow *cameraFlow
	io.ReadCloser
	pending  chan picture
	done     chan struct{}
	current  []byte
	err      error
	preamble bool
	// Owned exclusively by Read. Do not turn sustained congestion into
	// a permanently delayed viewfinder.
	lastSent   time.Time
	lastSample time.Time
	catchingUp bool
}

func latestStream(body io.ReadCloser, camera bool) *videoBody {
	return startStream(body, camera, nil)
}

func startStream(body io.ReadCloser, camera bool, flow *cameraFlow) *videoBody {
	capacity := 1
	if camera {
		capacity = maxBurst
		if flow != nil && flow.recovery {
			capacity = recoveryCapacity
		}
	}
	s := &videoBody{flow: flow, ReadCloser: body, pending: make(chan picture, capacity), done: make(chan struct{})}
	go func() {
		defer close(s.done)
		if flow != nil && flow.pool != nil {
			defer flow.leavePool()
		}
		defer close(s.pending)
		r := bufio.NewReader(body)
		var lastRoute string
		var last time.Time
		for {
			part, err := readNativePart(r)
			if err != nil {
				s.err = err
				return
			}
			route := ""
			if camera {
				route = cameraRoute(part)
			}
			now := time.Now()
			if flow != nil && flow.capture != nil {
				flow.capture.observe(part, route)
			}
			if flow != nil && !flow.admit(now, len(part), route, lastRoute) {
				flow.decision(part, "paced", now)
				continue
			}
			keep := 0
			if route != "" && route == lastRoute && (capacity == recoveryCapacity || now.Sub(last) < cameraWindow) {
				keep = capacity - 1
			}
			// Only this goroutine writes. A concurrent reader can only free space.
		discard:
			for len(s.pending) > keep {
				select {
				case removed := <-s.pending:
					if flow != nil {
						flow.replaced.Add(1)
						flow.decision(removed.part, "replaced", removed.at)
					}
				default:
					break discard
				}
			}
			s.pending <- picture{part, now}
			lastRoute, last = route, now
		}
	}()
	return s
}

// Keep the newest part unconditionally. During a brief stall, send a sparse
// selection of the original, timestamped JPEGs in order. If a recovery write
// itself stalls, go straight back to live video.
func (s *videoBody) skip(part picture, now time.Time) bool {
	age := now.Sub(part.at)
	queued := len(s.pending) != 0
	if s.flow == nil || !s.flow.recovery {
		return queued && age >= cameraWindow
	}
	if queued && age >= cameraWindow {
		if age > recoveryWindow || (s.catchingUp && now.Sub(s.lastSent) >= cameraWindow) ||
			part.at.Sub(s.lastSample) < recoverySpacing {
			return true
		}
	}
	s.lastSent, s.lastSample = now, part.at
	s.catchingUp = queued && age >= cameraWindow
	return false
}

func (s *videoBody) Read(p []byte) (int, error) {
	for len(s.current) == 0 {
		// Android times out silent sockets after 3.5 s. Keep the same
		// subscription through loading so a disconnect cannot cancel wake.
		// Empty MIME preamble lines are legal before the first boundary.
		// Never mask a stall once video has started.
		var pulse <-chan time.Time
		if s.preamble {
			pulse = time.After(time.Second)
		}
		select {
		case part, ok := <-s.pending:
			if !ok {
				return 0, s.err
			}
			s.preamble = false
			if s.skip(part, time.Now()) {
				if s.flow != nil {
					s.flow.stale.Add(1)
					s.flow.decision(part.part, "stale", part.at)
				}
				continue
			}
			if s.flow != nil {
				s.flow.selected.Add(1)
				s.flow.decision(part.part, "selected", part.at)
			}
			s.current = part.part
			if f := s.flow; f != nil && f.pack {
				s.current = packCamera(part.part)
				if f.trace && len(s.current) < len(part.part) {
					f.packed.Add(1)
					f.saved.Add(int64(len(part.part) - len(s.current)))
				}
			}
		case <-pulse:
			s.current = []byte("\r\n")
		}
	}
	n := copy(p, s.current)
	s.current = s.current[n:]
	return n, nil
}

// Only used with the native bridge's explicitly advertised framing.
// Read the exact byte count. A multipart reader waiting for the next
// boundary would stall on a static phone screen.
func readNativePart(r *bufio.Reader) ([]byte, error) {
	const prefix = "--frame\r\nContent-Type: image/jpeg\r\nContent-Length: "
	const crlf = "\r\n"
	head, err := r.Peek(len(prefix))
	if err != nil {
		if len(head) != 0 && err == io.EOF {
			err = io.ErrUnexpectedEOF
		}
		return nil, err
	}
	if string(head) != prefix {
		return nil, errors.New("invalid frame header")
	}
	r.Discard(len(prefix))
	line, err := r.ReadSlice('\n')
	if err != nil || !bytes.HasSuffix(line, []byte("\r\n")) {
		return nil, io.ErrUnexpectedEOF
	}
	n, err := strconv.Atoi(string(line[:len(line)-2]))
	if err != nil || n < 1 || n > 4<<20 {
		return nil, errors.New("invalid frame length")
	}
	part := make([]byte, 0, len(prefix)+len(line)+2+n+2)
	part = append(part, prefix...)
	part = append(part, line...)
	start := len(part)
	part = part[:cap(part)]
	if _, err = io.ReadFull(r, part[start:]); err != nil {
		return nil, io.ErrUnexpectedEOF
	}
	if string(part[start:start+2]) != crlf || string(part[len(part)-2:]) != crlf {
		return nil, errors.New("invalid frame delimiter")
	}
	return part, nil
}
