// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"bytes"
	"image/jpeg"
	"io"
	"net/http"
	"strconv"
	"sync"
)

const (
	maxMapBytes = 2 << 20
	maxMapSide  = 2048
)

// A single approved still lives only in this relay. Never expose it on the
// browser listener or forward it to the game. Published bytes are immutable.
type gpsMap struct {
	mu   sync.Mutex
	data []byte
}

// Called only by the loopback setup listener after its usual origin checks.
func (s *relay) updateGPSMap(w http.ResponseWriter, r *http.Request) {
	m := &s.gps
	// Limit decode memory to one upload, including simultaneous setup tabs.
	m.mu.Lock()
	defer m.mu.Unlock()
	if r.URL.Path == "/gps-map/clear" {
		m.data = nil
		w.WriteHeader(http.StatusNoContent)
		return
	}
	if r.Header.Get("Content-Type") != "image/jpeg" {
		http.Error(w, "expected a JPEG", http.StatusUnsupportedMediaType)
		return
	}
	if r.ContentLength > maxMapBytes || len(r.TransferEncoding) != 0 {
		http.Error(w, "invalid image size", http.StatusRequestEntityTooLarge)
		return
	}
	raw, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxMapBytes))
	if err != nil || int64(len(raw)) != r.ContentLength {
		http.Error(w, "incomplete image", http.StatusBadRequest)
		return
	}
	cfg, err := jpeg.DecodeConfig(bytes.NewReader(raw))
	if err != nil || cfg.Width < 1 || cfg.Width > maxMapSide || cfg.Width != cfg.Height {
		http.Error(w, "invalid square JPEG", http.StatusBadRequest)
		return
	}
	// Re-encode pixels only. Discard all original metadata and trailing bytes.
	img, err := jpeg.Decode(bytes.NewReader(raw))
	if err != nil {
		http.Error(w, "invalid image", http.StatusBadRequest)
		return
	}
	var out bytes.Buffer
	// A detailed image can grow when re-encoded. Keep the pixel geometry
	// unchanged for alignment and lower JPEG quality only as needed.
	for _, quality := range []int{90, 75, 50} {
		out.Reset()
		if jpeg.Encode(&out, img, &jpeg.Options{Quality: quality}) != nil {
			http.Error(w, "could not encode image", http.StatusBadRequest)
			return
		}
		if out.Len() <= maxMapBytes {
			break
		}
	}
	if out.Len() > maxMapBytes {
		http.Error(w, "image too large", http.StatusRequestEntityTooLarge)
		return
	}
	if !s.pairingCurrent() {
		http.Error(w, "pairing changed", http.StatusServiceUnavailable)
		return
	}
	m.data = bytes.Clone(out.Bytes())
	w.WriteHeader(http.StatusNoContent)
}

// Only the authenticated Android TLS handler can download a map. Recheck
// the game pairing here because this route never visits the game process.
func (s *relay) sendGPSMap(w http.ResponseWriter, r *http.Request) {
	s.gps.mu.Lock()
	data := s.gps.data
	s.gps.mu.Unlock()
	if r.Context().Err() != nil || !s.pairingCurrent() {
		w.WriteHeader(http.StatusForbidden)
		return
	}
	if len(data) == 0 {
		w.WriteHeader(http.StatusNotFound)
		return
	}
	w.Header().Set("Content-Type", "image/jpeg")
	w.Header().Set("Content-Length", strconv.Itoa(len(data)))
	w.Write(data)
}
