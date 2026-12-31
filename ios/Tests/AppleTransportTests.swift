// SPDX-License-Identifier: GPL-3.0-or-later
#if canImport(UIKit) && !SWIFT_PACKAGE
import AVFoundation
import Security
import XCTest
@testable import iFruitCompanion

final class AppleTransportTests: XCTestCase {
    // Public DER leaves from two fresh ensureSelfSignedTLS runs for the same
    // synthetic LAN host. Use a date inside both validity periods.
    private let host = "192.168.2.1"
    private let date = Date(timeIntervalSince1970: 1798700099)
    private let firstPin = "21f3cb7cc31530d7d4ff7b90e1918206b287e5be53425c259f9920d3483afcf7"
    private let secondPin = "271b75395dc0ef6e84b13cb2f3809c15fb79196b9cc47ccf107b97fbd913cabe"
    private let firstLeaf = """
        MIIBlTCCATqgAwIBAgIRAMeNxwdA0mhptCky091y/owwCgYIKoZIzj0EAwIwHzEdMBsGA1UEAxMUaUZydWl0IENvbXBhbmlv
        biBMQU4wHhcNMjYxMjMxMDQ1NDU5WhcNMjcxMjMxMDU1NDU5WjAfMR0wGwYDVQQDExRpRnJ1aXQgQ29tcGFuaW9uIExBTjBZ
        MBMGByqGSM49AgEGCCqGSM49AwEHA0IABDiX1PUrzaIoD/jGB6FGE0AQvBy+vT8cbg1MkICeyXNOcg/2UcogXcdHDrtrM9DH
        UKEvm+p/ntqSsObzsKLWSBOjVzBVMA4GA1UdDwEB/wQEAwIFoDATBgNVHSUEDDAKBggrBgEFBQcDATAMBgNVHRMBAf8EAjAA
        MCAGA1UdEQQZMBeCCWxvY2FsaG9zdIcEfwAAAYcEwKgCATAKBggqhkjOPQQDAgNJADBGAiEAi5O21knP0HJqgkaLEKPfi6Mc
        8r9HYA/YsVwOgm1H25sCIQDtlbfC6YZlxFZksiqAj8rAD4aVWZa9YwZhEjWnDBRHdw==
        """
    private let secondLeaf = """
        MIIBlTCCATqgAwIBAgIRAJzDk49hDvG2xaCg1rBDVU8wCgYIKoZIzj0EAwIwHzEdMBsGA1UEAxMUaUZydWl0IENvbXBhbmlv
        biBMQU4wHhcNMjYxMjMxMDQ1NDU5WhcNMjcxMjMxMDU1NDU5WjAfMR0wGwYDVQQDExRpRnJ1aXQgQ29tcGFuaW9uIExBTjBZ
        MBMGByqGSM49AgEGCCqGSM49AwEHA0IABIVZyx/MMAQ9/Yc+JhE/RAfxwMfUrBlS/tjg/vchI8qXoe2ITVy182gY6HHvXELn
        fxP1WUiNJi4rhgimK0NflRWjVzBVMA4GA1UdDwEB/wQEAwIFoDATBgNVHSUEDDAKBggrBgEFBQcDATAMBgNVHRMBAf8EAjAA
        MCAGA1UdEQQZMBeCCWxvY2FsaG9zdIcEfwAAAYcEwKgCATAKBggqhkjOPQQDAgNJADBGAiEA9tjpNDDFluzot63MxUU9z7ec
        yi3N3vKufjpTaHzIO0MCIQDXityjoW1wkZ4HceZALl0fcRwfJXR8mA2HSxdXNz4PfQ==
        """

    private func trust(_ leaf: String) throws -> SecTrust {
        let data = try XCTUnwrap(Data(base64Encoded: leaf, options: .ignoreUnknownCharacters))
        let cert = try XCTUnwrap(SecCertificateCreateWithData(nil, data as CFData))
        var value: SecTrust?
        XCTAssertEqual(SecTrustCreateWithCertificates(cert, SecPolicyCreateBasicX509(), &value), errSecSuccess)
        let trust = try XCTUnwrap(value)
        XCTAssertEqual(SecTrustSetVerifyDate(trust, date as CFDate), errSecSuccess)
        return trust
    }

    func testReplacementRequiresNewPairing() throws {
        XCTAssertTrue(RelayDelegate.verify(trust: try trust(firstLeaf), host: host, fingerprint: firstPin))
        XCTAssertFalse(RelayDelegate.verify(trust: try trust(secondLeaf), host: host, fingerprint: firstPin))
        XCTAssertTrue(RelayDelegate.verify(trust: try trust(secondLeaf), host: host, fingerprint: secondPin))
        XCTAssertFalse(RelayDelegate.verify(trust: try trust(firstLeaf), host: "192.168.2.2", fingerprint: firstPin))
    }

    func testKeychainPersistsReplacesAndForgetsOnlyItsOwnPairing() throws {
        let service = "com.gta6.ifruit.ios.tests." + UUID().uuidString
        let store = Vault(service: service)
        let other = Vault(service: service + ".other")
        defer { store.clear(); other.clear() }
        var pc = Pairing(base: try Pairing.endpoint("https://192.168.2.1:9768"),
                         token: String(repeating: "a", count: 32), pin: "0123",
                         certificate: firstPin, deviceID: String(repeating: "e", count: 24))
        try store.save(pc)
        try other.save(pc)
        XCTAssertEqual(Vault(service: service).load(), pc)
        pc.certificate = secondPin
        try store.save(pc)
        XCTAssertEqual(Vault(service: service).load(), pc)
        var invalid = pc
        invalid.token = ""
        XCTAssertThrowsError(try store.save(invalid))
        XCTAssertEqual(store.load(), pc)
        store.clear()
        XCTAssertNil(Vault(service: service).load())
        XCTAssertEqual(other.load()?.certificate, firstPin)
    }

    func testAllPhoneCuesCanBeDecodedFromAppBundle() throws {
        for cue in PhoneSound.Cue.allCases {
            let url = try XCTUnwrap(Bundle.main.url(forResource: cue.file, withExtension: "wav"), cue.file)
            let audio = try AVAudioPlayer(contentsOf: url)
            XCTAssertGreaterThan(audio.duration, 0, cue.file)
        }
    }
}
#endif
