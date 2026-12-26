import Testing
@testable import OmbraKit

/// DESIGN §7.4.5 and UI 4.2.
@Suite nonisolated struct TrafficTests {
    static func answer(_ ms: Int, up: Int = 0, down: Int = 0, connection: String? = "a", latency: Int? = 28) -> DaemonMessage {
        DaemonMessage(connection: connection, ms: ms, up: up, down: down, latencyMs: latency)
    }

    @Test func theRateIsTheDifferenceOfTwoAnswers() throws {
        let first = Self.answer(1000, up: 100, down: 5000)
        let start = try #require(Traffic(first, after: nil))
        // A dash until a rate exists.
        #expect(start.up == nil && start.down == nil && !start.isUpActive && !start.isDownActive)
        #expect(start.latency == "28 ms" && start.session == "00:00:01")
        let next = try #require(Traffic(Self.answer(3000, up: 20_098, down: 2_405_000, latency: nil), after: first))
        #expect(next.up == "9.9 KB/s" && !next.isUpActive && next.down == "1.2 MB/s" && next.isDownActive)
        #expect(next.latency == nil && next.session == "00:00:03")
        #expect(Traffic(Self.answer(2000, up: 10_100), after: first)?.isUpActive == true)
    }

    @Test func anotherConnectionOrAStoppedClockGivesZero() {
        let old = Self.answer(5000, up: 9000, down: 9000)
        for new in [Self.answer(6000, up: 90_000, down: 90_000, connection: "b"), Self.answer(5000, up: 90_000, down: 90_000),
                    Self.answer(4000, up: 90_000, down: 90_000), Self.answer(6000, up: 1, down: 1)] {
            let traffic = Traffic(new, after: old)
            #expect(traffic?.up == "0.0 B/s" && traffic?.down == "0.0 B/s" && traffic?.isDownActive == false)
        }
    }

    @Test func withoutAConnectionThereIsNoTraffic() {
        #expect(Traffic(nil, after: nil) == nil && Traffic(Self.answer(0, connection: nil), after: Self.answer(1000)) == nil)
        #expect(Traffic(DaemonMessage(error: .other), after: nil) == nil)
    }

    /// The units of the official app (MS-29).
    @Test(arguments: [
        (0, "0.0 B/s"), (99, "99.0 B/s"), (100, "0.1 KB/s"), (84_000, "84.0 KB/s"), (99_999, "99.9 KB/s"), (100_000, "100 KB/s"),
        (999_999, "999 KB/s"), (1_200_000, "1.2 MB/s"), (123_400_000, "123 MB/s"), (1_000_000_000, "1.0 GB/s"),
    ])
    func aRateHasADecimalUnit(bytes: Int, text: String) { #expect(Traffic.rate(bytes) == text) }

    @Test(arguments: [(0, "00:00:00"), (42_900, "00:00:42"), (759_000, "00:12:39"), (3_723_000, "01:02:03"),
                      (360_000_000, "100:00:00")])
    func theSessionHasHoursMinutesAndSeconds(ms: Int, text: String) {
        #expect(Traffic(Self.answer(ms), after: nil)?.session == text)
    }
}
