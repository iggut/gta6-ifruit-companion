// SPDX-License-Identifier: GPL-3.0-or-later
import ActivityKit
import SwiftUI
import WidgetKit

struct iFruitLiveActivityWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: iFruitActivityAttributes.self) { context in
            HStack(spacing: 12) {
                Image(systemName: iconName(for: context.state.kind))
                    .foregroundStyle(accentColor(for: context.state.kind))
                VStack(alignment: .leading, spacing: 2) {
                    Text(context.state.title)
                        .font(.headline)
                        .lineLimit(1)
                    Text(context.state.subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Text(context.state.chipText)
                    .font(.caption.monospacedDigit().weight(.semibold))
            }
            .padding()
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.leading) {
                    Image(systemName: iconName(for: context.state.kind))
                        .foregroundStyle(accentColor(for: context.state.kind))
                }
                DynamicIslandExpandedRegion(.center) {
                    Text(context.state.title)
                        .font(.headline)
                        .lineLimit(1)
                }
                DynamicIslandExpandedRegion(.bottom) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(context.state.subtitle)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                        if context.state.kind == .drive || context.state.kind == .offer {
                            ProgressView(value: context.state.progressFraction)
                                .tint(accentColor(for: context.state.kind))
                        }
                    }
                }
            } compactLeading: {
                Image(systemName: iconName(for: context.state.kind))
                    .foregroundStyle(accentColor(for: context.state.kind))
            } compactTrailing: {
                Text(context.state.chipText)
                    .font(.caption2.monospacedDigit())
                    .lineLimit(1)
            } minimal: {
                Image(systemName: iconName(for: context.state.kind))
                    .foregroundStyle(accentColor(for: context.state.kind))
            }
        }
    }

    private func iconName(for kind: LiveActivityKind) -> String {
        switch kind {
        case .call: return "phone.fill"
        case .offer: return "clock.fill"
        case .drive: return "location.fill"
        case .none: return "iphone"
        }
    }

    private func accentColor(for kind: LiveActivityKind) -> Color {
        switch kind {
        case .call: return .green
        case .offer: return .orange
        case .drive: return Color(red: 0.60, green: 0.42, blue: 1.0)
        case .none: return .secondary
        }
    }
}

@main
struct iFruitLiveActivityBundle: WidgetBundle {
    var body: some Widget {
        iFruitLiveActivityWidget()
    }
}
