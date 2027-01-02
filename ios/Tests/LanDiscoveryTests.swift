// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import iFruitCompanion

final class LanDiscoveryTests: XCTestCase {
    func testParsesValidTxtAndMatchesPinnedCert() {
        let fpA = String(repeating: "a", count: 64)
        let spkiA = String(repeating: "e", count: 64)
        let fpB = String(repeating: "b", count: 64)
        let hostA = LanDiscovery.parseTxt(hostIP: "192.168.1.44", txt: [
            "v": "1",
            "runner": "pengvin",
            "tls_port": "9768",
            "http_port": "0",
            "cert_fp": fpA,
            "pub_fp": spkiA,
            "host_id": "pc-one"
        ])
        XCTAssertNotNil(hostA)
        XCTAssertEqual(hostA?.pubFingerprintSHA256, spkiA)
        let hostB = DiscoveredHost(hostIP: "192.168.1.99", runner: "vodka", tlsPort: 9768,
                                   httpPort: 0, certFingerprintSHA256: fpB, hostID: "pc-two")
        let saved = SavedEndpointIdentity(isHTTPS: true, certFingerprintSHA256: fpA,
                                          spkiFingerprintSHA256: spkiA, hostID: "pc-one")
        XCTAssertEqual(LanDiscovery.match(saved: saved, candidates: [hostB, hostA!])?.absoluteString,
                       "https://192.168.1.44:9768")

        let rotated = DiscoveredHost(hostIP: "192.168.1.88", runner: "pengvin", tlsPort: 9768,
                                     httpPort: 0, certFingerprintSHA256: String(repeating: "1", count: 64),
                                     pubFingerprintSHA256: spkiA, hostID: "pc-one")
        let res = LanDiscovery.resolve(saved: saved, candidates: [hostB, rotated])
        XCTAssertEqual(res?.url.absoluteString, "https://192.168.1.88:9768")
        XCTAssertEqual(res?.requiresCertRotation, true)
    }

    func testRejectsSecretsPublicIPAndMismatchedCert() {
        let fp = String(repeating: "c", count: 64)
        XCTAssertNil(LanDiscovery.parseTxt(hostIP: "192.168.1.44", txt: [
            "v": "1", "runner": "pengvin", "tls_port": "9768",
            "cert_fp": fp, "host_id": "pc-one", "token": "secret"
        ]))
        XCTAssertNil(LanDiscovery.parseTxt(hostIP: "192.168.1.44", txt: [
            "v": "1", "runner": "pengvin", "tls_port": "9768",
            "cert_fp": fp, "pub_fp": "bad", "host_id": "pc-one"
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
        XCTAssertTrue(LanDiscovery.isLanAutoDiscoverable(URL(string: "https://192.168.1.44:9768")!))
        XCTAssertFalse(LanDiscovery.isLanAutoDiscoverable(URL(string: "https://box.tail.ts.net:8768")!))
        XCTAssertFalse(LanDiscovery.isLanAutoDiscoverable(URL(string: "http://192.168.1.44:8768")!))
    }
}
