// SPDX-License-Identifier: GPL-3.0-or-later
// Pipe-only partner of test_relay.py. Never pass a real device link.
import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

@main enum RelayProbe {
    struct Sample: Decodable {
        let link: String
        let reply: Data?
        let status: Data?
    }

    static func main() throws {
        let packet = try JSONDecoder().decode(Sample.self, from: FileHandle.standardInput.readDataToEndOfFile())
        let link = try PairLink.parse(packet.link)
        let request: URLRequest
        var output: [String: String] = [:]
        if let data = packet.reply {
            let pc = try link.pairing(from: data)
            request = try pc.request("/api/status")
            let ws = try pc.socketRequest()
            guard ws.url?.scheme == "wss", ws.url?.path == "/api/ws",
                  ws.value(forHTTPHeaderField: "Authorization") == pc.auth else {
                throw ProtocolError(message: "Invalid socket request")
            }
            output["reference"] = pc.reference
        } else {
            request = link.request()
            output["certificate"] = link.certificate
            output["model"] = request.value(forHTTPHeaderField: "X-iFruit-Device")
        }
        if let bytes = packet.status {
            let status = try JSONDecoder().decode(Status.self, from: bytes)
            output["game"] = status.game_hooked == true ? "connected" : "loading"
        }
        output["method"] = request.httpMethod
        output["url"] = request.url?.absoluteString
        output["authorization"] = request.value(forHTTPHeaderField: "Authorization")
        FileHandle.standardOutput.write(try JSONEncoder().encode(output))
    }
}
