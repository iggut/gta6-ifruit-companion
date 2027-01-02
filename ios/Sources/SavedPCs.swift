// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

struct SavedPC: Codable, Identifiable {
    let id: UUID
    var name: String
    var pairing: Pairing
}

// Keep selection and credentials together in one device-only Keychain item.
// Different runners may use the same host, port and even certificate.
struct SavedPCs: Codable {
    private(set) var entries: [SavedPC] = []
    private(set) var selected: UUID?

    var current: Pairing? { entries.first { $0.id == selected }?.pairing }

    mutating func select(_ pairing: Pairing) throws {
        try pairing.validate()
        if let match = entries.first(where: { $0.pairing == pairing }) {
            selected = match.id
            return
        }
        let host = pairing.base.host ?? "PC"
        var name = host
        var suffix = 2
        while entries.contains(where: { $0.name == name }) {
            name = host + " (\(suffix))"
            suffix += 1
        }
        let pc = SavedPC(id: UUID(), name: name, pairing: pairing)
        entries.append(pc)
        selected = pc.id
    }

    mutating func rename(_ id: UUID, to value: String) throws {
        let name = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let index = entries.firstIndex(where: { $0.id == id }),
              !name.isEmpty, name.count <= 64,
              name.rangeOfCharacter(from: .controlCharacters) == nil else {
            throw ProtocolError(message: "Choose a name of 1 to 64 characters.")
        }
        entries[index].name = name
    }

    mutating func forget(_ id: UUID) {
        entries.removeAll { $0.id == id }
        if selected == id { selected = nil }
    }

    mutating func recordSPKI(_ id: UUID, spki: String) {
        guard let index = entries.firstIndex(where: { $0.id == id }),
              LanDiscovery.isValidSHA256Hex(spki),
              entries[index].pairing.spkiFingerprint != spki else { return }
        entries[index].pairing.spkiFingerprint = spki
    }

    // A connection may learn the relay key after its initial Pairing snapshot.
    // Build a candidate from the current profile without committing it before the probe.
    func recoveryCandidate(for id: UUID, among hosts: [DiscoveredHost]) -> Pairing? {
        guard selected == id, var candidate = current,
              LanDiscovery.isLanAutoDiscoverable(candidate.base) else { return nil }
        let identity = SavedEndpointIdentity(
            isHTTPS: true, certFingerprintSHA256: candidate.certificate ?? "",
            spkiFingerprintSHA256: candidate.spkiFingerprint ?? "", hostID: candidate.hostID ?? ""
        )
        guard let match = LanDiscovery.resolve(saved: identity, candidates: hosts),
              match.url != candidate.base || match.requiresCertRotation else { return nil }
        candidate.base = match.url
        candidate.certificate = match.leafCertFingerprint
        if !match.spkiFingerprint.isEmpty { candidate.spkiFingerprint = match.spkiFingerprint }
        if !match.hostID.isEmpty { candidate.hostID = match.hostID }
        return candidate
    }

    mutating func updateRecoveredHost(_ id: UUID, newBase: URL, newCertificate: String,
                                      spki: String, hostID: String) throws {
        guard let index = entries.firstIndex(where: { $0.id == id }),
              LanDiscovery.isLanAutoDiscoverable(newBase),
              LanDiscovery.isValidSHA256Hex(newCertificate) else {
            throw ProtocolError(message: "Invalid recovered PC endpoint.")
        }
        var updated = entries[index].pairing
        updated.base = newBase
        updated.certificate = newCertificate
        if LanDiscovery.isValidSHA256Hex(spki) { updated.spkiFingerprint = spki }
        if !hostID.isEmpty && hostID.count <= 32 { updated.hostID = hostID }
        try updated.validate()
        entries[index].pairing = updated
    }

    static func read(_ data: Data) throws -> Self {
        let decoder = JSONDecoder()
        if let legacy = try? decoder.decode(Pairing.self, from: data) {
            var saved = Self()
            try saved.select(legacy)
            return saved
        }
        let saved = try decoder.decode(Self.self, from: data)
        guard Set(saved.entries.map(\.id)).count == saved.entries.count,
              saved.selected == nil || saved.current != nil else {
            throw ProtocolError(message: "Could not identify the saved PC.")
        }
        for pc in saved.entries { try pc.pairing.validate() }
        return saved
    }
}
