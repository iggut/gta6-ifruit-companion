// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
#if os(iOS)
import AVFAudio
#endif

/// Authoritative story phone call metadata for both ringing and connected phases.
struct StoryCall: Decodable, Equatable {
    enum Phase: String, Decodable { case ringing, connected }
    enum Action: String { case answer, decline, hangup }

    let id: Int
    let revision: UInt32
    let phase: Phase
    let name: String
    let icon: String?
    let tone: Int?
    let elapsed_s: Int?
    let remaining_ms: Int
    let audio_ready: Bool?
    let audio_routed: Bool?
    let audio_owned: Bool?
    let can_answer: Bool?
    let can_decline: Bool?
    let can_hangup: Bool?

    var valid: Bool {
        (1...Int(Int32.max)).contains(id) && revision > 0 && (1...3000).contains(remaining_ms) &&
        (0..<86400).contains(elapsed_s ?? 0) &&
        !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
        name.utf8.count <= 512 &&
        !name.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) })
    }

    var isRinging: Bool { phase == .ringing }
    var isConnected: Bool { phase == .connected }

    var onOtherPhone: Bool { audio_routed == true && audio_owned != true }

    var validIcon: String? {
        guard let icon, icon.count == 16, icon != "0000000000000000", icon != "54632661c87478b8",
              icon.utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }) else {
            return nil
        }
        return icon
    }

    func matches(_ previous: StoryCall) -> Bool {
        id == previous.id && phase == previous.phase && revision == previous.revision
    }

    func allows(_ action: Action) -> Bool {
        guard valid, !onOtherPhone else { return false }
        switch action {
        case .answer: return isRinging && can_answer == true && audio_ready == true
        case .decline: return isRinging && can_decline == true
        case .hangup: return isConnected && can_hangup == true
        }
    }

    func command(_ action: Action) -> String? {
        guard allows(action) else { return nil }
        var fields: [String: Any] = [
            "t": "story_call",
            "call_id": id,
            "revision": revision,
            "action": action.rawValue,
        ]
        if action == .answer {
            fields["claim_audio"] = true
        }
        guard let data = try? JSONSerialization.data(withJSONObject: fields) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    enum AudioAction: String {
        case claim = "audio_claim", release = "audio_release", ack = "audio_ack"
    }

    func audioCommand(_ action: AudioAction) -> String? {
        guard valid, !onOtherPhone else { return nil }
        switch action {
        case .claim: guard isConnected, audio_ready == true, audio_owned != true else { return nil }
        case .ack: guard isConnected, audio_owned == true else { return nil }
        case .release: break // Also releases a reservation while ringing.
        }
        let fields: [String: Any] = ["t": "story_call", "action": action.rawValue, "call_id": id]
        guard let data = try? JSONSerialization.data(withJSONObject: fields) else { return nil }
        return String(data: data, encoding: .utf8)
    }
}

/// The game can ignore a decline or hangup during required dialogue.
/// An expired end request restores controls without touching the audio lease.
struct StoryCallRequest {
    enum Kind { case audio, end }
    let kind: Kind
    private let deadline: TimeInterval

    init(_ kind: Kind, call: StoryCall, now: TimeInterval) {
        self.kind = kind
        // The host can wait up to seven seconds for a ringing prompt to accept input.
        deadline = now + (call.isRinging ? 8 : 2)
    }

    func timeout(now: TimeInterval) -> Kind? { now >= deadline ? kind : nil }
}

/// A connected snapshot is visible to every companion. Only an explicitly
/// requested local route with server confirmation may consume or renew audio.
struct StoryAudioLease {
    let callID: UInt32
    private var sequence: UInt16?
    private var lastProgress: TimeInterval
    private var lastAck: TimeInterval

    init?(call: StoryCall, requested: Bool, now: TimeInterval) {
        guard requested, call.valid, call.isConnected, call.audio_ready == true,
              call.audio_owned == true, call.audio_routed == true else { return nil }
        callID = UInt32(call.id)
        lastProgress = now
        lastAck = now
    }

    mutating func accepts(_ packet: StoryCallAudioPacket) -> Bool {
        guard packet.callID == callID else { return false }
        if let sequence, !(1...32767).contains(packet.sequence &- sequence) { return false }
        sequence = packet.sequence
        return true
    }

    mutating func played(now: TimeInterval) { lastProgress = now }

    mutating func tick(now: TimeInterval) -> StoryCall.AudioAction? {
        if now - lastProgress >= 1 { return .release }
        guard lastProgress > lastAck, now - lastAck >= 0.35 else { return nil }
        lastAck = now
        return .ack
    }
}

/// Binary 24 kHz mono PCM16 packet (12-byte header including `IFCA` magic).
struct StoryCallAudioPacket: Equatable {
    static let headerLength = 12
    static let maxSamples = 480 // 20 ms per packet
    static let sampleRate: Double = 24_000
    static let flagHasSpeech: UInt16 = 1

    let callID: UInt32
    let sequence: UInt16
    let flags: UInt16
    let samples: [Int16]

    var hasSpeech: Bool { (flags & Self.flagHasSpeech) != 0 }

    static func parse(_ data: Data) -> StoryCallAudioPacket? {
        guard data.count > headerLength, data.count <= headerLength + maxSamples * 2 else { return nil }
        let bytes = [UInt8](data)
        guard bytes[0] == 0x49, bytes[1] == 0x46, bytes[2] == 0x43, bytes[3] == 0x41 else {
            return nil
        }
        let pcmBytes = bytes.count - headerLength
        guard (pcmBytes & 1) == 0 else { return nil }
        let count = pcmBytes / 2

        let callID = UInt32(bytes[4])
            | (UInt32(bytes[5]) << 8)
            | (UInt32(bytes[6]) << 16)
            | (UInt32(bytes[7]) << 24)
        let sequence = UInt16(bytes[8]) | (UInt16(bytes[9]) << 8)
        let flags = UInt16(bytes[10]) | (UInt16(bytes[11]) << 8)
        guard (1...UInt32(Int32.max)).contains(callID), flags & ~flagHasSpeech == 0 else { return nil }
        var samples = [Int16]()
        samples.reserveCapacity(count)
        for i in 0..<count {
            let off = headerLength + i * 2
            let lo = UInt16(bytes[off])
            let hi = UInt16(bytes[off + 1]) << 8
            samples.append(Int16(bitPattern: lo | hi))
        }
        return StoryCallAudioPacket(callID: callID, sequence: sequence, flags: flags, samples: samples)
    }
}

#if os(iOS)
/// One player per claim. Setup, routing and teardown share a queue across
/// calls so a retired engine cannot deactivate its successor's audio session.
final class StoryCallAudioPlayer {
    enum Output: String { case receiver = "Phone earpiece", speaker = "Speakerphone", external = "External audio" }
    enum Event { case ready(Output), route(Output), played, failed }
    private static let queue = DispatchQueue(label: "com.gta6.ifruit.story-call-audio", qos: .userInteractive)
    private let event: @MainActor (Event) -> Void
    private var engine: AVAudioEngine?
    private var player: AVAudioPlayerNode?
    private var format: AVAudioFormat?
    private var inflight = 0
    private var playing = false
    private var observers: [NSObjectProtocol] = []
    private var stopped = false

    init(event: @escaping @MainActor (Event) -> Void) { self.event = event }

    private func emit(_ value: Event) {
        DispatchQueue.main.async { [event] in event(value) }
    }

    func start(speaker: Bool) {
        Self.queue.async {
            guard !self.stopped else { return }
            do {
                let session = AVAudioSession.sharedInstance()
                // Only the player is connected. No microphone tap or recording.
                try session.setCategory(.playAndRecord, mode: .voiceChat, options: [])
                try session.setActive(true)
                try session.overrideOutputAudioPort(speaker ? .speaker : .none)

                let engine = AVAudioEngine()
                let player = AVAudioPlayerNode()
                guard let format = AVAudioFormat(commonFormat: .pcmFormatFloat32,
                        sampleRate: StoryCallAudioPacket.sampleRate, channels: 1, interleaved: false)
                else { self.fail(); return }
                engine.attach(player)
                engine.connect(player, to: engine.mainMixerNode, format: format)
                try engine.start()
                self.engine = engine
                self.player = player
                self.format = format
                self.observeSession()
                guard let output = self.output(), speaker == (output == .speaker) else { self.fail(); return }
                self.emit(.ready(output))
            } catch { self.fail() }
        }
    }

    private func output() -> Output? {
        guard let port = AVAudioSession.sharedInstance().currentRoute.outputs.first else { return nil }
        switch port.portType {
        case .builtInReceiver: return .receiver
        case .builtInSpeaker: return .speaker
        default: return .external
        }
    }

    func setSpeaker(_ speaker: Bool) {
        Self.queue.async {
            guard !self.stopped else { return }
            do {
                try AVAudioSession.sharedInstance().overrideOutputAudioPort(speaker ? .speaker : .none)
                guard let output = self.output(), speaker == (output == .speaker) else { self.fail(); return }
                self.emit(.route(output))
            } catch { self.fail() }
        }
    }

    func enqueue(_ packet: StoryCallAudioPacket) {
        Self.queue.async {
            guard !self.stopped, let player = self.player, let format = self.format else { return }
            guard self.engine?.isRunning == true, !self.playing || player.isPlaying else { self.fail(); return }
            guard self.inflight < 6 else { return } // Keep at most six game packets in flight.
            let frames = AVAudioFrameCount(packet.samples.count)
            guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames),
                  let samples = buffer.floatChannelData?[0] else { self.fail(); return }
            buffer.frameLength = frames
            for (i, sample) in packet.samples.enumerated() { samples[i] = Float(sample) / 32768 }
            self.inflight += 1
            player.scheduleBuffer(buffer, completionCallbackType: .dataPlayedBack) { [weak self] _ in
                Self.queue.async { [weak self] in
                    guard let self, !self.stopped else { return }
                    self.inflight -= 1
                    self.emit(.played)
                }
            }
            // Buffer the first two 20 ms packets to absorb ordinary Wi-Fi jitter.
            if !self.playing && self.inflight >= 2 {
                player.play()
                self.playing = true
            }
        }
    }

    private func observeSession() {
        let center = NotificationCenter.default
        observers.append(center.addObserver(forName: AVAudioSession.interruptionNotification,
                                             object: nil, queue: nil) { [weak self] notification in
            guard let raw = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
                  raw == AVAudioSession.InterruptionType.began.rawValue else { return }
            Self.queue.async { [weak self] in self?.fail() }
        })
        observers.append(center.addObserver(forName: AVAudioSession.routeChangeNotification,
                                             object: nil, queue: nil) { [weak self] notification in
            let raw = notification.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            Self.queue.async { [weak self] in
                guard let self, !self.stopped else { return }
                guard raw != AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue,
                      let output = self.output(), self.engine?.isRunning == true else { self.fail(); return }
                self.emit(.route(output))
            }
        })
    }

    func stop() { Self.queue.async { self.teardown() } }

    private func fail() {
        guard !stopped else { return }
        teardown()
        emit(.failed)
    }

    private func teardown() {
        guard !stopped else { return }
        stopped = true
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
        observers.removeAll()
        player?.stop()
        engine?.stop()
        player = nil
        engine = nil
        format = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
#endif
