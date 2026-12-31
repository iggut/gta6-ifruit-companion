// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class PhoneEdgeSwipeTests: XCTestCase {
    func testReservesOnlyLeftEdge() {
        XCTAssertTrue(PhoneEdgeSwipe.reserves(startX: 0))
        XCTAssertTrue(PhoneEdgeSwipe.reserves(startX: 24))
        XCTAssertFalse(PhoneEdgeSwipe.reserves(startX: 25))
        XCTAssertFalse(PhoneEdgeSwipe.reserves(startX: -1))
    }

    func testBackRequiresDeliberateRightwardSwipe() {
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: 65,dy: 12), .back)
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: 65,dy: 65), .ignore)
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: -65,dy: 0), .ignore)
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: 40,dy: 0), .ignore)
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: 3,dy: 2), .tap)
        XCTAssertEqual(PhoneEdgeSwipe.outcome(dx: 1,dy: 35), .ignore)
    }

    func testRouteAndCameraMustStillMatch() {
        let swipe=PhoneEdgeSwipe(route: 17,camera: false)
        XCTAssertTrue(swipe.matches(route: 17,camera: false))
        XCTAssertFalse(swipe.matches(route: 18,camera: false))
        XCTAssertFalse(swipe.matches(route: 17,camera: true))
        XCTAssertFalse(PhoneEdgeSwipe(route: 0,camera: false).matches(route: 0,camera: false))
    }
}
