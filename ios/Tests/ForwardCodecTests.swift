// SPDX-License-Identifier: GPL-3.0-or-later
import Foundation
import XCTest
@testable import iFruitCompanion

final class ForwardCodecTests: XCTestCase {
    func testIfv1RoundTripAndRejections() throws {
        let hdr = Ifv1Header(
            flags: Ifv1Header.flagKeyframe | Ifv1Header.flagAnnexB | Ifv1Header.flagCameraMode,
            codec: .h264,
            routeId: 42,
            ptsUs: 987_654,
            payloadLen: 0
        )
        let payload = Data([0x00, 0x00, 0x00, 0x01, 0x65, 0x88])
        let packet = try ForwardCodecContract.encodeIfv1Packet(header: hdr, payload: payload)
        let (decoded, body) = try ForwardCodecContract.decodeIfv1Packet(packet)
        XCTAssertTrue(decoded.isKeyframe)
        XCTAssertEqual(decoded.codec, .h264)
        XCTAssertEqual(decoded.routeId, 42)
        XCTAssertEqual(decoded.ptsUs, 987_654)
        XCTAssertEqual(body, payload)

        XCTAssertThrowsError(try ForwardCodecContract.decodeIfv1Packet(packet.prefix(10)))
        var badMagic = packet
        badMagic[0] = 0x58
        XCTAssertThrowsError(try ForwardCodecContract.parseIfv1Header(badMagic))
        var badCodec = packet
        badCodec[6] = 9
        XCTAssertThrowsError(try ForwardCodecContract.parseIfv1Header(badCodec))
    }

    func testDecoderStateKeyframeGatingAndFallback() {
        var state = ForwardDecoderState(maxErrors: 3)
        let p = Ifv1Header(flags: Ifv1Header.flagAnnexB, codec: .h264, routeId: 1, ptsUs: 100, payloadLen: 8)
        let idr = Ifv1Header(flags: Ifv1Header.flagAnnexB | Ifv1Header.flagKeyframe, codec: .h264, routeId: 1, ptsUs: 200, payloadLen: 32)
        XCTAssertFalse(state.shouldDecode(p))
        XCTAssertTrue(state.shouldDecode(idr))
        XCTAssertTrue(state.shouldDecode(p))
        state.onPacketLoss()
        XCTAssertFalse(state.shouldDecode(p))
        state.onDecodeError()
        state.onDecodeError()
        XCTAssertFalse(state.fellBackToJpeg)
        state.onDecodeError()
        XCTAssertTrue(state.fellBackToJpeg)
        XCTAssertFalse(state.shouldDecode(idr))
    }

    func testRequestHeadersAndIfcaV2Flags() {
        XCTAssertEqual(ForwardCodecContract.requestHeaders(preferAvc: true)[Ifv1Header.videoHeader], "avc-v1")
        XCTAssertEqual(ForwardCodecContract.requestHeaders(preferAvc: false)[Ifv1Header.videoHeader], "jpeg-v1")
        XCTAssertEqual(ForwardCodecContract.audioCodec(fromIfcaFlags: 0), .pcm16)
        let opusFlags = ForwardCodecContract.encodeIfcaFlags(speechActive: true, codec: .opus)
        XCTAssertEqual(ForwardCodecContract.audioCodec(fromIfcaFlags: opusFlags), .opus)
    }
}
