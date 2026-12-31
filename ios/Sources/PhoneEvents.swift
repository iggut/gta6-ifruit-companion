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
    enum Cue: String, Decodable {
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
