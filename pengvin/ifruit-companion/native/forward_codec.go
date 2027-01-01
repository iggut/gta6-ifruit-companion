// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"encoding/binary"
	"errors"
	"strings"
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
