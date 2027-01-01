// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import iFruitCompanion

final class LanDiscoveryTests: XCTestCase {
    func testParsesValidTxtAndMatchesPinnedCert() {
        let fpA = String(repeating: "a", count: 64)
        let fpB = String(repeating: "b", count: 64)
        let hostA = LanDiscovery.parseTxt(hostIP: "192.168.1.44", txt: [
            "v": "1",
            "runner": "pengvin",
            "tls_port": "9768",
            "http_port": "0",
            "cert_fp": fpA,
            "host_id": "pc-one"
        ])
        XCTAssertNotNil(hostA)
        let hostB = DiscoveredHost(hostIP: "192.168.1.99", runner: "vodka", tlsPort: 9768,
                                   httpPort: 0, certFingerprintSHA256: fpB, hostID: "pc-two")
        let saved = SavedEndpointIdentity(isHTTPS: true, certFingerprintSHA256: fpA, hostID: "pc-one")
        XCTAssertEqual(LanDiscovery.match(saved: saved, candidates: [hostB, hostA!])?.absoluteString,
                       "https://192.168.1.44:9768")
    }

    func testRejectsSecretsPublicIPAndMismatchedCert() {
        let fp = String(repeating: "c", count: 64)
        XCTAssertNil(LanDiscovery.parseTxt(hostIP: "192.168.1.44", txt: [
            "v": "1", "runner": "pengvin", "tls_port": "9768",
            "cert_fp": fp, "host_id": "pc-one", "token": "secret"
        ]))
        XCTAssertNil(LanDiscovery.parseTxt(hostIP: "8.8.8.8", txt: [
            "v": "1", "runner": "pengvin", "tls_port": "9768",
            "cert_fp": fp, "host_id": "pc-one"
        ]))
        let host = DiscoveredHost(hostIP: "192.168.1.44", runner: "pengvin", tlsPort: 9768,
                                  httpPort: 0, certFingerprintSHA256: String(repeating: "d", count: 64),
                                  hostID: "pc-one")
        let saved = SavedEndpointIdentity(isHTTPS: true, certFingerprintSHA256: fp, hostID: "pc-one")
        XCTAssertNil(LanDiscovery.match(saved: saved, candidates: [host]))
    }
}
