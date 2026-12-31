// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import iFruitCompanion

final class SavedPCsTests: XCTestCase {
    func testSameEndpointMultiplePairingsAndSelection() throws {
        let first = Pairing(base: try Pairing.endpoint("https://192.168.2.1:9768"),
                            token: String(repeating: "a", count: 32), pin: "0123")
        var second = first
        second.token = String(repeating: "b", count: 32)
        var saved = try SavedPCs.read(JSONEncoder().encode(first))
        let a = try XCTUnwrap(saved.selected)
        try saved.select(second)
        let b = try XCTUnwrap(saved.selected)
        XCTAssertNotEqual(a, b)
        XCTAssertEqual(Set(saved.entries.map(\.name)).count, 2)
        try saved.rename(a, to: " PengVIn ")
        try saved.rename(b, to: "Vodka")
        try saved.select(first)
        saved = try SavedPCs.read(JSONEncoder().encode(saved))
        XCTAssertEqual(saved.entries.map(\.name), ["PengVIn", "Vodka"])
        XCTAssertEqual(saved.selected, a)
        XCTAssertTrue(saved.current == first)
        XCTAssertThrowsError(try saved.rename(a, to: "  "))
        XCTAssertThrowsError(try saved.rename(a, to: String(repeating: "x", count: 65)))
        XCTAssertEqual(saved.entries.first?.name, "PengVIn")
        saved.forget(b)
        XCTAssertEqual(saved.selected, a)
        saved.forget(a)
        XCTAssertNil(saved.current)
    }

    func testInvalidCredentialsAndOrphanSelectionAreRejected() throws {
        let bad = Pairing(base: try Pairing.endpoint("https://192.168.2.1:9768"),
                          token: "", pin: "0123")
        var saved = SavedPCs()
        XCTAssertThrowsError(try saved.select(bad))
        XCTAssertTrue(saved.entries.isEmpty)
        let orphan = try JSONSerialization.data(withJSONObject: [
            "entries": [], "selected": UUID().uuidString
        ])
        XCTAssertThrowsError(try SavedPCs.read(orphan))
    }
}
