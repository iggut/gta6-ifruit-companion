// SPDX-License-Identifier: GPL-3.0-or-later
import XCTest
@testable import iFruitCompanion

final class NativePairingTests: XCTestCase {
    let code = String(repeating: "c", count: 32)
    let certificateHex = String(repeating: "b", count: 64)
    let token = "test-client-" + String(repeating: "1", count: 48)
    let pin = "1234567890abcdef"
    let id = "abcdef1234567890abcdef12"

    var url: String {
        "ifruit://pair?cert=\(certificateHex)&code=\(code)&host=https%3A%2F%2F192.168.2.1%3A9768"
    }

    func reply(port: Int = 9768, reference: String? = nil) throws -> Data {
        try JSONSerialization.data(withJSONObject: [
            "token": token, "pin": pin, "port": port, "deviceID": reference ?? id
        ])
    }

    func testNativeRelay() throws {
        let link = try PairLink.parse(url)
        XCTAssertEqual(link.certificate, certificateHex)
        let request = link.request()
        XCTAssertEqual(request.httpMethod, "POST")
        XCTAssertEqual(request.url?.absoluteString, "https://192.168.2.1:9768/pair")
        XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Pair " + code)
        XCTAssertEqual(request.value(forHTTPHeaderField: "X-iFruit-Device"), "iPhone")
        let pc = try link.pairing(from: reply())
        XCTAssertEqual(pc.reference, "abcdef")
        XCTAssertEqual(pc.certificate, certificateHex)
        let saved = try JSONDecoder().decode(Pairing.self, from: JSONEncoder().encode(pc))
        try saved.validate()
        XCTAssertEqual(saved, pc)
        for path in ["/api/status", "/stream", "/api/ws"] {
            let r = try pc.request(path)
            XCTAssertEqual(r.url?.absoluteString, "https://192.168.2.1:9768" + path)
            XCTAssertEqual(r.value(forHTTPHeaderField: "Authorization"), "Bearer \(token):\(pin)")
        }
        let ws = try pc.socketRequest()
        XCTAssertEqual(ws.url?.absoluteString, "wss://192.168.2.1:9768/api/ws")
        XCTAssertEqual(ws.value(forHTTPHeaderField: "Authorization"), pc.auth)
    }

    func testServerResponseMustStayBoundToTheNativePort() throws {
        let link = try PairLink.parse(url)
        XCTAssertThrowsError(try link.pairing(from: reply(port: 8768)))
        XCTAssertThrowsError(try link.pairing(from: reply(reference: "abcdef")))
        XCTAssertThrowsError(try link.pairing(from: Data(repeating: 48, count: 4096)))
        XCTAssertThrowsError(try link.pairing(from: Data("{}".utf8)))
    }

    func testMalformedLinks() {
        for candidate in [
            url + "&cert=" + certificateHex, url + "&host=other", url + "&code=" + code, url + "&extra=1",
            url + "#fragment", url.replacingOccurrences(of: certificateHex, with: "a"),
            url.replacingOccurrences(of: "https", with: "http"),
            url.replacingOccurrences(of: "192.168.2.1", with: "192.168.02.1"),
            url.replacingOccurrences(of: "192.168.2.1", with: "example.org"),
            url.replacingOccurrences(of: "192.168.2.1", with: "192.168.2.1%40example.org"),
            url.replacingOccurrences(of: "pair?", with: "pair/path?"),
            url.replacingOccurrences(of: "pair?", with: "user@pair?"),
            url.replacingOccurrences(of: "9768", with: "0"),
            url.replacingOccurrences(of: "9768", with: "9768%2Fsetup"),
            url.replacingOccurrences(of: certificateHex, with: String(repeating: "g", count: 64))
        ] { XCTAssertThrowsError(try PairLink.parse(candidate)) }
    }

    func testCompatibilityAndPrivateHosts() throws {
        let link = try PairLink.parse("http://192.168.1.32:8768/setup#" + code)
        XCTAssertNil(link.certificate)
        let old = try link.pairing(from: Data(#"{"token":"fixture-token-for-ios","pin":"0001","port":8768}"#.utf8))
        XCTAssertNil(old.reference)
        XCTAssertEqual(try old.socketRequest().url?.scheme, "ws")
        XCTAssertNoThrow(try Pairing.endpoint("https://game.home.ts.net:8768"))
        for host in ["http://game.home.ts.net:8768", "https://bad.ts.net:8768",
                     "10.000.1.1", "172.32.0.1", "100.128.0.1", "127.0.0.2"] {
            XCTAssertThrowsError(try Pairing.endpoint(host))
        }
        var invalid = old
        invalid.pin = "bad\r\npin"
        XCTAssertThrowsError(try invalid.request("/stream"))
        invalid.pin = "0001"
        invalid.certificate = certificateHex
        XCTAssertThrowsError(try invalid.validate())
        let tailnet = "ifruit://pair?cert=\(certificateHex)&code=\(code)&host=https%3A%2F%2Fgame.home.ts.net%3A8768"
        XCTAssertThrowsError(try PairLink.parse(tailnet))
        let tailnetURL = try Pairing.endpoint("https://game.home.ts.net:8768")
        XCTAssertNoThrow(try Pairing(base: tailnetURL, token: token, pin: pin, certificate: nil).validate())
        XCTAssertThrowsError(try Pairing(base: tailnetURL, token: token, pin: pin, certificate: certificateHex).validate())
    }
}
