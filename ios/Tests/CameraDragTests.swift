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

    func testCameraZoomStepsAndRejectsInvalidScale() {
        var zoom = CameraZoom()
        for bad in [0.0, -1.0, .nan, .infinity] {
            XCTAssertNil(zoom.update(scale: bad))
        }
        XCTAssertNil(zoom.update(scale: 1.1))
        XCTAssertEqual(zoom.update(scale: 1.2), "zoom_in")
        XCTAssertEqual(zoom.update(scale: 1.45), "zoom_in")
        XCTAssertEqual(zoom.update(scale: 1.0), "zoom_out")
        zoom.reset()
        XCTAssertNil(zoom.update(scale: 1.1))
        XCTAssertEqual(zoom.update(scale: 0.8), "zoom_out")
    }

    func testCameraGuideGeometry() {
        XCTAssertEqual(CameraGuide.allCases.map(\.label),
                       ["None", "Rule of thirds", "Center cross", "Golden ratio"])
        XCTAssertEqual(CameraGuide.allCases.map { $0.lines.count }, [0, 4, 2, 4])
        for guide in CameraGuide.allCases {
            for line in guide.lines {
                XCTAssertTrue((0.0...1.0).contains(line.x1))
                XCTAssertTrue((0.0...1.0).contains(line.y1))
                XCTAssertTrue((0.0...1.0).contains(line.x2))
                XCTAssertTrue((0.0...1.0).contains(line.y2))
            }
        }
        let goldenX = CameraGuide.golden.lines.filter { $0.x1 == $0.x2 }.map(\.x1)
        XCTAssertEqual(goldenX.count, 2)
        XCTAssertEqual(goldenX[0] + goldenX[1], 1.0, accuracy: 0.000001)
    }
}
