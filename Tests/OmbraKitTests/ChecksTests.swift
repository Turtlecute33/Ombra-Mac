import Testing
@testable import OmbraKit

/// The vectors of the Android tests (`AddressesTest.kt`, `AccountNumberTest.kt`), except that private addresses are refused (N4).
@Suite nonisolated struct ChecksTests {
    @Test func aNumberWithItsCheckDigitIsGood() {
        for number in ["55550123456780554337", testAccount, "00000000000000000004", "99999999999999999995",
                       "5555 0123 4567 8055 4337", "5555 - 0123 - 4567 - 8055 - 4337", " 5555-0123 4567.8055/4337\n",
                       "۵۵۵۵۰۱۲۳۴۵۶۷۸۰۵۵۴۳۳۷"] {
            #expect(Checks.number(number) == nil, "\(number)")
        }
    }

    @Test func eachMistakeOfOneDigitIsFound() {
        let number = Array("55550123456780554337")
        for place in number.indices {
            for digit in "0123456789" where digit != number[place] {
                var wrong = number
                wrong[place] = digit
                #expect(Checks.number(String(wrong)) == .mistyped)
            }
            guard place > 0, number[place] != number[place - 1] else { continue }
            var swapped = number
            swapped.swapAt(place, place - 1)
            #expect(Checks.number(String(swapped)) == .mistyped)
        }
    }

    @Test func theLengthHasItsTexts() {
        #expect(Checks.number("") == .tooShort && Checks.number("5555012345678055433") == .tooShort)
        #expect(Checks.number("555501234567805543370") == .tooLong)
        #expect(NumberProblem.tooShort.text == "Account Number is too short (should be 20)")
        #expect(NumberProblem.tooLong.text == "Account Number is too long (should be 20)")
        #expect(NumberProblem.mistyped.text == "Mistyped Account Number")
    }

    @Test func theDigitsAreInGroupsOfFourWhileTheUserTypes() {
        #expect(Checks.grouped("") == "" && Checks.grouped("123") == "123" && Checks.grouped("1234") == "1234")
        #expect(Checks.grouped("12345") == "1234 - 5" && Checks.grouped("1234 - 5678") == "1234 - 5678")
        #expect(Checks.grouped("55550123456780554337") == "5555 - 0123 - 4567 - 8055 - 4337")
        // Digits of other scripts become ASCII. A number that is no digit does not count.
        #expect(Checks.grouped("۵۵۵۵ ٠١٢٣ ４５") == "5555 - 0123 - 45" && Checks.grouped("abc ½ Ⅳ") == "")
    }

    @Test(arguments: [
        ("9.9.9.9", nil), (" 1.1.1.1 ", nil), ("2620:fe::fe", nil), ("2001:0DB8:0000:0000:0000:0000:0000:0001", nil),
        ("::ffff:9.9.9.9", nil), ("64:ff9b::1.1.1.1", nil), ("1::", nil), ("223.255.255.255", nil), ("172.15.0.1", nil),
        ("172.32.0.1", nil), ("192.169.0.1", nil),
        ("127.0.0.53", DNSProblem.loopback), ("::1", .loopback), ("::ffff:127.0.0.1", .loopback),
        ("0.0.0.0", .unspecified), ("::", .unspecified), ("::ffff:0.0.0.0", .unspecified), ("255.255.255.255", .unspecified),
        ("224.0.0.251", .multicast), ("239.255.255.250", .multicast), ("ff02::fb", .multicast),
        ("10.0.0.1", .private), ("192.168.1.1", .private), ("172.16.0.1", .private), ("172.31.255.255", .private),
        ("169.254.1.1", .private), ("fd00::1", .private), ("fe80::1", .private), ("::ffff:10.0.0.1", .private),
        ("2001:db8::1", .duplicate), ("2001:DB8:0:0::1", .duplicate), ("192.0.2.53", .duplicate),
        ("::ffff:192.0.2.53", .duplicate),
    ] as [(String, DNSProblem?)])
    func onlyAPublicAddressCanAnswer(text: String, problem: DNSProblem?) {
        #expect(Checks.dns(text, in: text == "2001:0DB8:0000:0000:0000:0000:0000:0001" ? [] : ["2001:db8::1", "192.0.2.53"]) == problem)
    }

    @Test(arguments: [
        "dns.quad9.net", "", "1.1.1", "1.1.1.1.1", "256.1.1.1", "01.1.1.1", "1.1.1.-1", "1.1.1.1/32", "1.1.1.1:53", "fe80::1%en0",
        "1::2::3", ":::", ":1:2:3:4:5:6:7", "1:2:3:4:5:6:7", "1:2:3:4:5:6:7:8:9", "12345::1", "-1::", "+1::", "g::1", "1.2.3.4::1",
        "[2620:fe::fe]",
    ])
    func aNameIsNoDNSServer(text: String) { #expect(Checks.dns(text, in: []) == .notAnAddress) }

    @Test func eachDNSProblemHasItsText() {
        #expect(DNSProblem.allCases.map(\.text) == [
            "Enter an IP address, not a name", "This address is this Mac itself", "This address points to no server",
            "A multicast address cannot be a DNS server", "This server is in the list already",
            "A server on your local network cannot answer through the VPN",
        ])
    }

    @Test func aHostNameFollowsRFC1123() {
        for good in ["example.com", "cdn.example.org", "a-b.example.co.uk", "EXAMPLE.com", "example.com."] {
            #expect(Checks.isHostName(good), "\(good)")
        }
        let long = String(repeating: "a", count: 60) + "."
        for bad in ["", "localhost", "1.1.1.1", "-a.example.com", "a-.example.com", "a_b.example.com", "example..com",
                    "https://example.com", "example.com/path", String(repeating: "a", count: 64) + ".com",
                    String(repeating: long, count: 5) + "com", "bücher.example"] {
            #expect(!Checks.isHostName(bad), "\(bad)")
        }
    }
}
