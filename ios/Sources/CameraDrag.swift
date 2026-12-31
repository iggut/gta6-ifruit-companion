// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// Sample at most ten times per second while moving. Measure from the
/// last transmitted point so coalescing never changes the total pan.
struct CameraDrag {
    private var sent: CGPoint
    private var nextSend: TimeInterval = 0

    init(start: CGPoint) { sent = start }

    mutating func move(to point: CGPoint, now: TimeInterval, end: Bool) -> (dx: Double, dy: Double)? {
        guard end || now >= nextSend, point.x != sent.x || point.y != sent.y,
              point.x.isFinite, point.y.isFinite else { return nil }
        let dx = Double(point.x - sent.x) * 512
        let dy = Double(point.y - sent.y) * 1024
        sent = point
        nextSend = now + 0.1
        return (dx, dy)
    }
}
