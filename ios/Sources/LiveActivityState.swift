// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

public enum LiveActivityKind: String, Codable, Equatable, Hashable, Sendable {
    case none
    case call
    case offer
    case drive
}

public struct LiveActivityContentState: Codable, Equatable, Hashable, Sendable {
    public let kind: LiveActivityKind
    public let title: String
    public let subtitle: String
    public let chipText: String
    public let progressFraction: Double
    public let countdownEndMs: Int64?
    public let etaMeters: Int?
    public let actionIDs: [String]
}

public struct LiveCallInput: Equatable, Sendable {
    public let active: Bool
    public let caller: String
    public let phase: String
    public let canAnswer: Bool
    public let canDecline: Bool
    public let canHangup: Bool

    public init(active: Bool, caller: String, phase: String,
                canAnswer: Bool, canDecline: Bool, canHangup: Bool) {
        self.active = active
        self.caller = caller
        self.phase = phase
        self.canAnswer = canAnswer
        self.canDecline = canDecline
        self.canHangup = canHangup
    }
}

public struct LiveOfferInput: Equatable, Sendable {
    public let active: Bool
    public let title: String
    public let startedAtMs: Int64
    public let expiresAtMs: Int64

    public init(active: Bool, title: String, startedAtMs: Int64, expiresAtMs: Int64) {
        self.active = active
        self.title = title
        self.startedAtMs = startedAtMs
        self.expiresAtMs = expiresAtMs
    }
}

public struct LiveDriveInput: Equatable, Sendable {
    public let active: Bool
    public let maneuver: String
    public let etaMeters: Int
    public let totalMeters: Int
    public let etaSeconds: Int

    public init(active: Bool, maneuver: String, etaMeters: Int, totalMeters: Int, etaSeconds: Int) {
        self.active = active
        self.maneuver = maneuver
        self.etaMeters = etaMeters
        self.totalMeters = totalMeters
        self.etaSeconds = etaSeconds
    }
}

public enum LiveActivityReducer {
    public static let maxChipChars = 24
    public static let maxTitleChars = 40
    public static let maxSubtitleChars = 80

    private static func truncate(_ raw: String, limit: Int) -> String {
        let cleaned = raw.unicodeScalars.map { $0.properties.generalCategory == .control ? " " : String($0) }
            .joined()
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard cleaned.count > limit else { return cleaned }
        let prefix = cleaned.prefix(max(0, limit - 1))
        return String(prefix).trimmingCharacters(in: .whitespaces) + "…"
    }

    private static func clamp01(_ value: Double) -> Double {
        guard value.isFinite else { return 0 }
        return min(1, max(0, value))
    }

    private static func formatMeters(_ meters: Int) -> String {
        guard meters >= 1000 else { return "\(meters)m" }
        let km = meters / 1000
        let tenths = (meters % 1000) / 100
        return tenths == 0 ? "\(km)km" : "\(km).\(tenths)km"
    }

    public static func reduce(call: LiveCallInput?, offer: LiveOfferInput?,
                              drive: LiveDriveInput?, nowMs: Int64) -> LiveActivityContentState {
        if let call = call, call.active {
            let title = truncate(call.caller.isEmpty ? "iFruit call" : call.caller, limit: maxTitleChars)
            let isConnected = call.phase == "connected"
            let actions: [String]
            if isConnected {
                actions = call.canHangup ? ["hangup"] : []
            } else {
                actions = (call.canAnswer && call.canDecline) ? ["answer", "decline"] : []
            }
            return LiveActivityContentState(
                kind: .call,
                title: title,
                subtitle: isConnected ? "Connected" : "Incoming call",
                chipText: truncate(isConnected ? "In call" : "Call: \(title)", limit: maxChipChars),
                progressFraction: 0,
                countdownEndMs: nil,
                etaMeters: nil,
                actionIDs: actions
            )
        }
        if let offer = offer, offer.active, offer.expiresAtMs > nowMs {
            let total = Double(max(1, offer.expiresAtMs - offer.startedAtMs))
            let progress = clamp01(Double(nowMs - offer.startedAtMs) / total)
            let leftSec = max(1, (offer.expiresAtMs - nowMs + 999) / 1000)
            let title = truncate(offer.title.isEmpty ? "Timed offer" : offer.title, limit: maxTitleChars)
            return LiveActivityContentState(
                kind: .offer,
                title: title,
                subtitle: truncate("\(leftSec)s left", limit: maxSubtitleChars),
                chipText: truncate("\(leftSec)s · \(title)", limit: maxChipChars),
                progressFraction: progress,
                countdownEndMs: offer.expiresAtMs,
                etaMeters: nil,
                actionIDs: ["accept", "later"]
            )
        }
        if let drive = drive, drive.active, drive.etaMeters >= 0 {
            let progress = drive.totalMeters > 0
                ? clamp01(1.0 - Double(drive.etaMeters) / Double(drive.totalMeters))
                : 0
            let dist = formatMeters(drive.etaMeters)
            let etaPart = drive.etaSeconds > 0 ? " · \(max(1, drive.etaSeconds / 60)) min" : ""
            return LiveActivityContentState(
                kind: .drive,
                title: truncate(drive.maneuver.isEmpty ? "Follow route" : drive.maneuver, limit: maxTitleChars),
                subtitle: truncate(dist + etaPart, limit: maxSubtitleChars),
                chipText: truncate(dist, limit: maxChipChars),
                progressFraction: progress,
                countdownEndMs: nil,
                etaMeters: drive.etaMeters,
                actionIDs: ["open_gps", "clear_pin"]
            )
        }
        return LiveActivityContentState(
            kind: .none, title: "", subtitle: "", chipText: "",
            progressFraction: 0, countdownEndMs: nil, etaMeters: nil, actionIDs: []
        )
    }
}

public struct LiveActivityThrottle: Sendable {
    private var last: LiveActivityContentState?
    private var lastPublishMs: Int64 = 0
    private var lastDriveMeters: Int = -1

    public init() {}

    public mutating func reset() {
        last = nil
        lastPublishMs = 0
        lastDriveMeters = -1
    }

    public mutating func shouldPublish(_ next: LiveActivityContentState, nowMs: Int64) -> Bool {
        guard let prev = last else {
            if next.kind == .none {
                last = next
                lastPublishMs = nowMs
                return false
            }
            return record(next, nowMs: nowMs)
        }
        if next.kind != prev.kind {
            return record(next, nowMs: nowMs)
        }
        switch next.kind {
        case .none:
            return false
        case .call:
            if next.title != prev.title || next.subtitle != prev.subtitle || next.actionIDs != prev.actionIDs {
                return record(next, nowMs: nowMs)
            }
            return false
        case .offer:
            if next.title != prev.title || next.actionIDs != prev.actionIDs {
                return record(next, nowMs: nowMs)
            }
            if nowMs - lastPublishMs >= 1000
                && (next.subtitle != prev.subtitle || abs(next.progressFraction - prev.progressFraction) >= 0.02) {
                return record(next, nowMs: nowMs)
            }
            return false
        case .drive:
            if next.title != prev.title {
                return record(next, nowMs: nowMs)
            }
            let meters = next.etaMeters ?? -1
            if nowMs - lastPublishMs >= 1000
                && (abs(meters - lastDriveMeters) >= 25 || next.subtitle != prev.subtitle) {
                return record(next, nowMs: nowMs)
            }
            return false
        }
    }

    private mutating func record(_ next: LiveActivityContentState, nowMs: Int64) -> Bool {
        last = next
        lastPublishMs = nowMs
        lastDriveMeters = next.kind == .drive ? (next.etaMeters ?? -1) : -1
        return true
    }
}
