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

    func testRecoveryUsesKeyLearnedAfterConnectionAndOnlyForSelectedPC() throws {
        let original = Pairing(base: try Pairing.endpoint("https://192.168.1.20:9768"),
                               token: String(repeating: "t", count: 32), pin: "1234",
                               certificate: String(repeating: "a", count: 64))
        var saved = SavedPCs()
        try saved.select(original)
        let id = try XCTUnwrap(saved.selected)
        let key = String(repeating: "c", count: 64)
        let moved = DiscoveredHost(hostIP: "192.168.1.88", runner: "pengvin", tlsPort: 9768,
                                   httpPort: 0, certFingerprintSHA256: String(repeating: "b", count: 64),
                                   pubFingerprintSHA256: key, hostID: "pc-one")
        XCTAssertNil(saved.recoveryCandidate(for: id, among: [moved]))
        saved.recordSPKI(id, spki: key)
        let candidate = try XCTUnwrap(saved.recoveryCandidate(for: id, among: [moved]))
        XCTAssertEqual(candidate.base.absoluteString, "https://192.168.1.88:9768")
        XCTAssertEqual(candidate.spkiFingerprint, key)
        XCTAssertEqual(candidate.certificate, moved.certFingerprintSHA256)
        XCTAssertEqual(saved.current?.base, original.base)
        var other = original
        other.token = String(repeating: "u", count: 32)
        try saved.select(other)
        XCTAssertNil(saved.recoveryCandidate(for: id, among: [moved]))
    }

    func testRecoveredHostUpdatesSelectedPairing() throws {
        let leaf1 = String(repeating: "a", count: 64)
        let leaf2 = String(repeating: "b", count: 64)
        let spki = String(repeating: "c", count: 64)
        let p = Pairing(base: try Pairing.endpoint("https://192.168.1.20:9768"),
                        token: String(repeating: "t", count: 32), pin: "1234", certificate: leaf1)
        var saved = SavedPCs()
        try saved.select(p)
        let id = try XCTUnwrap(saved.selected)
        saved.recordSPKI(id, spki: spki)
        try saved.updateRecoveredHost(id, newBase: URL(string: "https://192.168.1.88:9768")!,
                                      newCertificate: leaf2, spki: spki, hostID: "pc-one")
        XCTAssertEqual(saved.current?.base.absoluteString, "https://192.168.1.88:9768")
        XCTAssertEqual(saved.current?.certificate, leaf2)
        XCTAssertEqual(saved.current?.spkiFingerprint, spki)
        XCTAssertEqual(saved.current?.hostID, "pc-one")
    }
}
