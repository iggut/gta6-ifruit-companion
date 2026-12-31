// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

struct PhoneCall: Decodable, Equatable {
    enum Phase: String, Decodable { case ringing, dialing, connected }
    enum Action: String { case answer, decline, cancel, hangup }
    let id: Int
    let revision: UInt32
    let phase: Phase
    let name: String
    let remaining_ms: Int
    let elapsed_s: Int?
    var valid: Bool {
        (1...Int(Int32.max)).contains(id) && revision > 0 &&
        (1...1800).contains(remaining_ms) && !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
        name.utf8.count <= 512 && !name.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) })
    }
    var actions: [Action] {
        switch phase { case .ringing: return [.answer, .decline]; case .dialing: return [.cancel]; case .connected: return [.hangup] }
    }
    var label: String {
        switch phase {
        case .ringing: return "Incoming call"
        case .dialing: return "Calling…"
        case .connected:
            guard let s = elapsed_s, (0..<86400).contains(s) else { return "Connected" }
            return String(format: "Connected · %02d:%02d", s/60, s%60)
        }
    }
    func command(_ action: Action) -> String? {
        guard valid, actions.contains(action) else { return nil }
        let fields: [String: Any] = ["t":"phone_call","call_id":id,"revision":revision,"action":action.rawValue]
        guard let data = try? JSONSerialization.data(withJSONObject:fields) else { return nil }
        return String(data:data,encoding:.utf8)
    }
}
struct CallTracker {
    private(set) var current: PhoneCall?
    private(set) var expires: TimeInterval = 0
    private var latest: PhoneCall?
    mutating func update(_ next: PhoneCall?, now: TimeInterval) {
        guard let next, next.valid else { clear(); return }
        if let latest, latest.id == next.id,
           (next.revision < latest.revision || next.phase != latest.phase || next.name != latest.name) { clear(); return }
        latest = next; current = next; expires = now + Double(next.remaining_ms)/1000
    }
    mutating func clear() { current = nil; expires = 0 }
    func live(now: TimeInterval) -> PhoneCall? { now < expires ? current : nil }
}
struct PhoneSound: Decodable {
    enum Cue: String, Decodable, CaseIterable {
        case move, select, back, ringback, pickup, hangup, ring, end, message
        var file: String { self == .hangup ? "phone_end" : "phone_" + rawValue }
        var channel: String {
            switch self {
            case .move,.select,.back: return "navigation"
            case .ringback,.pickup,.hangup: return "outgoing"
            case .ring,.end: return "incoming"
            case .message: return "message"
            }
        }
        var alert: Bool { channel == "incoming" || channel == "message" }
    }
    let id: Int
    let cue: Cue
    let confirmed_touch: Bool?
    var valid: Bool { (1...Int(Int32.max)).contains(id) }
}
struct SoundGate {
    private var recent: [Int] = []
    private(set) var ringing: Int?
    mutating func accept(_ sound: PhoneSound, active: Bool, standby: Bool) -> Bool {
        guard sound.valid, !recent.contains(sound.id) else { return false }
        recent.append(sound.id); if recent.count > 32 { recent.removeFirst() }
        guard active, !standby || sound.cue.alert else { return false }
        if sound.cue.channel == "incoming" { ringing = sound.cue == .ring ? sound.id : nil }
        return true
    }
    mutating func stopRing(_ id: Int) -> Bool {
        guard ringing == id else { return false }; ringing = nil; return true
    }
    mutating func resetPlayback() { ringing = nil }
}

// A scene interruption closes the transport, but must not undo an explicit
// disconnect or silently retry a rejected pairing.
struct CompanionLifecycle {
    enum Action { case none, suspend, connect }
    private(set) var foreground = false
    private var reconnect = true
    var handoff = CallHandoff()

    mutating func update(active: Bool, paired: Bool, connected: Bool,
                         settingsOpen: Bool = false, busy: Bool = false) -> Action {
        foreground = active
        guard active else { return connected ? .suspend : .none }
        return reconnect && paired && !connected && !settingsOpen && !busy ? .connect : .none
    }

    mutating func requestConnection() { reconnect = true }
    mutating func disconnect() {
        reconnect = false
        handoff = CallHandoff()
    }
}

// Keep only the short-lived return marker across transport interruptions.
// A new socket must supply its own prompt before any call action is possible.
struct CallHandoff {
    private(set) var waiting = false
    private var target: (id: Int, route: UInt32, expires: TimeInterval)?

    func canResume(_ s: Status) -> Bool {
        waiting && s.ws == true && s.game_hooked == true && s.viewer == false && s.phone_visible != nil &&
        s.view_only == false && s.stowing == false && s.call_handoff != true &&
        s.scoped_input == true && s.frame_routes == true && s.route > 0
    }

    mutating func update(_ s: Status, prompt: PhoneCall?, now: TimeInterval) {
        if s.call_handoff == true {
            waiting = true
            target = nil
            return
        }
        guard waiting else { return }
        if let prompt, prompt.valid, s.view_only == true, s.phone_visible == true, s.route > 0 {
            target = (prompt.id, s.route, now + Double(prompt.remaining_ms) / 1000)
            return
        }
        // The prompt can disappear one tick before the protected route closes.
        if s.view_only == true, s.route == target?.route { return }
        if let expected = target, now < expected.expires, prompt == nil,
           canResume(s), s.phone_visible == true, s.standby_notices == true,
           s.camera != true, s.menu_touch != true, s.managed_app != true, s.ended_call_id == expected.id,
           s.route == (expected.route == UInt32.max ? 1 : expected.route + 1) {
            waiting = false
        }
        target = nil
    }
}
