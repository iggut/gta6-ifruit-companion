// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bufio"
	"encoding/binary"
	"errors"
	"io"
	"strings"
	"sync"
	"sync/atomic"
	"time"
)

const (
	forwardVideoHeader = "X-iFruit-Video"
	videoModeJPEG      = "jpeg-v1"
	videoModeAVC       = "avc-v1"

	ifv1HeaderLen      = 24
	ifv1MaxPayload     = 2 << 20
	ifv1FlagKeyframe   = 1 << 0
	ifv1FlagAnnexB     = 1 << 1
	ifv1FlagCameraMode = 1 << 2
	ifv1QueueCapacity  = 4
	ifv1IDRCooldown    = 500 * time.Millisecond
)

type ifv1Header struct {
	Flags      uint16
	Codec      uint8 // 0 = JPEG, 1 = H.264
	RouteID    uint32
	PTSUs      uint64
	PayloadLen uint32
}

func (h ifv1Header) IsKeyframe() bool {
	return h.Flags&ifv1FlagKeyframe != 0
}

// NegotiateForwardVideo picks AVC only when both client and upstream opt in.
func NegotiateForwardVideo(acceptHeader, videoHeader string, upstreamSupportsAVC bool) string {
	if !upstreamSupportsAVC {
		return videoModeJPEG
	}
	if strings.TrimSpace(acceptHeader) != "application/octet-stream" {
		return videoModeJPEG
	}
	if strings.EqualFold(strings.TrimSpace(videoHeader), videoModeAVC) {
		return videoModeAVC
	}
	return videoModeJPEG
}

// ParseIFV1Header decodes and validates a 24-byte IFV1 packet header.
func ParseIFV1Header(raw []byte) (ifv1Header, error) {
	var h ifv1Header
	if len(raw) < ifv1HeaderLen {
		return h, errors.New("IFV1 header too short")
	}
	if string(raw[0:4]) != "IFV1" {
		return h, errors.New("invalid IFV1 magic")
	}
	h.Flags = binary.LittleEndian.Uint16(raw[4:6])
	h.Codec = raw[6]
	if h.Codec > 1 {
		return h, errors.New("unsupported IFV1 codec")
	}
	h.RouteID = binary.LittleEndian.Uint32(raw[8:12])
	h.PTSUs = binary.LittleEndian.Uint64(raw[12:20])
	h.PayloadLen = binary.LittleEndian.Uint32(raw[20:24])
	if h.PayloadLen == 0 || h.PayloadLen > ifv1MaxPayload {
		return h, errors.New("IFV1 payload length out of bounds")
	}
	return h, nil
}

// catchupGate prevents forwarding P-frames after a drop until the next keyframe arrives.
type catchupGate struct {
	awaitingKeyframe bool
}

func (g *catchupGate) ResetForDrop() {
	g.awaitingKeyframe = true
}

func (g *catchupGate) ShouldForward(h ifv1Header) bool {
	if h.Codec == 0 || h.IsKeyframe() {
		g.awaitingKeyframe = false
		return true
	}
	return !g.awaitingKeyframe
}

// readIFV1Packet reads a complete 24-byte IFV1 header and exact payload body.
func readIFV1Packet(r *bufio.Reader) (ifv1Header, []byte, error) {
	var hdrBuf [ifv1HeaderLen]byte
	if _, err := io.ReadFull(r, hdrBuf[:]); err != nil {
		return ifv1Header{}, nil, err
	}
	hdr, err := ParseIFV1Header(hdrBuf[:])
	if err != nil {
		return ifv1Header{}, nil, err
	}
	pkt := make([]byte, ifv1HeaderLen+int(hdr.PayloadLen))
	copy(pkt[:ifv1HeaderLen], hdrBuf[:])
	if _, err := io.ReadFull(r, pkt[ifv1HeaderLen:]); err != nil {
		return ifv1Header{}, nil, err
	}
	return hdr, pkt, nil
}

type ifv1Body struct {
	upstream   io.ReadCloser
	pending    chan []byte
	done       chan struct{}
	closeOnce  sync.Once
	current    []byte
	err        error
	lastIDRNan atomic.Int64
	requestIDR func()
}

func startIFV1Stream(body io.ReadCloser, requestIDR func()) *ifv1Body {
	s := &ifv1Body{
		upstream:   body,
		pending:    make(chan []byte, ifv1QueueCapacity),
		done:       make(chan struct{}),
		requestIDR: requestIDR,
	}
	go s.pump()
	return s
}

func (s *ifv1Body) triggerIDR(now time.Time) {
	if s.requestIDR == nil {
		return
	}
	nowNano := now.UnixNano()
	prev := s.lastIDRNan.Load()
	if prev != 0 && nowNano-prev < int64(ifv1IDRCooldown) {
		return
	}
	if s.lastIDRNan.CompareAndSwap(prev, nowNano) {
		go s.requestIDR()
	}
}

func (s *ifv1Body) pump() {
	defer close(s.done)
	defer close(s.pending)
	r := bufio.NewReader(s.upstream)
	var gate catchupGate
	for {
		hdr, pkt, err := readIFV1Packet(r)
		if err != nil {
			s.err = err
			return
		}
		if !gate.ShouldForward(hdr) {
			s.triggerIDR(time.Now())
			continue
		}
		// Keep queue bounded; on congestion drop queued stale packets and
		// require a keyframe (or JPEG) before forwarding subsequent P-frames.
		if len(s.pending) >= cap(s.pending) {
			dropped := false
		drain:
			for {
				select {
				case <-s.pending:
					dropped = true
				default:
					break drain
				}
			}
			if dropped {
				gate.ResetForDrop()
				if !gate.ShouldForward(hdr) {
					s.triggerIDR(time.Now())
					continue
				}
			}
		}
		s.pending <- pkt
	}
}

func (s *ifv1Body) Read(p []byte) (int, error) {
	for len(s.current) == 0 {
		pkt, ok := <-s.pending
		if !ok {
			if s.err != nil {
				return 0, s.err
			}
			return 0, io.EOF
		}
		s.current = pkt
	}
	n := copy(p, s.current)
	s.current = s.current[n:]
	return n, nil
}

func (s *ifv1Body) Close() error {
	var err error
	s.closeOnce.Do(func() {
		err = s.upstream.Close()
		<-s.done
	})
	return err
}
