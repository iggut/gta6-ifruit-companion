// SPDX-License-Identifier: GPL-3.0-or-later
#if targetEnvironment(simulator) && !SWIFT_PACKAGE
import Foundation
import UIKit
import XCTest
@testable import iFruitCompanion

final class SimulatorTransportTests: XCTestCase {
    private struct Fixture: Decodable {
        let control: UInt16
        let mobile: UInt16

        // Only the disposable game's controller runs on localhost. Production
        // PairLink, API, RelayDelegate and VideoStream handle every relay request.
        func command(_ name: String) async throws -> String {
            let url = try XCTUnwrap(URL(string: "http://127.0.0.1:\(control)/\(name)"))
            var request = URLRequest(url: url, timeoutInterval: 8)
            request.httpMethod = "POST"
            request.setValue("1", forHTTPHeaderField: "X-iFruit-Simulator")
            let (data, response) = try await URLSession.shared.data(for: request)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else {
                throw ProtocolError(message: "Local simulator fixture refused \(name).")
            }
            return String(decoding: data, as: UTF8.self)
        }

        func link() async throws -> PairLink {
            let value = try await command("link")
            let link = try PairLink.parse(value)
            guard link.base.absoluteString == "https://192.168.254.229:\(mobile)", link.certificate != nil else {
                throw ProtocolError(message: "Unexpected simulator relay address.")
            }
            return link
        }

        func revoke(_ pairing: Pairing) async throws {
            let removed = try await command("revoke")
            XCTAssertTrue(removed == pairing.deviceID)
            do {
                _ = try await API(pairing).status()
                XCTFail("The revoked device still received status.")
            } catch is PairingRejected {
                // Connection failures and malformed bodies are not proof of rejection.
            }
        }
    }

    func testNativePairingLiveChannelsRevocationAndReplacement() async throws {
        guard let url = Bundle(for: SimulatorTransportTests.self).url(forResource: "HostedRelay", withExtension: "json") else {
            throw XCTSkip("Requires the disposable, hosted simulator relay.")
        }
        let fixture = try JSONDecoder().decode(Fixture.self, from: Data(contentsOf: url))
        let link = try await fixture.link()
        let pairing = try await API.redeem(link)
        XCTAssertNotNil(pairing.deviceID)
        let status = try await API(pairing).status()
        XCTAssertTrue(status.ready)
        XCTAssertEqual(status.route, 42)
        try await checkLiveChannels(pairing, fixture: fixture)

        // A second relay has a new key and leaf at exactly the same IP and port.
        // The original pin must fail before the fresh one-time code is consumed.
        let next = try await fixture.link()
        XCTAssertEqual(next.base, link.base)
        XCTAssertTrue(next.certificate != link.certificate)
        let stale = PairLink(base: next.base, code: next.code, certificate: link.certificate)
        do {
            _ = try await API.redeem(stale)
            XCTFail("The replacement certificate was accepted with the old pin.")
        } catch is URLError {
            // Reusing the exact same code with the fresh pin must now succeed.
        }
        let replacement = try await API.redeem(next)
        let second = try await API(replacement).status()
        XCTAssertTrue(second.ready)
        try await fixture.revoke(replacement)
    }

    private func checkLiveChannels(_ pairing: Pairing, fixture: Fixture) async throws {
        let delegate = RelayDelegate(base: pairing.base, certificate: pairing.certificate)
        let session = URLSession(configuration: RelayDelegate.configuration(), delegate: delegate, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let socket = session.webSocketTask(with: try pairing.socketRequest())
        let opened = expectation(description: "Received the fixture status over WSS")
        let closed = expectation(description: "Revocation closed the WebSocket")
        socket.resume()
        let reader = Task {
            do {
                guard case let .string(text) = try await socket.receive() else {
                    XCTFail("Expected a text status frame.")
                    return
                }
                let status = try JSONDecoder().decode(Status.self, from: Data(text.utf8))
                XCTAssertTrue(status.ready)
                XCTAssertEqual(status.route, 42)
                opened.fulfill()
            } catch {
                XCTFail("The authenticated WebSocket did not receive a status.")
                return
            }
            do {
                _ = try await socket.receive()
                XCTFail("Unexpected second WebSocket message.")
            } catch {
                closed.fulfill()
            }
        }
        defer { reader.cancel() }

        let decoded = expectation(description: "Decoded a route-stamped MJPEG image")
        decoded.assertForOverFulfill = false
        let ended = expectation(description: "Revocation ended the stream")
        let video = VideoStream(pairing: pairing, onFrame: { frame in
            XCTAssertEqual(frame.route, 42)
            XCTAssertEqual(frame.image.size, CGSize(width: 16, height: 32))
            decoded.fulfill()
        }, onEnd: { ended.fulfill() })
        defer { video.stop() }
        try video.start(pairing)
        await fulfillment(of: [opened, decoded], timeout: 8)
        try await fixture.revoke(pairing)
        await fulfillment(of: [closed, ended], timeout: 5)
    }
}
#endif
