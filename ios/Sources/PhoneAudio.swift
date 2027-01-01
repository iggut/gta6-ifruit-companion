// SPDX-License-Identifier: GPL-3.0-or-later
import AVFoundation
import UIKit

@MainActor final class PhoneAudio {
    private var players: [String: AVAudioPlayer] = [:]
    private var gate = SoundGate()
    func play(_ sound: PhoneSound, active: Bool, standby: Bool, audio: Bool, haptics: Bool) {
        guard gate.accept(sound, active:active, standby:standby) else { return }
        if audio, let url = Bundle.main.url(forResource:sound.cue.file,withExtension:"wav") {
            players[sound.cue.channel]?.stop()
            do {
                try AVAudioSession.sharedInstance().setCategory(.ambient, options:[.mixWithOthers])
                try AVAudioSession.sharedInstance().setActive(true)
                let player = try AVAudioPlayer(contentsOf:url)
                players[sound.cue.channel] = player
                player.play()
            } catch { /* Audio availability never blocks game input. */ }
        }
        guard haptics else { return }
        switch sound.cue {
        case .ring, .message: UINotificationFeedbackGenerator().notificationOccurred(.warning)
        case .pickup: UINotificationFeedbackGenerator().notificationOccurred(.success)
        case .end, .hangup: UIImpactFeedbackGenerator(style:.medium).impactOccurred()
        case .move, .select, .back:
            if sound.confirmed_touch == true { UISelectionFeedbackGenerator().selectionChanged() }
        case .ringback: break
        }
    }
    func startStoryRing(audio: Bool, haptics: Bool) {
        stop()
        if haptics { UINotificationFeedbackGenerator().notificationOccurred(.warning) }
        guard audio, let url = Bundle.main.url(forResource: PhoneSound.Cue.ring.file, withExtension: "wav") else { return }
        do {
            try AVAudioSession.sharedInstance().setCategory(.ambient, options: [.mixWithOthers])
            try AVAudioSession.sharedInstance().setActive(true)
            let ring = try AVAudioPlayer(contentsOf: url)
            ring.numberOfLoops = -1
            players["story"] = ring
            ring.play()
        } catch { /* Keep the visual call controls available. */ }
    }
    func stopStoryRing() { players.removeValue(forKey: "story")?.stop() }

    func stopRing(_ id: Int) {
        if gate.stopRing(id) { players["incoming"]?.stop(); players["incoming"] = nil }
    }
    func stop() { players.values.forEach { $0.stop() }; players.removeAll(); gate.resetPlayback() }
}
