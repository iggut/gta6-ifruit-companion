import XCTest
@testable import iFruitCompanion

final class PhoneEventTests: XCTestCase {
    func prompt(_ phase: PhoneCall.Phase = .ringing, id: Int = 1, revision: UInt32 = 1, ttl: Int = 1200) -> PhoneCall {
        PhoneCall(id:id,revision:revision,phase:phase,name:"Jason",remaining_ms:ttl,elapsed_s:61)
    }
    func testActionsAndWire() throws {
        for (phase,actions) in [(PhoneCall.Phase.ringing,[PhoneCall.Action.answer,.decline]),(.dialing,[.cancel]),(.connected,[.hangup])] {
            let call=prompt(phase)
            XCTAssertEqual(call.actions,actions)
            for action in actions {
                let wire=try XCTUnwrap(call.command(action))
                let obj=try XCTUnwrap(JSONSerialization.jsonObject(with:Data(wire.utf8)) as? [String:Any])
                XCTAssertEqual(obj["call_id"] as? Int,1)
                XCTAssertEqual(obj["revision"] as? Int,1)
                XCTAssertEqual(obj["action"] as? String,action.rawValue)
            }
        }
        XCTAssertNil(prompt(.ringing).command(.hangup))
        XCTAssertNil(prompt(id:0).command(.answer))
        XCTAssertNil(prompt(revision:0).command(.answer))
        XCTAssertNil(prompt(ttl:1801).command(.answer))
        XCTAssertEqual(prompt(.connected).label,"Connected · 01:01")
    }
    func testExpiryWithdrawalAndRevision() {
        var tracker=CallTracker()
        tracker.update(prompt(revision:2),now:10)
        XCTAssertNotNil(tracker.live(now:11))
        XCTAssertNil(tracker.live(now:11.21))
        tracker.update(nil,now:12)
        XCTAssertNil(tracker.current)
        tracker.update(prompt(revision:1),now:13)
        XCTAssertNil(tracker.current)
        tracker.update(prompt(revision:3),now:14)
        XCTAssertEqual(tracker.current?.revision,3)
        tracker.update(prompt(.connected,id:2),now:15)
        XCTAssertEqual(tracker.current?.phase,.connected)
    }
    func testSoundGateAndStop() {
        var gate=SoundGate()
        let ring=PhoneSound(id:1,cue:.ring,confirmed_touch:nil)
        XCTAssertTrue(gate.accept(ring,active:true,standby:true))
        XCTAssertFalse(gate.accept(ring,active:true,standby:true))
        XCTAssertTrue(gate.accept(PhoneSound(id:2,cue:.message,confirmed_touch:nil),active:true,standby:true))
        XCTAssertFalse(gate.stopRing(2))
        XCTAssertTrue(gate.stopRing(1))
        XCTAssertFalse(gate.stopRing(1))
        let move=PhoneSound(id:3,cue:.move,confirmed_touch:true)
        XCTAssertFalse(gate.accept(move,active:true,standby:true))
        XCTAssertFalse(gate.accept(move,active:true,standby:false))
        XCTAssertFalse(gate.accept(PhoneSound(id:4,cue:.ring,confirmed_touch:nil),active:false,standby:true))
        XCTAssertNil(try? JSONDecoder().decode(PhoneSound.self,from:Data("{\"id\":2,\"cue\":\"arbitrary\"}".utf8)))
    }
}
