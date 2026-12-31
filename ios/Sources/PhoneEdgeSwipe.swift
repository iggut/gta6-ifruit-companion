// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

/// A horizontal system-style return gesture reserved before any game touch is sent.
struct PhoneEdgeSwipe {
    enum Outcome: Equatable { case back, tap, ignore }
    let route: UInt32
    let camera: Bool

    static func reserves(startX: CGFloat) -> Bool {
        startX >= 0 && startX <= 24
    }
    static func outcome(dx: CGFloat, dy: CGFloat) -> Outcome {
        guard dx.isFinite, dy.isFinite else { return .ignore }
        if dx >= 54 && abs(dy) <= dx * 0.65 { return .back }
        if hypot(dx, dy) <= 7 { return .tap }
        return .ignore
    }
    func matches(route: UInt32, camera: Bool) -> Bool {
        self.route != 0 && self.route == route && self.camera == camera
    }
}
