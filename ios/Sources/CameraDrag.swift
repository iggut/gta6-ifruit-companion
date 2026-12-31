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

/// Convert a pinch gesture's relative magnification into discrete zoom commands.
struct CameraZoom {
    private var anchor: Double = 1

    mutating func update(scale: Double) -> String? {
        guard scale.isFinite, scale > 0 else { return nil }
        if scale >= anchor * 1.18 {
            anchor = scale
            return "zoom_in"
        }
        if scale <= anchor / 1.18 {
            anchor = scale
            return "zoom_out"
        }
        return nil
    }

    mutating func reset() {
        anchor = 1
    }
}

struct CameraGuideLine: Equatable {
    let x1, y1, x2, y2: Double
}

/// Local framing guides drawn only over the live viewfinder display.
enum CameraGuide: Int, CaseIterable {
    case none = 0
    case thirds = 1
    case cross = 2
    case golden = 3

    var label: String {
        switch self {
        case .none: return "None"
        case .thirds: return "Rule of thirds"
        case .cross: return "Center cross"
        case .golden: return "Golden ratio"
        }
    }

    var lines: [CameraGuideLine] {
        switch self {
        case .none:
            return []
        case .thirds:
            let a = 1.0 / 3.0, b = 2.0 / 3.0
            return [
                CameraGuideLine(x1: a, y1: 0, x2: a, y2: 1),
                CameraGuideLine(x1: b, y1: 0, x2: b, y2: 1),
                CameraGuideLine(x1: 0, y1: a, x2: 1, y2: a),
                CameraGuideLine(x1: 0, y1: b, x2: 1, y2: b)
            ]
        case .cross:
            return [
                CameraGuideLine(x1: 0.38, y1: 0.5, x2: 0.62, y2: 0.5),
                CameraGuideLine(x1: 0.5, y1: 0.38, x2: 0.5, y2: 0.62)
            ]
        case .golden:
            let b = 1.0 / 1.61803398875, a = 1.0 - b
            return [
                CameraGuideLine(x1: a, y1: 0, x2: a, y2: 1),
                CameraGuideLine(x1: b, y1: 0, x2: b, y2: 1),
                CameraGuideLine(x1: 0, y1: a, x2: 1, y2: a),
                CameraGuideLine(x1: 0, y1: b, x2: 1, y2: b)
            ]
        }
    }
}
