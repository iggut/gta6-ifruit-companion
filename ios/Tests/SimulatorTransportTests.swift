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
            // /link starts a new native process, possibly after a 5s shutdown,
            // then makes two desktop requests with separate 5s timeouts.
            // Give only fixture setup this budget. Never replay a one-time link.
            var request = URLRequest(url: url, timeoutInterval: name == "link" ? 30 : 8)
            request.httpMethod = "POST"
            request.setValue("1", forHTTPHeaderField: "X-iFruit-Simulator")
            let (data, response) = try await URLSession.shared.data(for: request)
            guard (response as? HTTPURLResponse)?.statusCode == 200 else {
                throw ProtocolError(message: "Local simulator fixture refused \(name).")
            }
            return String(decoding: data, as: UTF8.self)
        }

        func link(peer: Bool = false) async throws -> PairLink {
            let value = try await command(peer ? "peer" : "link")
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
        let peerLink = try await fixture.link(peer: true)
        XCTAssertEqual(peerLink.base, next.base)
        XCTAssertTrue(peerLink.certificate == next.certificate)
        let peer = try await API.redeem(peerLink)
        XCTAssertTrue(peer.deviceID != replacement.deviceID)
        try await checkLifecycle(replacement, peer: peer, fixture: fixture)
    }

    @MainActor
    private func checkLifecycle(_ primary: Pairing, peer: Pairing, fixture: Fixture) async throws {
        let store = Vault(service: "com.gta6.ifruit.tests." + UUID().uuidString)
        let peerStore = Vault(service: "com.gta6.ifruit.tests." + UUID().uuidString)
        defer { try? store.clear(); try? peerStore.clear() }
        var saved = SavedPCs()
        try saved.select(primary)
        let primaryID = try XCTUnwrap(saved.selected)
        try store.save(saved)
        try saved.select(peer)
        let peerID = try XCTUnwrap(saved.selected)
        try saved.select(primary)
        try peerStore.save(saved)
        let first = Companion(vault: store)
        let other = Companion(vault: peerStore)
        defer { first.disconnect(); other.disconnect() }
        first.setForeground(true, settingsOpen: false)
        other.setForeground(true, settingsOpen: true)
        XCTAssertEqual(other.saved.selected, primaryID)
        let switched = await other.switchPC(peerID)
        XCTAssertTrue(switched)
        XCTAssertEqual(try peerStore.load().selected, peerID)
        try await waitFor { first.ready && other.ready }
        first.setForeground(false, settingsOpen: false)
        XCTAssertFalse(first.connected)
        XCTAssertNil(first.frame)
        XCTAssertNil(first.status)

        // Only the primary's next WebSocket gets the story prompt. The
        // fixture requires a ready and a scoped decline before restoring video.
        _ = try await fixture.command("story")
        first.setForeground(true, settingsOpen: false)
        try await waitFor { first.storyCall?.isRinging == true && other.ready }
        let prompt = try XCTUnwrap(first.storyCall)
        XCTAssertEqual(prompt.name, "Simulator")
        XCTAssertFalse(first.ready)
        XCTAssertNil(first.frame)
        XCTAssertNil(other.storyCall)
        first.storyCallAction(.decline, for: prompt)
        XCTAssertTrue(first.storyPending)
        first.storyCallAction(.decline, for: prompt)
        try await waitFor { first.storyError != nil && !first.storyPending }
        XCTAssertEqual(first.storyCall?.id, prompt.id)
        XCTAssertFalse(first.ready)
        first.storyCallAction(.decline, for: prompt)
        try await waitFor { first.storyCall == nil && first.ready && other.ready }
        XCTAssertFalse(first.storyPending)

        try await fixture.revoke(primary)
        try await waitFor { !first.connected }
        XCTAssertFalse(first.ready)
        XCTAssertNil(first.frame)
        XCTAssertNil(first.status)
        XCTAssertTrue(first.message.contains("Pairing rejected"))
        first.setForeground(false, settingsOpen: false)
        first.setForeground(true, settingsOpen: false)
        XCTAssertFalse(first.connected)

        // A buffered image cannot prove that the surviving stream is still live.
        let stamp = try XCTUnwrap(other.frame?.stamp)
        try await waitFor { other.ready && (other.frame?.stamp ?? 0) > stamp }
        XCTAssertEqual(other.frame?.route, 42)
        let status = try await API(peer).status()
        XCTAssertTrue(status.ready)
        let rejected = await other.switchPC(primaryID)
        XCTAssertFalse(rejected)
        XCTAssertEqual(other.saved.selected, peerID)
        XCTAssertEqual(try peerStore.load().selected, peerID)
        XCTAssertNil(other.frame)
        let restored = await other.switchPC(peerID)
        XCTAssertTrue(restored)
        try await waitFor { other.ready }
        other.editPC(primaryID, name: nil)
        XCTAssertTrue(other.ready)
        XCTAssertEqual(try peerStore.load().entries.map(\.id), [peerID])
        try await fixture.revoke(peer)
        try await waitFor { !other.connected }
        XCTAssertNil(other.frame)
    }

    @MainActor
    private func waitFor(_ condition: () -> Bool) async throws {
        for _ in 0..<160 {
            if condition() { return }
            try await Task.sleep(nanoseconds: 50_000_000)
        }
        throw ProtocolError(message: "Timed out waiting for the simulator client state.")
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
