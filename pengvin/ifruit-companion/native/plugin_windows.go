//go:build ifruit_asi && cgo

// SPDX-License-Identifier: GPL-3.0-or-later
package main

import "C"
import (
	"context"
	"os"
	"sync"
	"time"
)

var plugin struct {
	sync.Mutex
	stop context.CancelFunc
	done chan struct{}
}

//export RelayStart
func RelayStart(config *C.char, port C.int) {
	plugin.Lock()
	defer plugin.Unlock()
	if plugin.stop != nil || os.Getenv("IFRUIT_AUTO_RELAY") == "0" {
		return
	}
	path := C.GoString(config)
	ctx, stop := context.WithCancel(context.Background())
	done := make(chan struct{})
	plugin.stop, plugin.done = stop, done
	go func() {
		defer close(done)
		for ctx.Err() == nil {
			err := runRelay(ctx, path, "", int(port), os.Getenv("IFRUIT_ADDRESS"), 8768, 18767)
			if err != nil {
				select {
				case <-ctx.Done():
					return
				case <-time.After(2 * time.Second):
				}
			}
		}
	}()
}

//export RelayStop
func RelayStop() {
	plugin.Lock()
	defer plugin.Unlock()
	if plugin.stop != nil {
		plugin.stop()
		<-plugin.done
		plugin.stop = nil
	}
}
