// SPDX-License-Identifier: GPL-3.0-or-later
// Based on NukaFR's iOS client. See ../NOTICE.md for changes.
import Foundation
import CryptoKit
import Security
import UIKit
import ImageIO

// Each channel gets a fresh session with the exact same origin and pin.
// Neither a redirection nor an HTTP authentication challenge may select a PC.
class RelayDelegate: NSObject, URLSessionTaskDelegate, @unchecked Sendable {
    private let base: URL
    private let certificate: String?
    private let spkiFingerprint: String?
    private let onVerifiedSPKI: ((String) -> Void)?

    // ASN.1 DER SubjectPublicKeyInfo header for an uncompressed P-256 EC public key.
    private static let p256SPKIPrefix = Data([
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
        0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00
    ])

    init(base: URL, certificate: String?, spkiFingerprint: String? = nil,
         onVerifiedSPKI: ((String) -> Void)? = nil) {
        self.base = base
        self.certificate = certificate
        self.spkiFingerprint = spkiFingerprint
        self.onVerifiedSPKI = onVerifiedSPKI
    }

    static func configuration() -> URLSessionConfiguration {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        config.urlCredentialStorage = nil
        config.httpCookieStorage = nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        return config
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let space = challenge.protectionSpace
        guard space.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              space.host == base.host, space.port == base.port, base.scheme == "https" else {
            completionHandler(.cancelAuthenticationChallenge, nil)
            return
        }
        guard let certificate else {
            completionHandler(.performDefaultHandling, nil)
            return
        }
        guard let trust = space.serverTrust,
              Self.verify(trust: trust, host: space.host, fingerprint: certificate,
                          spkiFingerprint: spkiFingerprint, onVerifiedSPKI: onVerifiedSPKI) else {
            completionHandler(.cancelAuthenticationChallenge, nil)
            return
        }
        completionHandler(.useCredential, URLCredential(trust: trust))
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        urlSession(session, didReceive: challenge, completionHandler: completionHandler)
    }

    static func spkiSHA256(for leaf: SecCertificate) -> String? {
        guard let key = SecCertificateCopyKey(leaf),
              let raw = SecKeyCopyExternalRepresentation(key, nil) as Data?,
              raw.count == 65, raw.first == 0x04 else {
            return nil
        }
        var spki = Data()
        spki.append(p256SPKIPrefix)
        spki.append(raw)
        return SHA256.hash(data: spki).map { String(format: "%02x", $0) }.joined()
    }

    static func verify(trust: SecTrust, host: String, fingerprint: String,
                       spkiFingerprint: String? = nil,
                       onVerifiedSPKI: ((String) -> Void)? = nil) -> Bool {
        // The native relay advertises the SHA-256 of its leaf certificate, not a CA.
        guard SecTrustSetNetworkFetchAllowed(trust, false) == errSecSuccess,
              let certificates = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
              let leaf = certificates.first else { return false }
        let digest = SHA256.hash(data: SecCertificateCopyData(leaf) as Data)
            .map { String(format: "%02x", $0) }.joined()
        guard digest == fingerprint,
              SecTrustSetPolicies(trust, SecPolicyCreateSSL(true, host as CFString)) == errSecSuccess,
              SecTrustSetAnchorCertificates(trust, [leaf] as CFArray) == errSecSuccess,
              SecTrustSetAnchorCertificatesOnly(trust, true) == errSecSuccess,
              SecTrustEvaluateWithError(trust, nil) else { return false }
        let observed = spkiSHA256(for: leaf)
        if let expected = spkiFingerprint, !expected.isEmpty {
            guard observed == expected else { return false }
        }
        if let observed { onVerifiedSPKI?(observed) }
        return true
    }
}

struct PairingRejected: Error {}

final class API {
    private let pairing: Pairing
    private let session: URLSession

    init(_ pairing: Pairing, onVerifiedSPKI: ((String) -> Void)? = nil) {
        self.pairing = pairing
        let delegate = RelayDelegate(base: pairing.base, certificate: pairing.certificate,
                                     spkiFingerprint: pairing.spkiFingerprint,
                                     onVerifiedSPKI: onVerifiedSPKI)
        session = URLSession(configuration: RelayDelegate.configuration(), delegate: delegate, delegateQueue: nil)
    }

    deinit { session.invalidateAndCancel() }

    func status() async throws -> Status {
        let (data, response) = try await session.data(for: pairing.request("/api/status"))
        let code = (response as? HTTPURLResponse)?.statusCode
        if code == 401 || code == 403 { throw PairingRejected() }
        guard code == 200, data.count <= 256 * 1024 else {
            throw ProtocolError(message: "The PC is not ready. Check that the game is running.")
        }
        return try JSONDecoder().decode(Status.self, from: data)
    }

    func portrait(key: String) async throws -> UIImage? {
        let request = try pairing.request("/api/handset", query: [URLQueryItem(name: "key", value: key)])
        let (data, response) = try await session.data(for: request)
        guard (response as? HTTPURLResponse)?.statusCode == 200, data.count <= 1024 * 1024 else { return nil }
        return UIImage(data: data)
    }

    static func redeem(_ link: PairLink) async throws -> Pairing {
        let delegate = RelayDelegate(base: link.base, certificate: link.certificate)
        let session = URLSession(configuration: RelayDelegate.configuration(), delegate: delegate, delegateQueue: nil)
        defer { session.invalidateAndCancel() }
        let (data, response) = try await session.data(for: link.request())
        guard (response as? HTTPURLResponse)?.statusCode == 200 else {
            throw ProtocolError(message: "Pairing refused. Request a new code on your PC.")
        }
        return try link.pairing(from: data)
    }
}

// Credentials never leave the device except in headers to the explicitly selected host.
struct Vault {
    static let standard = Vault(service: "com.gta6.ifruit.ios")
    private let query: [String: Any]

    init(service: String) {
        query = [kSecClass as String: kSecClassGenericPassword,
                 kSecAttrService as String: service,
                 kSecAttrAccount as String: "pairing"]
    }

    func save(_ saved: SavedPCs) throws {
        if saved.entries.isEmpty {
            try clear()
            return
        }
        try write(JSONEncoder().encode(saved))
    }

    func write(_ data: Data) throws {
        _ = try SavedPCs.read(data)
        let changes = [kSecValueData as String: data]
        let updated = SecItemUpdate(query as CFDictionary, changes as CFDictionary)
        if updated == errSecItemNotFound {
            var item = query
            item[kSecValueData as String] = data
            item[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            guard SecItemAdd(item as CFDictionary, nil) == errSecSuccess else {
                throw ProtocolError(message: "Could not save this pairing to Keychain.")
            }
        } else if updated != errSecSuccess {
            throw ProtocolError(message: "Could not update the saved pairing.")
        }
    }

    func load() throws -> SavedPCs {
        var lookup = query
        lookup[kSecReturnData as String] = true
        lookup[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(lookup as CFDictionary, &result)
        if status == errSecItemNotFound { return SavedPCs() }
        guard status == errSecSuccess, let data = result as? Data else {
            throw ProtocolError(message: "Could not read saved PCs. Unlock this iPhone and try again.")
        }
        return try SavedPCs.read(data)
    }

    func clear() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw ProtocolError(message: "Could not remove the saved pairing.")
        }
    }
}

struct VideoFrame {
    let image: UIImage
    let route: UInt32
    let stamp: TimeInterval
}

// URLSession handles TLS, HTTP chunking and cancellation. Some URLSession
// versions deliver each MIME part as a response; support both representations.
final class VideoStream: RelayDelegate, URLSessionDataDelegate, @unchecked Sendable {
    let onFrame: (VideoFrame)->Void
    let onEnd: ()->Void
    private var parser = MultipartParser()
    private var part: Data? = nil
    private var partLength: Int? = nil
    private var session: URLSession?
    private let queue = OperationQueue()
    init(pairing: Pairing, onFrame: @escaping(VideoFrame)->Void,onEnd:@escaping()->Void) { self.onFrame=onFrame;self.onEnd=onEnd;queue.maxConcurrentOperationCount=1;super.init(base: pairing.base, certificate: pairing.certificate) }
    func start(_ p: Pairing) throws {
        var r = try p.request("/stream"); r.timeoutInterval=6
        r.setValue("multipart/x-mixed-replace",forHTTPHeaderField:"Accept")
        let config = RelayDelegate.configuration(); config.timeoutIntervalForResource=86400
        let s=URLSession(configuration:config,delegate:self,delegateQueue:queue);session=s;s.dataTask(with:r).resume()
    }
    func stop() { session?.invalidateAndCancel();session=nil }

    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive response: URLResponse, completionHandler: @escaping(URLSession.ResponseDisposition)->Void) {
        guard let http=response as? HTTPURLResponse, http.statusCode == 200 else { completionHandler(.cancel);return }
        let mime = response.mimeType?.lowercased() ?? ""
        if mime == "image/jpeg" {
            if let old=part, !old.isEmpty { emit(old) }
            part=Data(); let n=response.expectedContentLength
            guard n <= Int64(MultipartParser.maxFrame) else { completionHandler(.cancel); return }
            partLength = n>0 ? Int(n) : nil
        } else if mime == "multipart/x-mixed-replace" { part=nil;partLength=nil }
        else { completionHandler(.cancel);return }
        completionHandler(.allow)
    }
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive data: Data) {
        if part != nil {
            part?.append(data)
            guard let p=part, p.count<=MultipartParser.maxFrame else { dataTask.cancel();return }
            if let n=partLength, p.count>=n { guard p.count==n else { dataTask.cancel();return }; emit(p);part=Data() }
        } else { do { if let last=try parser.append(data).last { emit(last) } } catch { dataTask.cancel() } }
    }
    private func emit(_ data:Data) {
        guard data.count>=4, data.starts(with:[255,216]), data.suffix(2)==Data([255,217]), let source=CGImageSourceCreateWithData(data as CFData,nil), let props=CGImageSourceCopyPropertiesAtIndex(source,0,nil) as? [CFString:Any], let w=props[kCGImagePropertyPixelWidth] as? Int, let h=props[kCGImagePropertyPixelHeight] as? Int, w>0,h>0,w<=4096,h<=4096,w*h<=4*1024*1024, let cg=CGImageSourceCreateImageAtIndex(source,0,[kCGImageSourceShouldCacheImmediately:true] as CFDictionary) else { return }
        onFrame(VideoFrame(image:UIImage(cgImage:cg),route:JPEG.route(data),stamp:ProcessInfo.processInfo.systemUptime))
    }
    func urlSession(_ session:URLSession,task:URLSessionTask,didCompleteWithError error:Error?) { onEnd();session.finishTasksAndInvalidate() }
}
