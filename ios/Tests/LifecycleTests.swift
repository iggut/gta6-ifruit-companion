// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class LifecycleTests: XCTestCase {
    func testInterruptionWithoutBackgroundReconnectsOnlyOnce() {
        var life = CompanionLifecycle()
        XCTAssertEqual(life.update(active: false, paired: true, connected: false), .none)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .connect)
        XCTAssertEqual(life.update(active: false, paired: true, connected: true), .suspend)
        XCTAssertFalse(life.foreground)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .connect)
        XCTAssertEqual(life.update(active: true, paired: true, connected: true), .none)
    }

    func testSettingsAndPairingDeferReconnection() {
        var life = CompanionLifecycle()
        XCTAssertEqual(life.update(active: true, paired: false, connected: false), .none)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false, settingsOpen: true), .none)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false, busy: true), .none)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .connect)
    }

    func testDisconnectOrPairingRejectionStaysDisconnected() {
        var life = CompanionLifecycle()
        life.disconnect()
        XCTAssertEqual(life.update(active: false, paired: true, connected: false), .none)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .none)
        life.requestConnection()
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .connect)
    }

    private func status(route: UInt32, handoff: Bool = false, protected: Bool = false,
                        ended: Int = 0, viewer: Bool = false) throws -> Status {
        let fields: [String: Any] = [
            "ws": true, "game_hooked": true, "standby_notices": true, "viewer": viewer,
            "phone_visible": true, "stowing": false, "scoped_input": true, "frame_routes": true,
            "route_id": route, "view_only": protected, "call_handoff": handoff, "ended_call_id": ended
        ]
        return try JSONDecoder().decode(Status.self, from: JSONSerialization.data(withJSONObject: fields))
    }

    private func duringCall(route: UInt32 = 10) throws -> CompanionLifecycle {
        var life = CompanionLifecycle()
        let call = PhoneCall(id: 42, revision: 1, phase: .ringing, name: "Test", remaining_ms: 1200, elapsed_s: nil)
        life.handoff.update(try status(route: route, handoff: true, protected: true, viewer: true), prompt: nil, now: 0)
        life.handoff.update(try status(route: route, protected: true), prompt: call, now: 0.1)
        XCTAssertTrue(life.handoff.waiting)
        return life
    }

    func testQuickReconnectRetainsOnlyTheExpectedCallEnd() throws {
        var life = try duringCall()
        XCTAssertEqual(life.update(active: false, paired: true, connected: true), .suspend)
        XCTAssertEqual(life.update(active: true, paired: true, connected: false), .connect)
        life.handoff.update(try status(route: 11, ended: 42), prompt: nil, now: 1)
        XCTAssertFalse(life.handoff.waiting)

        var wrapped = try duringCall(route: .max)
        wrapped.handoff.update(try status(route: 1, ended: 42), prompt: nil, now: 1)
        XCTAssertFalse(wrapped.handoff.waiting)
    }

    func testUncertainEndsRequireExplicitResume() throws {
        let cases: [(UInt32, Int, TimeInterval)] = [(11, 0, 1), (11, 43, 1), (12, 42, 1), (11, 42, 2)]
        for (route, id, now) in cases {
            var life = try duringCall()
            let snapshot = try status(route: route, ended: id)
            life.handoff.update(snapshot, prompt: nil, now: now)
            XCTAssertTrue(life.handoff.waiting)
            XCTAssertTrue(life.handoff.canResume(snapshot))
            XCTAssertFalse(life.handoff.canResume(try status(route: route, protected: true)))
            XCTAssertFalse(life.handoff.canResume(try status(route: route, viewer: true)))
        }
    }

    func testFreshConnectedPromptAfterReconnectReplacesRingingIdentity() throws {
        var life = try duringCall()
        let connected = PhoneCall(id: 43, revision: 2, phase: .connected, name: "Test", remaining_ms: 1200, elapsed_s: 0)
        life.handoff.update(try status(route: 10, protected: true), prompt: connected, now: 3)
        life.handoff.update(try status(route: 10, protected: true), prompt: nil, now: 3.1)
        XCTAssertTrue(life.handoff.waiting)
        life.handoff.update(try status(route: 11, ended: 43), prompt: nil, now: 3.2)
        XCTAssertFalse(life.handoff.waiting)
    }

    func testExplicitDisconnectDropsCallIdentity() throws {
        var life = try duringCall()
        life.disconnect()
        XCTAssertFalse(life.handoff.waiting)
    }
}
