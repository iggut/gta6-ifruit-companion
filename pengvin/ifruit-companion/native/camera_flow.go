// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"crypto/tls"
	"log"
	"net"
	"os"
	"sync/atomic"
	"time"
)

// net/http supplies the outer TLS connection in ConnContext. The socket
// belongs to the limited listener underneath it on both HTTPS listeners.
func streamClient(conn net.Conn) *client {
	if secure, ok := conn.(*tls.Conn); ok {
		conn = secure.NetConn()
	}
	c, _ := conn.(*client)
	return c
}

type cameraFlow struct {
	pack            bool
	packed, saved   atomic.Int64
	guard           *cameraGuard
	guarded         atomic.Int64
	decisions       *decisionLog
	pool            *viewerPool
	shared          atomic.Int64
	capture         *captureStream
	trace, adaptive bool
	recovery        bool
	started         time.Time
	lastBlock       atomic.Int64
	// No phone identity, URLs, credentials or picture contents in diagnostics.
	input, replaced, stale, paced, selected atomic.Int64
	bytes, blocked, maxWriteUs              atomic.Int64
	// Only the upstream reader updates the next admission time.
	next time.Time
}

func newCameraFlow() *cameraFlow {
	trace := os.Getenv("IFRUIT_CAMERA_TRACE") == "1"
	adaptive := os.Getenv("IFRUIT_CAMERA_PACING") != "0"
	if !trace && !adaptive {
		return nil
	}
	return &cameraFlow{trace: trace, adaptive: adaptive, started: time.Now()}
}

func (f *cameraFlow) wrote(n int, begin, end time.Time) {
	elapsed := end.Sub(begin)
	if elapsed >= 80*time.Millisecond {
		f.lastBlock.Store(int64(end.Sub(f.started)))
		f.blocked.Add(1)
	}
	if f.trace {
		f.bytes.Add(int64(n))
		us := elapsed.Microseconds()
		if d := f.decisions; d != nil && elapsed >= cameraWindow {
			d.mu.Lock()
			d.writes[d.writeCount%traceWrites] = slowWrite{begin.Sub(f.started).Microseconds(), us, n}
			d.writeCount++
			d.mu.Unlock()
		}
		for old := f.maxWriteUs.Load(); us > old; old = f.maxWriteUs.Load() {
			if f.maxWriteUs.CompareAndSwap(old, us) {
				break
			}
		}
	}
}

// Only secure timing-capable subscriptions can opt into a shared target.
// A diagnostic flow created while pacing is disabled must remain passive.
func (f *cameraFlow) attachBudget(pool *viewerPool, secure bool) {
	if f != nil && f.adaptive && secure && os.Getenv("IFRUIT_CAMERA_SHARE") == "1" {
		f.pool = pool
	}
}

// By default back off only after a stall. Never sleep in the game reader. A new route
// always gets its first frame. Healthy streams retain the short burst path.
func (f *cameraFlow) admit(now time.Time, size int, route, lastRoute string) bool {
	f.input.Add(1)
	block := f.lastBlock.Load()
	rate := f.viewerRate(now, route, block)
	if !f.adaptive || route == "" || block == 0 || now.Sub(f.started)-time.Duration(block) >= 3*time.Second {
		f.next = time.Time{}
		if f.guard != nil && !f.guard.allow(now, size, route, lastRoute) {
			f.paced.Add(1)
			f.guarded.Add(1)
			return false
		}
		return true
	}
	if route == lastRoute && now.Before(f.next) {
		f.paced.Add(1)
		return false
	}
	// Apply the target for three seconds after a slow socket write. Carry
	// at most one source interval of phase across uneven frame arrivals.
	interval := min(100*time.Millisecond, max(33*time.Millisecond, time.Duration(size)*time.Second/rate))
	if route != lastRoute || now.Sub(f.next) >= interval {
		f.next = now
	}
	f.next = f.next.Add(interval)
	return true
}

func (f *cameraFlow) report() {
	if f.trace {
		if f.pack {
			log.Printf("camera pack=zeros-v1 packed=%d saved=%d", f.packed.Load(), f.saved.Load())
		}
		if f.guard != nil {
			log.Printf("camera guard=true guarded=%d", f.guarded.Load())
		}
		if f.pool != nil {
			log.Printf("camera shared=%d", f.shared.Load())
		}
		log.Printf("camera stream ms=%d input=%d replaced=%d stale=%d paced=%d selected=%d socketBytes=%d writes80ms=%d maxWriteUs=%d",
			time.Since(f.started).Milliseconds(), f.input.Load(), f.replaced.Load(), f.stale.Load(), f.paced.Load(),
			f.selected.Load(), f.bytes.Load(), f.blocked.Load(), f.maxWriteUs.Load())
	}
}

// Preserve the existing HTTP limit. Leave TLS browser streams and the
// opt-out path at their prior OS defaults. Reducing this queue alone hurt
// cadence in the paired Wi-Fi tests.
func (f *cameraFlow) limitBuffer(secure bool) bool {
	return !secure || (f != nil && f.adaptive)
}
