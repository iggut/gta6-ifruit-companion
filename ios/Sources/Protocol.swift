// SPDX-License-Identifier: GPL-3.0-or-later
// Based on NukaFR's iOS client. See ../NOTICE.md for changes.
import Foundation
#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

struct ProtocolError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

private func lowerHex(_ value: String, count: Int) -> Bool {
    value.utf8.count == count && value.utf8.allSatisfy {
        (48...57).contains($0) || (97...102).contains($0)
    }
}

struct Pairing: Codable, Equatable {
    var base: URL
    var token: String
    var pin: String
    var certificate: String?
    var spkiFingerprint: String? = nil
    var hostID: String? = nil
    var deviceID: String?
    var reference: String? { deviceID.map { String($0.prefix(6)) } }
    var auth: String { "Bearer \(token):\(pin)" }

    static func privateHost(_ host: String) -> Bool {
        let fields = host.split(separator: ".", omittingEmptySubsequences: false)
        guard fields.count == 4, fields.allSatisfy({ value in
            guard let octet = UInt8(value) else { return false }
            return String(octet) == value
        }), let a = UInt8(fields[0]), let b = UInt8(fields[1]) else { return false }
        return a == 10 || (a == 172 && (16...31).contains(b)) ||
            (a == 192 && b == 168) || (a == 100 && (64...127).contains(b))
    }

    private static func tailnet(_ host: String) -> Bool {
        let labels = host.split(separator: ".", omittingEmptySubsequences: false)
        return host.utf8.count <= 253 && host.hasSuffix(".ts.net") && labels.count >= 4 &&
            labels.allSatisfy { label in
                (1...63).contains(label.utf8.count) && label.first != "-" && label.last != "-" &&
                label.utf8.allSatisfy { $0 == 45 || (48...57).contains($0) || (97...122).contains($0) }
            }
    }

    static func endpoint(_ input: String, exact: Bool = false) throws -> URL {
        let s = input.trimmingCharacters(in: .whitespacesAndNewlines)
        let text = s.contains("://") ? s : "http://" + s
        guard var components = URLComponents(string: text),
              let scheme = components.scheme, scheme == "http" || scheme == "https",
              let host = components.host, privateHost(host) || (scheme == "https" && tailnet(host)),
              components.path.isEmpty || components.path == "/" else {
            throw ProtocolError(message: "Enter a private IPv4 address or an HTTPS tailnet name.")
        }
        // Reconstruct the exact origin. Userinfo, queries, encoded hosts and embedded
        // paths have no place in a pairing endpoint.
        let authority = scheme + "://" + host
        let original = authority + (components.port.map { ":\($0)" } ?? "") + components.path
        let port = components.port ?? 8768
        guard original == text, (1...65535).contains(port),
              !exact || input == authority + ":\(port)" else {
            throw ProtocolError(message: "Invalid PC address or port.")
        }
        components.port = port
        components.path = ""
        guard let url = components.url else { throw ProtocolError(message: "Invalid PC address.") }
        return url
    }

    static func credential(_ s: String) -> Bool {
        !s.isEmpty && s.utf8.count <= 256 && s.utf8.allSatisfy { $0 > 32 && $0 < 127 && $0 != 58 }
    }

    func validate() throws {
        _ = try Self.endpoint(base.absoluteString, exact: true)
        guard Self.credential(token), token.count >= 16, Self.credential(pin),
              deviceID.map({ lowerHex($0, count: 24) }) ?? true,
              spkiFingerprint.map({ lowerHex($0, count: 64) }) ?? true,
              hostID.map({ !$0.isEmpty && $0.count <= 32 }) ?? true,
              certificate.map({ base.scheme == "https" && Self.privateHost(base.host ?? "") && lowerHex($0, count: 64) }) ?? true else {
            throw ProtocolError(message: "Invalid pairing. Generate a fresh code on your PC.")
        }
    }

    func request(_ path: String, method: String = "GET", query: [URLQueryItem] = []) throws -> URLRequest {
        try validate()
        guard var c = URLComponents(url: base, resolvingAgainstBaseURL: false) else {
            throw ProtocolError(message: "Invalid PC address.")
        }
        c.path = path
        c.queryItems = query.isEmpty ? nil : query
        guard let url = c.url else { throw ProtocolError(message: "Invalid request.") }
        var r = URLRequest(url: url, timeoutInterval: 5)
        r.httpMethod = method
        r.setValue(auth, forHTTPHeaderField: "Authorization")
        return r
    }

    func socketRequest() throws -> URLRequest {
        var request = try self.request("/api/ws")
        guard let url = request.url, var c = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            throw ProtocolError(message: "Invalid controls address.")
        }
        c.scheme = base.scheme == "https" ? "wss" : "ws"
        guard let socket = c.url else { throw ProtocolError(message: "Invalid controls address.") }
        request.url = socket
        return request
    }
}

struct PairLink: Equatable {
    let base: URL
    let code: String
    let certificate: String?

    static func parse(_ raw: String) throws -> PairLink {
        let invalid = ProtocolError(message: "Check the link or generate a new code on your PC.")
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard text.utf8.count <= 2048, let c = URLComponents(string: text) else { throw invalid }
        let base: URL
        let code: String
        var certificate: String?
        if c.scheme == "ifruit", c.host == "pair", text.hasPrefix("ifruit://pair?"),
           c.fragment == nil, let items = c.queryItems {
            var fields = [String: String]()
            for item in items {
                guard ["host", "cert", "code"].contains(item.name), fields[item.name] == nil,
                      let value = item.value else { throw invalid }
                fields[item.name] = value
            }
            guard let target = fields["host"], let ticket = fields["code"] else { throw invalid }
            base = try Pairing.endpoint(target, exact: true)
            code = ticket
            if let fingerprint = fields["cert"] {
                guard base.scheme == "https", Pairing.privateHost(base.host ?? ""), lowerHex(fingerprint, count: 64) else { throw invalid }
                certificate = fingerprint
            }
        } else if c.path == "/setup", c.query == nil, let ticket = c.fragment,
                  text.hasSuffix("/setup#" + ticket) {
            base = try Pairing.endpoint(String(text.dropLast(7 + ticket.count)), exact: true)
            code = ticket
        } else {
            throw invalid
        }
        guard lowerHex(code, count: 32) else { throw invalid }
        return PairLink(base: base, code: code, certificate: certificate)
    }

    func request() -> URLRequest {
        var request = URLRequest(url: base.appendingPathComponent("pair"), timeoutInterval: 5)
        request.httpMethod = "POST"
        request.setValue("Pair " + code, forHTTPHeaderField: "Authorization")
        if certificate != nil { request.setValue("iPhone", forHTTPHeaderField: "X-iFruit-Device") }
        return request
    }

    func pairing(from data: Data) throws -> Pairing {
        struct Reply: Decodable { let token, pin: String; let port: Int; let deviceID: String? }
        guard data.count < 4096, let reply = try? JSONDecoder().decode(Reply.self, from: data),
              (1...65535).contains(reply.port), certificate == nil || base.port == reply.port,
              var c = URLComponents(url: base, resolvingAgainstBaseURL: false) else {
            throw ProtocolError(message: "The PC returned an invalid pairing.")
        }
        // Only older browser relays may return a different port on the same PC.
        c.port = reply.port
        guard let origin = c.url else { throw ProtocolError(message: "Invalid PC address.") }
        let pairing = Pairing(base: origin, token: reply.token, pin: reply.pin,
                              certificate: certificate, deviceID: reply.deviceID)
        try pairing.validate()
        return pairing
    }
}

struct Status: Decodable {
    let phone_visible, game_hooked, viewer, stowing, touch, view_only, scoped_input, frame_routes, camera, menu_touch, managed_app, back_only, landscape: Bool?
    let swipe_pages, tap_select: Bool?
    let app_controls: Int?
    let standby_notices, ws, call_handoff, confirm_touch: Bool?
    let story_call_audio_supported: Bool?
    let story_call: StoryCall?
    let phone_offer: PhoneOffer?
    let drive: DriveStatus?
    let ended_call_id: Int?
    let route_id: UInt32?
    let notice: Notice?
    struct Notice: Decodable { let id: Int; let kind: String; let name: String; let body: String? }
    struct PhoneOffer: Decodable {
        let id: Int?
        let app: String?
        let name: String?
        let remaining_ms: Double?
    }
    struct DriveStatus: Decodable {
        let vehicle: Bool?
        let remaining_ms: Double?
        let road_m: Double?
        let distance: Double?
        let turn: String?
    }
    var route: UInt32 { route_id ?? 0 }
    var ready: Bool { phone_visible == true && game_hooked == true && viewer != false && stowing != true && view_only != true && scoped_input == true && frame_routes == true && route > 0 }
    var canPage: Bool { swipe_pages == true || (menu_touch == true && tap_select != true && (app_controls ?? 0) == 0) }
    func allowsButton(_ btn: String) -> Bool {
        if back_only == true { return btn == "B" }
        switch btn {
        case "UP", "DOWN", "LEFT", "RIGHT", "A", "B": return true
        case "LB", "RB": return canPage
        default: return false
        }
    }
}

// Native host includes a stamped JPEG APP15 marker. Match the displayed frame to
// the current route before accepting input; never send an unstamped command.
enum JPEG {
    static let marker = Data([255,216,255,239,0,16,73,70,82,84,49,58])
    static func route(_ bytes: Data) -> UInt32 {
        guard bytes.count >= 22, bytes.prefix(12) == marker, bytes[bytes.startIndex+20] == 255,
              let hex = String(data: bytes.dropFirst(12).prefix(8), encoding: .ascii),
              hex.utf8.allSatisfy({ (48...57).contains($0) || (65...70).contains($0) }) else { return 0 }
        return UInt32(hex,radix:16) ?? 0
    }
}

struct MultipartParser {
    private var buffer = Data()
    private var length: Int?
    private let separator = Data([13,10,13,10])
    static let maxFrame = 4*1024*1024
    mutating func append(_ data: Data) throws -> [Data] {
        buffer.append(data)
        guard buffer.count <= Self.maxFrame + 128*1024 else { throw ProtocolError(message:"Video frame too large") }
        var frames: [Data] = []
        while true {
            if length == nil {
                guard let range = buffer.range(of: separator) else {
                    if buffer.count > 16*1024 { throw ProtocolError(message:"Invalid video header") }; break
                }
                guard range.lowerBound-buffer.startIndex <= 16*1024,
                      let head = String(data: buffer[..<range.lowerBound],encoding:.ascii) else { throw ProtocolError(message:"Invalid video header") }
                buffer.removeSubrange(..<range.upperBound)
                let lines = head.components(separatedBy:"\r\n")
                let sizes = lines.compactMap { line -> Int? in
                    let p = line.split(separator:":",maxSplits:1)
                    guard p.count == 2, p[0].lowercased() == "content-length" else { return nil }
                    return Int(p[1].trimmingCharacters(in:.whitespaces))
                }
                guard sizes.count == 1, let size = sizes.first, (1...Self.maxFrame).contains(size) else { throw ProtocolError(message:"Invalid image size") }
                length = size
            }
            guard let size = length, buffer.count >= size else { break }
            let jpeg = Data(buffer.prefix(size)); buffer.removeFirst(size); length = nil
            if jpeg.starts(with:[255,216]), jpeg.suffix(2) == Data([255,217]) { frames.append(jpeg) }
        }
        return frames
    }
}
