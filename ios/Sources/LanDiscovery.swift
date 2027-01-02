// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

public struct DiscoveredHost: Codable, Equatable, Sendable {
    public let hostIP: String
    public let runner: String
    public let tlsPort: Int
    public let httpPort: Int
    public let certFingerprintSHA256: String
    public let pubFingerprintSHA256: String
    public let hostID: String

    public init(hostIP: String, runner: String, tlsPort: Int, httpPort: Int,
                certFingerprintSHA256: String, pubFingerprintSHA256: String = "", hostID: String) {
        self.hostIP = hostIP
        self.runner = runner
        self.tlsPort = tlsPort
        self.httpPort = httpPort
        self.certFingerprintSHA256 = certFingerprintSHA256
        self.pubFingerprintSHA256 = pubFingerprintSHA256
        self.hostID = hostID
    }
}

public struct SavedEndpointIdentity: Codable, Equatable, Sendable {
    public let isHTTPS: Bool
    public let certFingerprintSHA256: String
    public let spkiFingerprintSHA256: String
    public let hostID: String

    public init(isHTTPS: Bool, certFingerprintSHA256: String,
                spkiFingerprintSHA256: String = "", hostID: String) {
        self.isHTTPS = isHTTPS
        self.certFingerprintSHA256 = certFingerprintSHA256
        self.spkiFingerprintSHA256 = spkiFingerprintSHA256
        self.hostID = hostID
    }
}

public struct LanDiscoveryResolution: Equatable, Sendable {
    public let url: URL
    public let leafCertFingerprint: String
    public let spkiFingerprint: String
    public let hostID: String
    public let requiresCertRotation: Bool
}

public enum LanDiscovery {
    public static let serviceType = "_ifruit._tcp"
    public static let protocolVersion = 1
    private static let forbiddenKeys: Set<String> = [
        "token", "pin", "auth", "secret", "code", "key", "password", "ticket"
    ]

    public static func isPrivateLANIPv4(_ ip: String) -> Bool {
        let parts = ip.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 4 else { return false }
        var octets: [Int] = []
        for part in parts {
            guard !part.isEmpty, part.count <= 3, let n = Int(part), (0...255).contains(n) else {
                return false
            }
            octets.append(n)
        }
        if octets[0] == 10 { return true }
        if octets[0] == 172 && (16...31).contains(octets[1]) { return true }
        if octets[0] == 192 && octets[1] == 168 { return true }
        return octets[0] == 169 && octets[1] == 254
    }

    public static func isLanAutoDiscoverable(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "https",
              let host = url.host, isPrivateLANIPv4(host),
              let port = url.port, (1...65535).contains(port) else {
            return false
        }
        return true
    }

    public static func isValidSHA256Hex(_ value: String) -> Bool {
        guard value.count == 64 else { return false }
        return value.utf8.allSatisfy { byte in
            (byte >= 48 && byte <= 57) || (byte >= 97 && byte <= 102)
        }
    }

    private static func constantTimeEqual(_ a: String, _ b: String) -> Bool {
        let ab = Array(a.utf8)
        let bb = Array(b.utf8)
        guard ab.count == bb.count else { return false }
        var diff: UInt8 = 0
        for i in 0..<ab.count {
            diff |= ab[i] ^ bb[i]
        }
        return diff == 0
    }

    public static func parseTxt(hostIP: String, txt: [String: String]) -> DiscoveredHost? {
        guard isPrivateLANIPv4(hostIP) else { return nil }
        for key in txt.keys {
            if forbiddenKeys.contains(key.lowercased().trimmingCharacters(in: .whitespaces)) {
                return nil
            }
        }
        guard txt["v"] == String(protocolVersion),
              let runner = txt["runner"],
              ["pengvin", "vodka", "unknown"].contains(runner) else {
            return nil
        }
        let tlsPort = txt["tls_port"].flatMap { Int($0.trimmingCharacters(in: .whitespaces)) } ?? 0
        let httpPort = txt["http_port"].flatMap { Int($0.trimmingCharacters(in: .whitespaces)) } ?? 0
        guard (0...65535).contains(tlsPort), (0...65535).contains(httpPort), (tlsPort > 0 || httpPort > 0) else {
            return nil
        }
        let fp = (txt["cert_fp"] ?? "").trimmingCharacters(in: .whitespaces)
        if tlsPort > 0 && !isValidSHA256Hex(fp) { return nil }
        if !fp.isEmpty && !isValidSHA256Hex(fp) { return nil }
        let pubFP = (txt["pub_fp"] ?? "").trimmingCharacters(in: .whitespaces)
        if !pubFP.isEmpty && !isValidSHA256Hex(pubFP) { return nil }
        guard let hostID = txt["host_id"], !hostID.isEmpty, hostID.count <= 32 else {
            return nil
        }
        return DiscoveredHost(
            hostIP: hostIP.trimmingCharacters(in: .whitespacesAndNewlines),
            runner: runner,
            tlsPort: tlsPort,
            httpPort: httpPort,
            certFingerprintSHA256: fp,
            pubFingerprintSHA256: pubFP,
            hostID: hostID
        )
    }

    public static func resolve(saved: SavedEndpointIdentity, candidates: [DiscoveredHost]) -> LanDiscoveryResolution? {
        guard saved.isHTTPS else { return nil }
        let hasLeaf = isValidSHA256Hex(saved.certFingerprintSHA256)
        let hasSPKI = isValidSHA256Hex(saved.spkiFingerprintSHA256)
        guard hasLeaf || hasSPKI else { return nil }

        // First pass: exact leaf certificate fingerprint match.
        if hasLeaf {
            var fallback: DiscoveredHost?
            for host in candidates {
                guard isPrivateLANIPv4(host.hostIP), host.tlsPort > 0,
                      isValidSHA256Hex(host.certFingerprintSHA256) else { continue }
                if constantTimeEqual(saved.certFingerprintSHA256, host.certFingerprintSHA256) {
                    let spki = isValidSHA256Hex(host.pubFingerprintSHA256)
                        ? host.pubFingerprintSHA256 : saved.spkiFingerprintSHA256
                    if !saved.hostID.isEmpty && saved.hostID == host.hostID,
                       let url = URL(string: "https://\(host.hostIP):\(host.tlsPort)") {
                        return LanDiscoveryResolution(url: url, leafCertFingerprint: host.certFingerprintSHA256,
                                                      spkiFingerprint: spki, hostID: host.hostID,
                                                      requiresCertRotation: false)
                    }
                    if fallback == nil { fallback = host }
                }
            }
            if let chosen = fallback, let url = URL(string: "https://\(chosen.hostIP):\(chosen.tlsPort)") {
                let spki = isValidSHA256Hex(chosen.pubFingerprintSHA256)
                    ? chosen.pubFingerprintSHA256 : saved.spkiFingerprintSHA256
                return LanDiscoveryResolution(url: url, leafCertFingerprint: chosen.certFingerprintSHA256,
                                              spkiFingerprint: spki, hostID: chosen.hostID,
                                              requiresCertRotation: false)
            }
        }

        // Second pass: SPKI key continuity across DHCP-triggered leaf re-signing.
        if hasSPKI {
            var fallback: DiscoveredHost?
            for host in candidates {
                guard isPrivateLANIPv4(host.hostIP), host.tlsPort > 0,
                      isValidSHA256Hex(host.certFingerprintSHA256),
                      isValidSHA256Hex(host.pubFingerprintSHA256) else { continue }
                if constantTimeEqual(saved.spkiFingerprintSHA256, host.pubFingerprintSHA256) {
                    if !saved.hostID.isEmpty && saved.hostID == host.hostID,
                       let url = URL(string: "https://\(host.hostIP):\(host.tlsPort)") {
                        return LanDiscoveryResolution(url: url, leafCertFingerprint: host.certFingerprintSHA256,
                                                      spkiFingerprint: saved.spkiFingerprintSHA256, hostID: host.hostID,
                                                      requiresCertRotation: true)
                    }
                    if fallback == nil { fallback = host }
                }
            }
            if let chosen = fallback, let url = URL(string: "https://\(chosen.hostIP):\(chosen.tlsPort)") {
                return LanDiscoveryResolution(url: url, leafCertFingerprint: chosen.certFingerprintSHA256,
                                              spkiFingerprint: saved.spkiFingerprintSHA256, hostID: chosen.hostID,
                                              requiresCertRotation: true)
            }
        }
        return nil
    }

    public static func match(saved: SavedEndpointIdentity, candidates: [DiscoveredHost]) -> URL? {
        resolve(saved: saved, candidates: candidates)?.url
    }
}
