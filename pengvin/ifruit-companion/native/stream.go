// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"bytes"
	"errors"
	"io"
	"strconv"
	"time"
)

// One part can be in flight and one waiting. Continue draining the local
// socket when Wi-Fi slows down, replacing only complete, unsent parts.
type videoBody struct {
	io.ReadCloser
	pending  chan []byte
	done     chan struct{}
	current  []byte
	err      error
	preamble bool
}

func latestStream(body io.ReadCloser) *videoBody {
	s := &videoBody{ReadCloser: body, pending: make(chan []byte, 1), done: make(chan struct{})}
	go func() {
		defer close(s.done)
		defer close(s.pending)
		r := bufio.NewReader(body)
		for {
			part, err := readNativePart(r)
			if err != nil {
				s.err = err
				return
			}
			select {
			case <-s.pending:
			default:
			}
			s.pending <- part
		}
	}()
	return s
}

func (s *videoBody) Read(p []byte) (int, error) {
	if len(s.current) == 0 {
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
			s.current = part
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
