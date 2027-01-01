// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"encoding/binary"
	"testing"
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
