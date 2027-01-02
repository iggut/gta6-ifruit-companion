// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class OnboardingPolicyTests: XCTestCase {
    func testDefaultsAndStepOrder() {
        XCTAssertTrue(OnboardingPolicy.defaultStoryCallSpeaker)
        XCTAssertTrue(OnboardingPolicy.defaultLockScreenAlerts)
        XCTAssertEqual(OnboardingPolicy.defaultSteps, [.localNetwork, .notifications, .camera])
    }

    func testCopyIsClearAndNumbered() {
        let steps = OnboardingPolicy.defaultSteps
        for (i, step) in steps.enumerated() {
            let copy = OnboardingPolicy.copy(for: step, index: i + 1, total: steps.count)
            XCTAssertFalse(copy.title.isEmpty)
            XCTAssertTrue(copy.message.hasPrefix("Step \(i + 1) of \(steps.count)"))
            XCTAssertFalse(copy.positiveLabel.isEmpty)
        }
    }
}
