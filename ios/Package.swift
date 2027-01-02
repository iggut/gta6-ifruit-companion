// swift-tools-version: 5.9
// SPDX-License-Identifier: GPL-3.0-or-later
import PackageDescription

// Portable wire and input tests. Build the app with XcodeGen on macOS.
let package = Package(
    name: "iFruitCompanion",
    platforms: [.macOS(.v13), .iOS(.v17)],
    targets: [
        .target(name: "iFruitCompanion", path: "Sources",
                exclude: ["App.swift", "Companion.swift", "LanBrowser.swift", "LiveActivityManager.swift", "PhoneAudio.swift", "Transport.swift"]),
        .testTarget(name: "iFruitCompanionTests", dependencies: ["iFruitCompanion"], path: "Tests")
    ]
)
