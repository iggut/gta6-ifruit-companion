// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

public enum OnboardingStep: String, CaseIterable, Equatable, Sendable {
    case localNetwork
    case notifications
    case camera
}

public struct OnboardingCopy: Equatable, Sendable {
    public let title: String
    public let message: String
    public let positiveLabel: String
}

/// Pure Foundation-only onboarding policy and defaults for portable SwiftPM testing.
public enum OnboardingPolicy {
    public static let defaultStoryCallSpeaker = true
    public static let defaultLockScreenAlerts = true
    public static let defaultSteps: [OnboardingStep] = [.localNetwork, .notifications, .camera]

    public static func copy(for step: OnboardingStep, index: Int, total: Int) -> OnboardingCopy {
        let prefix = total > 1 ? "Step \(index) of \(total)\n\n" : ""
        switch step {
        case .localNetwork:
            return OnboardingCopy(
                title: "Find your PC on Wi-Fi",
                message: prefix + "Lets iFruit discover and connect to your PC on your local network. Nothing leaves your home Wi-Fi and no tracking is used.",
                positiveLabel: "Allow Local Network"
            )
        case .notifications:
            return OnboardingCopy(
                title: "Calls, texts & Live Activities",
                message: prefix + "Shows incoming game calls, messages, driving turns, and Dynamic Island Live Activities on your lock screen. Alerts stop when you disconnect.",
                positiveLabel: "Allow Notifications"
            )
        case .camera:
            return OnboardingCopy(
                title: "Camera for QR pairing",
                message: prefix + "Lets you scan your PC's setup QR code directly in iFruit. The camera is only used while scanning and never records or runs in the background.",
                positiveLabel: "Allow Camera"
            )
        }
    }
}
