import XCTest
@testable import iFruitCompanion

final class ProtocolTests:XCTestCase {
    func testHostValidation() throws {
        XCTAssertEqual(try Pairing.endpoint("192.168.1.32").port,8768)
        XCTAssertThrowsError(try Pairing.endpoint("https://example.com"))
        XCTAssertThrowsError(try Pairing.endpoint("http://192.168.1.32:8768/other"))
        XCTAssertThrowsError(try Pairing.endpoint("http://user@192.168.1.32"))
    }
    func testPairLink() throws {
        let code=String(repeating:"a",count:32)
        let p=try PairLink.parse("http://192.168.1.32:8768/setup#"+code)
        XCTAssertEqual(p.code,code);XCTAssertEqual(p.base.port,8768)
        XCTAssertThrowsError(try PairLink.parse("http://8.8.8.8/setup#"+code))
    }
    func testRouteAndChunkedFrame() throws {
        let jpeg=JPEG.marker+Data("0000002A".utf8)+Data([255,217])
        XCTAssertEqual(JPEG.route(jpeg),42)
        XCTAssertEqual(JPEG.route(Data([255,216,255,217])),0)
        let wire=Data("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: \(jpeg.count)\r\n\r\n".utf8)+jpeg+Data("\r\n".utf8)
        var parser=MultipartParser()
        XCTAssertTrue(try parser.append(Data(wire.prefix(7))).isEmpty)
        XCTAssertEqual(try parser.append(Data(wire.dropFirst(7))),[jpeg])
    }
    func testRouteRequired() throws {
        let raw=Data("{\"phone_visible\":true,\"game_hooked\":true,\"viewer\":true,\"scoped_input\":true,\"frame_routes\":true,\"route_id\":42}".utf8)
        XCTAssertTrue(try JSONDecoder().decode(Status.self,from:raw).ready)
        let noRoute=Data("{\"phone_visible\":true,\"game_hooked\":true}".utf8)
        XCTAssertFalse(try JSONDecoder().decode(Status.self,from:noRoute).ready)
    }
}
