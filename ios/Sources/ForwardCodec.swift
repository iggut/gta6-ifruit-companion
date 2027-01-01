// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation

public enum ForwardVideoCodec: UInt8, Equatable {
    case jpeg = 0
    case h264 = 1
}

public enum IfcaAudioCodec: UInt8, Equatable {
    case pcm16 = 0
    case opus = 1
}

public enum Ifv1Error: Error, Equatable {
    case truncated
    case badMagic
    case unknownCodec(UInt8)
    case invalidLength(UInt32)
}

public struct Ifv1Header: Equatable {
    public static let headerLength = 24
    public static let maxPayload = 2 << 20
    public static let flagKeyframe: UInt16 = 1 << 0
    public static let flagAnnexB: UInt16 = 1 << 1
    public static let flagCameraMode: UInt16 = 1 << 2
    public static let videoHeader = "X-iFruit-Video"
    public static let modeAvc = "avc-v1"
    public static let modeJpeg = "jpeg-v1"

    public let flags: UInt16
    public let codec: ForwardVideoCodec
    public let routeId: UInt32
    public let ptsUs: UInt64
    public let payloadLen: UInt32

    public init(flags: UInt16, codec: ForwardVideoCodec, routeId: UInt32, ptsUs: UInt64, payloadLen: UInt32) {
        self.flags = flags
        self.codec = codec
        self.routeId = routeId
        self.ptsUs = ptsUs
        self.payloadLen = payloadLen
    }

    public var isKeyframe: Bool {
        (flags & Self.flagKeyframe) != 0
    }
}

public enum ForwardCodecContract {
    public static let ifcaFlagSpeechActive: UInt16 = 1 << 0
    public static let ifcaFlagCodecOpus: UInt16 = 1 << 1

    public static func parseIfv1Header(_ data: Data) throws -> Ifv1Header {
        guard data.count >= Ifv1Header.headerLength else {
            throw Ifv1Error.truncated
        }
        let bytes = [UInt8](data.prefix(Ifv1Header.headerLength))
        guard bytes[0] == 0x49, bytes[1] == 0x46, bytes[2] == 0x56, bytes[3] == 0x31 else {
            throw Ifv1Error.badMagic
        }
        let flags = UInt16(bytes[4]) | (UInt16(bytes[5]) << 8)
        guard let codec = ForwardVideoCodec(rawValue: bytes[6]) else {
            throw Ifv1Error.unknownCodec(bytes[6])
        }
        let routeId = UInt32(bytes[8]) | (UInt32(bytes[9]) << 8) | (UInt32(bytes[10]) << 16) | (UInt32(bytes[11]) << 24)
        var ptsUs: UInt64 = 0
        for i in 0..<8 {
            ptsUs |= UInt64(bytes[12 + i]) << UInt64(i * 8)
        }
        let payloadLen = UInt32(bytes[20]) | (UInt32(bytes[21]) << 8) | (UInt32(bytes[22]) << 16) | (UInt32(bytes[23]) << 24)
        guard payloadLen > 0, Int(payloadLen) <= Ifv1Header.maxPayload else {
            throw Ifv1Error.invalidLength(payloadLen)
        }
        return Ifv1Header(flags: flags, codec: codec, routeId: routeId, ptsUs: ptsUs, payloadLen: payloadLen)
    }

    public static func encodeIfv1Packet(header: Ifv1Header, payload: Data) throws -> Data {
        guard !payload.isEmpty, payload.count <= Ifv1Header.maxPayload else {
            throw Ifv1Error.invalidLength(UInt32(truncatingIfNeeded: payload.count))
        }
        let len = UInt32(payload.count)
        var out = Data(capacity: Ifv1Header.headerLength + payload.count)
        out.append(contentsOf: [0x49, 0x46, 0x56, 0x31])
        out.append(UInt8(header.flags & 0xff))
        out.append(UInt8((header.flags >> 8) & 0xff))
        out.append(header.codec.rawValue)
        out.append(0)
        for shift in stride(from: 0, through: 24, by: 8) {
            out.append(UInt8((header.routeId >> UInt32(shift)) & 0xff))
        }
        for shift in stride(from: 0, through: 56, by: 8) {
            out.append(UInt8((header.ptsUs >> UInt64(shift)) & 0xff))
        }
        for shift in stride(from: 0, through: 24, by: 8) {
            out.append(UInt8((len >> UInt32(shift)) & 0xff))
        }
        out.append(payload)
        return out
    }

    public static func decodeIfv1Packet(_ packet: Data) throws -> (Ifv1Header, Data) {
        let header = try parseIfv1Header(packet)
        let end = Ifv1Header.headerLength + Int(header.payloadLen)
        guard packet.count >= end else {
            throw Ifv1Error.truncated
        }
        let start = packet.index(packet.startIndex, offsetBy: Ifv1Header.headerLength)
        let stop = packet.index(packet.startIndex, offsetBy: end)
        return (header, packet[start..<stop])
    }

    public static func requestHeaders(preferAvc: Bool) -> [String: String] {
        if preferAvc {
            return [
                "Accept": "application/octet-stream",
                Ifv1Header.videoHeader: Ifv1Header.modeAvc,
            ]
        }
        return [
            "Accept": "multipart/x-mixed-replace",
            Ifv1Header.videoHeader: Ifv1Header.modeJpeg,
        ]
    }

    public static func audioCodec(fromIfcaFlags flags: UInt16) -> IfcaAudioCodec {
        (flags & ifcaFlagCodecOpus) != 0 ? .opus : .pcm16
    }

    public static func encodeIfcaFlags(speechActive: Bool, codec: IfcaAudioCodec) -> UInt16 {
        var flags: UInt16 = 0
        if speechActive { flags |= ifcaFlagSpeechActive }
        if codec == .opus { flags |= ifcaFlagCodecOpus }
        return flags
    }
}

public struct ForwardDecoderState {
    private let maxErrors: Int
    private var awaitingKeyframe = true
    private var consecutiveErrors = 0
    public private(set) var fellBackToJpeg = false

    public init(maxErrors: Int = 3) {
        self.maxErrors = max(1, maxErrors)
    }

    public mutating func onPacketLoss() {
        awaitingKeyframe = true
    }

    public mutating func onDecodeError() {
        awaitingKeyframe = true
        consecutiveErrors += 1
        if consecutiveErrors >= maxErrors {
            fellBackToJpeg = true
        }
    }

    public mutating func onDecodeSuccess() {
        consecutiveErrors = 0
    }

    public mutating func shouldDecode(_ header: Ifv1Header) -> Bool {
        if fellBackToJpeg { return false }
        if header.codec == .jpeg { return true }
        if header.isKeyframe {
            awaitingKeyframe = false
            return true
        }
        return !awaitingKeyframe
    }
}
