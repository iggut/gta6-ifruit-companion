// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import Network

/// Bounded Apple Network.framework Bonjour browser for `_ifruit._tcp` (P1).
/// Excluded from portable SwiftPM CI (`Package.swift`).
final class LanBrowser {
    static func discoverOnce(timeout: TimeInterval = 2.8) async -> [DiscoveredHost] {
        await withCheckedContinuation { continuation in
            let queue = DispatchQueue(label: "com.gta6.ifruit.bonjour")
            let lock = NSLock()
            var finished = false
            var found: [String: DiscoveredHost] = [:]
            let descriptor = NWBrowser.Descriptor.bonjourWithTXTRecord(type: LanDiscovery.serviceType, domain: nil)
            let browser = NWBrowser(for: descriptor, using: NWParameters.tcp)

            func finish() {
                lock.lock()
                if finished {
                    lock.unlock()
                    return
                }
                finished = true
                let results = Array(found.values)
                lock.unlock()
                browser.cancel()
                continuation.resume(returning: results)
            }

            browser.browseResultsChangedHandler = { results, _ in
                for result in results {
                    guard case .bonjour(let txtRecord) = result.metadata else { continue }
                    let dict = txtRecord.dictionary
                    let connection = NWConnection(to: result.endpoint, using: .tcp)
                    let key = String(describing: result.endpoint)
                    connection.stateUpdateHandler = { state in
                        switch state {
                        case .ready:
                            if let path = connection.currentPath,
                               let remote = path.remoteEndpoint,
                               case .hostPort(let host, _) = remote,
                               case .ipv4(let v4) = host {
                                let ip = "\(v4.rawValue[0]).\(v4.rawValue[1]).\(v4.rawValue[2]).\(v4.rawValue[3])"
                                if let parsed = LanDiscovery.parseTxt(hostIP: ip, txt: dict) {
                                    lock.lock()
                                    found[key] = parsed
                                    lock.unlock()
                                }
                            }
                            connection.cancel()
                        case .failed, .cancelled:
                            break
                        default:
                            break
                        }
                    }
                    connection.start(queue: queue)
                    queue.asyncAfter(deadline: .now() + 0.8) { connection.cancel() }
                }
            }
            browser.start(queue: queue)
            queue.asyncAfter(deadline: .now() + timeout) { finish() }
        }
    }
}
