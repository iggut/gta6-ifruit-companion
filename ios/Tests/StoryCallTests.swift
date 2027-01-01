// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class StoryCallTests: XCTestCase {
    func testStoryCallDecodesRingingAndConnectedAndBuildsCommands() throws {
        let json = """
        {"id":42,"revision":3,"phase":"ringing","name":"Lucia","icon":"001a3674d21708b0","tone":2,"elapsed_s":0,"remaining_ms":2500,"audio_ready":true,"audio_routed":false,"can_answer":true,"can_decline":true,"can_hangup":false}
        """.data(using: .utf8)!
        let call = try JSONDecoder().decode(StoryCall.self, from: json)
        XCTAssertTrue(call.valid)
        XCTAssertTrue(call.isRinging)
        XCTAssertEqual(call.validIcon, "001a3674d21708b0")
        XCTAssertNotNil(call.command(.answer))
        XCTAssertNotNil(call.command(.decline))
        XCTAssertNil(call.command(.hangup))
        let answer = call.command(.answer)!
        XCTAssertTrue(answer.contains("\"claim_audio\":true"))

        let connJson = """
        {"id":42,"revision":4,"phase":"connected","name":"Lucia","icon":"0000000000000000","tone":2,"elapsed_s":11,"remaining_ms":2500,"audio_ready":true,"audio_routed":true,"audio_owned":true,"can_answer":false,"can_decline":false,"can_hangup":true}
        """.data(using: .utf8)!
        let conn = try JSONDecoder().decode(StoryCall.self, from: connJson)
        XCTAssertTrue(conn.isConnected)
        XCTAssertNil(conn.validIcon)
        XCTAssertNil(conn.command(.answer))
        XCTAssertNotNil(conn.command(.hangup))
    }

    func testStoryCallAudioPacketValidatesBinaryIFCA() {
        var bytes: [UInt8] = [0x49, 0x46, 0x43, 0x41, 7, 0, 0, 0, 99, 0, 1, 0]
        let s0 = Int16(12345)
        let s1 = Int16(-12345)
        bytes += [UInt8(UInt16(bitPattern: s0) & 0xff), UInt8(UInt16(bitPattern: s0) >> 8)]
        bytes += [UInt8(UInt16(bitPattern: s1) & 0xff), UInt8(UInt16(bitPattern: s1) >> 8)]
        let pkt = StoryCallAudioPacket.parse(Data(bytes))
        XCTAssertEqual(pkt?.callID, 7)
        XCTAssertEqual(pkt?.sequence, 99)
        XCTAssertEqual(pkt?.hasSpeech, true)
        XCTAssertEqual(pkt?.samples, [12345, -12345])

        XCTAssertNil(StoryCallAudioPacket.parse(Data("IFPV10000000".utf8)))
        XCTAssertNil(StoryCallAudioPacket.parse(Data([0x49, 0x46, 0x43, 0x41, 1, 0, 0, 0, 0, 0, 0, 0])))
        XCTAssertNil(StoryCallAudioPacket.parse(Data(bytes + [0])))
    }
}

extension StoryCallTests {
    private func call(_ extra: [String: Any] = [:]) throws -> StoryCall {
        let fields: [String: Any] = [
            "id": 42, "revision": 3, "phase": "connected", "name": "Caller",
            "remaining_ms": 3000, "audio_ready": true, "audio_owned": true,
            "audio_routed": true, "can_hangup": true
        ]
        let bytes = try JSONSerialization.data(withJSONObject: ["story_call": fields.merging(extra) { _, new in new }])
        let snapshot = try JSONDecoder().decode(Status.self, from: bytes)
        return try XCTUnwrap(snapshot.story_call)
    }

    func testScopedCommandsRespectActionsOwnershipAndExpiry() throws {
        let remote = try call(["audio_owned": false])
        XCTAssertTrue(remote.onOtherPhone)
        XCTAssertNil(remote.command(.hangup))
        XCTAssertNil(remote.audioCommand(.claim))
        let onPC = try call(["audio_owned": false, "audio_routed": false])
        XCTAssertNotNil(onPC.audioCommand(.claim))
        XCTAssertNil(onPC.audioCommand(.ack))
        let active = try call()
        XCTAssertFalse(active.matches(try call(["id": 21])))
        XCTAssertFalse(active.matches(try call(["revision": 5])))
        XCTAssertFalse(active.matches(try call(["phase": "ringing"])))
        XCTAssertTrue(active.matches(try call(["remaining_ms": 500])))
        let command = try XCTUnwrap(active.audioCommand(.release))
        let wire = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(command.utf8)) as? [String: Any])
        XCTAssertEqual(wire["action"] as? String, "audio_release")
        XCTAssertEqual(wire["call_id"] as? Int, 42)
        XCTAssertNil(try call(["can_hangup": false]).command(.hangup))
        XCTAssertNil(try call(["remaining_ms": 3001]).command(.hangup))
        XCTAssertNil(try call(["remaining_ms": 0]).command(.hangup))
        XCTAssertNil(try call(["phase": "ringing", "can_answer": false]).command(.answer))
        XCTAssertNil(try call(["phase": "ringing", "can_answer": true, "audio_ready": false]).command(.answer))
    }

    func testRejectsInvalidStoryShapesAndAudioHeaders() throws {
        for fields in [["phase": "dialing"], ["id": "42"], ["revision": -1], ["audio_owned": 1]] as [[String: Any]] {
            XCTAssertThrowsError(try call(fields))
        }
        for fields in [["name": " "], ["name": "A\nB"], ["id": 0], ["revision": 0], ["elapsed_s": -2]] as [[String: Any]] {
            XCTAssertFalse(try call(fields).valid)
        }
        var frame = Data([0x49, 0x46, 0x43, 0x41, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2])
        XCTAssertNil(StoryCallAudioPacket.parse(frame))
        frame[4] = 1
        frame[10] = 2
        XCTAssertNil(StoryCallAudioPacket.parse(frame))
        frame[10] = 1
        frame.append(Data(count: 2 * 479))
        XCTAssertEqual(StoryCallAudioPacket.parse(frame)?.samples.count, 480)
        frame.append(Data(count: 2))
        XCTAssertNil(StoryCallAudioPacket.parse(frame))
    }

    func testLeaseRequiresLocalAnswerAndRenderedAudio() throws {
        let active = try call()
        XCTAssertNil(StoryAudioLease(call: active, requested: false, now: 0))
        XCTAssertNil(StoryAudioLease(call: try call(["audio_owned": false]), requested: true, now: 0))
        var lease = try XCTUnwrap(StoryAudioLease(call: active, requested: true, now: 0))
        XCTAssertNil(lease.tick(now: 0.42))
        lease.played(now: 0.43)
        XCTAssertEqual(lease.tick(now: 0.5), .ack)
        XCTAssertNil(lease.tick(now: 0.91))
        XCTAssertEqual(lease.tick(now: 1.5), .release)
        var silent = try XCTUnwrap(StoryAudioLease(call: active, requested: true, now: 100))
        XCTAssertEqual(silent.tick(now: 101.01), .release)
    }

    func testMandatoryCallKeepsRenewingAfterEndTimeout() throws {
        let active = try call()
        var lease = try XCTUnwrap(StoryAudioLease(call: active, requested: true, now: 0))
        let pending = StoryCallRequest(.end, call: active, now: 0)
        XCTAssertNil(pending.timeout(now: 1.99))
        XCTAssertEqual(pending.timeout(now: 2), .end)
        for tick in 1...8 {
            let now = Double(tick) * 0.5
            lease.played(now: now)
            XCTAssertEqual(lease.tick(now: now), .ack)
        }
        XCTAssertNotNil(active.command(.hangup))
        XCTAssertEqual(lease.tick(now: 5.1), .release)
    }

    func testDeclineWaitsThroughEarlyRingAndCanRetry() throws {
        let incoming = try call(["phase": "ringing", "audio_routed": false, "audio_owned": false, "can_decline": true])
        let pending = StoryCallRequest(.end, call: incoming, now: 4)
        XCTAssertNil(pending.timeout(now: 11.99))
        XCTAssertEqual(pending.timeout(now: 12), .end)
        XCTAssertNotNil(incoming.command(.decline))
        let answer = StoryCallRequest(.audio, call: incoming, now: 4)
        XCTAssertEqual(answer.timeout(now: 12), .audio)
    }

    func testAudioRejectsOtherCallsAndDuplicatesAcrossSequenceWrap() throws {
        var lease = try XCTUnwrap(StoryAudioLease(call: call(), requested: true, now: 0))
        func packet(_ id: UInt32, _ sequence: UInt16) -> StoryCallAudioPacket {
            StoryCallAudioPacket(callID: id, sequence: sequence, flags: 0, samples: [0])
        }
        XCTAssertFalse(lease.accepts(packet(99, 1)))
        XCTAssertTrue(lease.accepts(packet(42, .max)))
        XCTAssertFalse(lease.accepts(packet(42, .max)))
        XCTAssertTrue(lease.accepts(packet(42, 0)))
        XCTAssertFalse(lease.accepts(packet(42, .max)))
        XCTAssertTrue(lease.accepts(packet(42, 3)))
    }
}
