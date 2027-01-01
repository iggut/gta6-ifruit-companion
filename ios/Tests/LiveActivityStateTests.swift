// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class LiveActivityStateTests: XCTestCase {
    func testPriorityPreemptionAndExpiryFallback() {
        let drive = LiveDriveInput(active: true, maneuver: "Turn left", etaMeters: 450, totalMeters: 900, etaSeconds: 65)
        let offer = LiveOfferInput(active: true, title: "TRAP Deal With Long Name Here", startedAtMs: 0, expiresAtMs: 40_000)
        let call = LiveCallInput(active: true, caller: "Harbor Dispatch", phase: "ringing",
                                 canAnswer: true, canDecline: true, canHangup: false)

        let duringCall = LiveActivityReducer.reduce(call: call, offer: offer, drive: drive, nowMs: 20_000)
        XCTAssertEqual(duringCall.kind, .call)
        XCTAssertEqual(duringCall.actionIDs, ["answer", "decline"])

        let afterCall = LiveActivityReducer.reduce(call: nil, offer: offer, drive: drive, nowMs: 20_000)
        XCTAssertEqual(afterCall.kind, .offer)
        XCTAssertEqual(afterCall.progressFraction, 0.5, accuracy: 0.01)
        XCTAssertLessThanOrEqual(afterCall.chipText.count, LiveActivityReducer.maxChipChars)

        let afterOffer = LiveActivityReducer.reduce(call: nil, offer: offer, drive: drive, nowMs: 45_000)
        XCTAssertEqual(afterOffer.kind, .drive)
        XCTAssertEqual(afterOffer.chipText, "450m")

        let idle = LiveActivityReducer.reduce(call: nil, offer: nil, drive: nil, nowMs: 45_000)
        XCTAssertEqual(idle.kind, .none)
        XCTAssertTrue(idle.actionIDs.isEmpty)
    }
}
