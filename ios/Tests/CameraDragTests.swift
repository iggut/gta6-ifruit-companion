// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import iFruitCompanion

final class CameraDragTests: XCTestCase {
    func testTravelSurvivesCoalescingAndLift() {
        for hz in [30, 60, 120] {
            var drag = CameraDrag(start: CGPoint(x: 0.25, y: 0.75))
            var x = 0.0, y = 0.0, sent = 0
            for i in 0...hz {
                let t = Double(i) / Double(hz)
                let point = CGPoint(x: 0.25 + t / 2, y: 0.75 - t / 4)
                if let d = drag.move(to: point, now: t, end: i == hz) {
                    x += d.dx
                    y += d.dy
                    sent += 1
                }
            }
            XCTAssertEqual(x, 256, accuracy: 0.001)
            XCTAssertEqual(y, -256, accuracy: 0.001)
            XCTAssertTrue((8...11).contains(sent))
        }
    }

    func testReversalAndImmediateLift() {
        var drag = CameraDrag(start: .zero)
        XCTAssertEqual(drag.move(to: CGPoint(x: 0.5, y: 0), now: 1, end: false)?.dx, 256)
        XCTAssertNil(drag.move(to: CGPoint(x: 0.9, y: 0), now: 1.02, end: false))
        XCTAssertEqual(drag.move(to: .zero, now: 1.03, end: true)?.dx, -256)
    }

    func testTapAndNewGesture() {
        var drag = CameraDrag(start: .zero)
        XCTAssertNil(drag.move(to: .zero, now: 1, end: false))
        XCTAssertNil(drag.move(to: .zero, now: 1.01, end: true))
        drag = CameraDrag(start: CGPoint(x: 0.5, y: 0.25))
        XCTAssertEqual(drag.move(to: CGPoint(x: 0.5, y: 0.5), now: 1.02, end: false)?.dy, 256)
    }
}
