// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

#if canImport(ActivityKit)
import ActivityKit

public struct iFruitActivityAttributes: ActivityAttributes {
    public typealias ContentState = LiveActivityContentState

    public let pcName: String

    public init(pcName: String) {
        self.pcName = pcName
    }
}

@MainActor final class LiveActivityManager {
    private var throttle = LiveActivityThrottle()
    private var activity: Activity<iFruitActivityAttributes>?

    func update(state: LiveActivityContentState, pcName: String, nowMs: Int64) {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else {
            endAll()
            return
        }
        guard throttle.shouldPublish(state, nowMs: nowMs) else { return }
        if state.kind == .none {
            endCurrent()
            return
        }
        let content = ActivityContent(state: state, staleDate: Date().addingTimeInterval(15))
        if let existing = activity {
            Task { await existing.update(content) }
        } else {
            do {
                activity = try Activity<iFruitActivityAttributes>.request(
                    attributes: iFruitActivityAttributes(pcName: pcName),
                    content: content,
                    pushType: nil
                )
            } catch {
                activity = nil
            }
        }
    }

    private func endCurrent() {
        let current = activity
        activity = nil
        guard let current else { return }
        Task { await current.end(nil, dismissalPolicy: .immediate) }
    }

    func endAll() {
        throttle.reset()
        activity = nil
        // A reconnect can start a new activity before the task runs.
        let retiring = Activity<iFruitActivityAttributes>.activities
        Task {
            for item in retiring {
                await item.end(nil, dismissalPolicy: .immediate)
            }
        }
    }
}
#endif
