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

        // ActivityKit.ActivityAttributes.ContentState requires Codable & Hashable.
        let unique: Set<LiveActivityContentState> = [duringCall, afterCall, afterOffer, idle]
        XCTAssertEqual(unique.count, 4)
    }

    func testCodableRoundTripAndThrottle() throws {
        let state = LiveActivityReducer.reduce(
            call: nil,
            offer: LiveOfferInput(active: true, title: "TRAP Deal", startedAtMs: 0, expiresAtMs: 30_000),
            drive: nil,
            nowMs: 10_000
        )
        let data = try JSONEncoder().encode(state)
        let decoded = try JSONDecoder().decode(LiveActivityContentState.self, from: data)
        XCTAssertEqual(decoded, state)

        var throttle = LiveActivityThrottle()
        let none = LiveActivityReducer.reduce(call: nil, offer: nil, drive: nil, nowMs: 0)
        XCTAssertFalse(throttle.shouldPublish(none, nowMs: 0))

        let d0 = LiveActivityReducer.reduce(
            call: nil, offer: nil,
            drive: LiveDriveInput(active: true, maneuver: "Turn right", etaMeters: 640, totalMeters: 1000, etaSeconds: 60),
            nowMs: 1000
        )
        XCTAssertTrue(throttle.shouldPublish(d0, nowMs: 1000))
        let dSmall = LiveActivityReducer.reduce(
            call: nil, offer: nil,
            drive: LiveDriveInput(active: true, maneuver: "Turn right", etaMeters: 635, totalMeters: 1000, etaSeconds: 60),
            nowMs: 1200
        )
        XCTAssertFalse(throttle.shouldPublish(dSmall, nowMs: 1200))
        let dLater = LiveActivityReducer.reduce(
            call: nil, offer: nil,
            drive: LiveDriveInput(active: true, maneuver: "Turn right", etaMeters: 600, totalMeters: 1000, etaSeconds: 56),
            nowMs: 2100
        )
        XCTAssertTrue(throttle.shouldPublish(dLater, nowMs: 2100))
        let dNewTurn = LiveActivityReducer.reduce(
            call: nil, offer: nil,
            drive: LiveDriveInput(active: true, maneuver: "Turn left", etaMeters: 595, totalMeters: 1000, etaSeconds: 55),
            nowMs: 2200
        )
        XCTAssertTrue(throttle.shouldPublish(dNewTurn, nowMs: 2200))
        XCTAssertTrue(throttle.shouldPublish(none, nowMs: 2300))
        XCTAssertFalse(throttle.shouldPublish(none, nowMs: 3000))
    }
}
