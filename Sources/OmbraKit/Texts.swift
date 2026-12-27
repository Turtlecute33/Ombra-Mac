import Foundation

/// The labels and the tooltips of the app, with the words of UI part 11: no view has a text of its own. A text that depends on a
/// state is not here: it is in the file that makes the state. A name is the key of the concept, or the label itself. {error}:
/// `Code.requestText`.
public nonisolated enum Texts {
    public static let appName = "Ombra"
    /// Of this app, for example "0.1.0". Empty in a program without an `Info.plist`.
    public static let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
    public static let independent = "Ombra is an independent, open-source app. Obscura does not make it and does not support it."

    // Buttons
    public static let cancel = "Cancel"
    public static let close = "Close"
    public static let connect = "Connect"
    public static let copy = "Copy"
    public static let disconnect = "Disconnect"
    public static let leakPreventionSettings = "Leak Prevention Settings…"
    public static let manageAccount = "Manage Account"
    public static let manageConfigurations = "Manage Configurations"
    public static let managePayments = "Manage Payments"
    public static let openLoginItems = "Open Login Items"
    public static let quickConnect = "Quick Connect"
    public static let quitAndDisconnect = "Quit and Disconnect"
    public static let refresh = "Refresh"
    public static let releases = "Releases"
    public static let saveDiagnostics = "Save Diagnostics…"
    /// The button of the row "Save Diagnostics…" in Help.
    public static let save = "Save…"
    public static let tryAgain = "Try Again"

    // Places
    public static let anotherServer = "Another Server"
    public static let anotherServerInCity = "Use Another Server in This City"
    public static let connected = "Connected"
    public static let fastest = "Fastest"
    public static let lastChosen = "Last chosen"
    public static let loadingLocations = "Loading Locations..."
    public static let moreLocations = "More Locations…"
    public static let pinned = "Pinned"
    public static let pinLocation = "Pin Location"
    public static let unpinLocation = "Unpin Location"

    // Session
    public static let checkConnection = "Check my Connection"
    public static let currentSession = "Current Session"
    public static let download = "Download"
    public static let noInternet = "No internet connection"
    public static let protocolName = "Protocol"
    public static let upload = "Upload"

    // Account number
    public static let copied = "Copied. The clipboard clears in a minute."
    public static let copyNumber = "Copy Account Number"
    /// Next to each button that opens a page with the number.
    public static let linkNote = """
        Opens obscura.com in your browser. The link holds your account number, so the browser history keeps it.
        """

    // Status menu and notifications
    public static let connectVia = "Connect via..."
    public static let openOmbra = "Open Ombra"
    public static let autoConnectFailedTitle = "Automatic connect failed"
    public static let autoConnectFailed = "Could not connect automatically at launch."
    public static let otherVPNTitle = "Ombra tunnel stopped"
    public static let otherVPN = "Another VPN app took over the connection."

    // Main menu and end of the app
    public static let menuAbout = "About Ombra"
    public static let menuSettings = "Settings…"
    public static let menuClose = "Close Window"
    public static let menuFind = "Find Location"
    public static let menuDark = "Use Dark Appearance"
    public static let menuLight = "Use Light Appearance"
    public static let menuVPN = "VPN"
    /// {choice}: `Places.choice`.
    public static func connectTo(_ choice: String) -> String { "Connect to \(choice)" }
    public static let menuEntry = "Choose Entry Relay…"
    public static let menuHelp = "Ombra Help"
    public static let quit = "Quit"
    public static let `continue` = "Continue"

    // Connection
    public static let routeMac = "This Mac"
    /// Above the place of a stop (UI 0.3), as in Ombra Android.
    public static let routeEntry = "Entry relay · sees your IP"
    public static let routeExit = "Exit · sees your traffic"
    public static let routeInternet = "Internet"
    public static let fastestDetail = "Ombra picks the best one when you connect"
    public static let anyCity = "Any city"
    public static let chosenLater = "Chosen when you connect"
    public static let details = "Connection details"
    public static let chooseEntryHelp = "The entry relay sees your IP address, not your traffic. Choose it (Command-E)"
    public static let chooseExitHelp = "The exit sees your traffic, not your IP address. Choose it"
    public static let anotherServerHelp = "Use another server in this city (Shift-Command-R)"
    public static let latency = "Latency"

    // Location
    public static let tabExit = "Exit"
    public static let tabEntry = "Entry relay"
    public static let search = "Search locations"
    public static let clearSearch = "Clear the search"
    public static let offlineReason = "Offline. Ombra needs a network with IPv4 to connect."
    public static let inUse = "In use"
    /// Of the place that the VPN connects to now, for VoiceOver: the row shows a spinner.
    public static let connecting = "Connecting"
    public static let securedBy = "Secured by"
    public static let node = "Node"
    public static let publicKey = "Public key"
    public static func compareKey(_ provider: String) -> String { "Compare the key on the page of \(provider)" }
    public static let relayAddress = "Relay address"
    public static func relayAddress(_ address: String, ports: [Int]) -> String {
        "\(address), \(ports.count == 1 ? "port" : "ports") \(ports.map(String.init).joined(separator: ", "))"
    }
    public static let transport = "Transport"
    public static let transportQuic = "WireGuard in QUIC"
    public static let transportUdp = "WireGuard over UDP"
    public static let transportTcp = "WireGuard in TCP/TLS"
    public static let ownKey = "Your public key"
    public static func anyServerIn(_ city: String) -> String { "Any server in \(city)" }
    public static func cities(_ n: Int) -> String { count(n, "city", "cities") }
    public static func servers(_ n: Int) -> String { count(n, "server") }
    public static func relays(_ n: Int) -> String { count(n, "relay") }
    public static func site(_ n: Int) -> String { "Data centre \(n)" }
    public static func tier(_ n: Int) -> String { "Tier \(n)" }
    public static let excluded = "Excluded by your hosting rules"
    public static let clickConnect = "Click to connect"
    public static let clickEntry = "Click to use this entry relay"
    public static func pin(_ city: String) -> String { "Pin \(city)" }
    public static func unpin(_ city: String) -> String { "Unpin \(city)" }
    public static func showCities(_ country: String) -> String { "Show the cities of \(country)" }
    public static func hideCities(_ country: String) -> String { "Hide the cities of \(country)" }
    public static func showServers(_ city: String) -> String { "Show the servers in \(city)" }
    public static func hideServers(_ city: String) -> String { "Hide the servers in \(city)" }
    public static func showRelays(_ city: String) -> String { "Show the relays in \(city)" }
    public static func hideRelays(_ city: String) -> String { "Hide the relays in \(city)" }
    public static let noMatch = "No locations found"
    public static let noServers = "No exit servers found"
    public static let fetchList = "Fetch list of exits"
    public static let loadingRelays = "Loading relays..."
    public static let noRelays = "Ombra has no relay list yet. Fastest always works."
    public static let loadList = "Load the list"
    public static let entryNote = """
        The entry relay sees your IP address, not your traffic. This is a setting for each connect, also for Quick Connect. A \
        change while connected reconnects at once.
        """

    // Settings
    /// The titles of the two cards of the overview (UI 0.6).
    public static let vpn = "VPN"
    public static let app = "App"
    public static let openAtLoginShort = "The menu bar icon is there after you log in"
    public static let autoConnectShort = "Ombra connects each time it starts"
    public static let advancedSummary = "WireGuard key, relay host"
    public static let helpSummary = "Trouble, diagnostics, speed test tips"
    public static let aboutSummary = "Version \(version), who sees what, licences"
    public static let openAtLogin = "Launch Ombra at login"
    public static let loginApproval = "macOS needs your approval."
    public static let loginFailed = "macOS did not accept the change. Add or remove Ombra in Login Items."
    public static let autoConnect = "Automatically connect at launch"

    // Settings, DNS
    public static let dns = "DNS Settings"
    public static let dnsHelp = "Learn more about DNS settings"
    public static let dnsObscura = "Use Obscura DNS"
    public static let block = "Block lists"
    public static let blockAds = "Ads"
    public static let blockTrackers = "Trackers"
    public static let blockMalware = "Malware"
    public static let blockGambling = "Gambling"
    public static let blockAdult = "Adult content"
    public static let blockSocial = "Social media"
    public static let blockNotNow = "The exit in use is not run by Mullvad, so the block lists do not apply now."
    public static let dnsSystem = "Use installed custom system DNS profile"
    public static let dnsSystemDetail = """
        For a DNS profile that you installed, for example NextDNS. Its queries go through the VPN, except to a server on your \
        local network. Without a profile, names do not resolve while the leak lock works.
        """
    public static let dnsCustom = "Use custom DNS servers"
    public static let dnsCustomDetail = """
        They replace Obscura DNS. All queries go through the VPN, so a server on your local network cannot answer. The server \
        sees the names that you look up.
        """
    public static let dnsCustomEmpty = "Add an address. Until then, Obscura DNS answers."
    /// With the system DNS profile, the second sentence would be false.
    public static let dnsCustomEmptySystem = "Add an address."
    public static let dnsAddress = "IPv4 or IPv6 address"
    public static let add = "Add"
    public static func removeAddress(_ address: String) -> String { "Remove \(address)" }
    public static let dnsProfileNote = "A DNS profile that is installed on this Mac can win over the other two choices."
    // Settings, protocol
    public static let stealthDetail = """
        WireGuard inside QUIC, as web traffic uses. Many firewalls let it pass, but a network that inspects traffic closely \
        can identify it. Slower than Speed.
        """
    public static let padding = "Enable packet padding"
    public static let paddingDetail = """
        Gives all packets that this Mac sends the same size. Packets from the relay keep their sizes. Uses more upload \
        bandwidth.
        """
    public static let smallMtu = "Small MTU compatibility"
    public static let smallMtuDetail = "For networks that drop large packets. Lowers the speed a little."
    public static let speedDetail = """
        Plain WireGuard over UDP. The fastest, but networks can see and block it and can tell which exit server you use. The \
        relay cannot check that packets come from you. It uses a device slot while connected.
        """
    public static let tcpTlsDetail = "For networks that block UDP. The slowest: use it only when the other two fail."
    public static let stealthOnly = "These work only with Stealth."
    public static let protocolNote = "A change while connected reconnects at once. Ombra never changes the protocol by itself."
    // Settings, hosting providers
    public static let hosting = "Hosting Providers"
    public static let openHosting = "Open the hosting provider rules"
    public static let hostingNote = """
        Each server is in the data centre of a hosting provider. A provider that hosts your entry relay and your exit can see \
        the two ends of your connection.
        """
    public static let hostingBlocked = "No server fits these rules now."
    public static let allowAllProviders = "Allow All Providers"
    public static let hostingNoLists = "The server lists are not loaded yet. You can add a rule when they are here."
    public static let differentProviders = "Different providers for entry and exit"
    public static let differentDetail = """
        Ombra uses an entry relay and an exit at different hosting providers. The connection can be slower.
        """
    public static let allProviders = "All providers"
    public static let hostingSource = """
        The provider names come with the app. They are made from public data when a version is released and can be out of date.
        """
    public static let hostingInfo = "\(hostingNote)\n\n\(hostingSource)"

    // Settings, leak prevention and network
    public static let leakPrevention = "Leak Prevention"
    public static let killSwitch = "On demand kill switch"
    public static let killSwitchDetail = """
        If the VPN is on when this Mac restarts, it comes back by itself, before Ombra opens. Until it is up, this Mac can be \
        without internet. With FileVault, macOS can use the network before you enter your password.
        """
    public static let killSwitchNoLogin = """
        Ombra does not open at login, so after a restart this Mac can be without internet and without the Ombra icon.
        """
    public static let strict = "[Unstable] Enable Strict Leak Prevention"
    public static let strictDetail = """
        Blocks new connections outside the VPN, also to the local network: printers, shares and AirDrop stop. A connect needs \
        a leak lock that passes its test. It works only while the VPN is on: after a restart, connect again, or use the kill \
        switch.
        """
    public static let strictFailed = "The leak lock did not pass its test, so strict mode stays off."
    public static let lan = "Allow local network access"
    public static let lanDetail = """
        Printers, shares and AirPlay work while the VPN is on. Devices on this network can also reach this Mac: turn this off \
        on a network that you do not trust.
        """
    public static let wgKey = "WireGuard® key"
    public static let rotateKey = "Rotate WireGuard® key"
    public static let rotate = "Rotate"
    public static let rotated = "Rotated"
    public static let rotateDetail = "The next connect uses the new key."
    public static let keyAge = "Automatic new key"
    public static let keyAge30 = "Every 30 days"
    public static let keyAge1 = "Every day"
    public static let keyAge0 = "At each connect"
    public static let keyAgeDetail = """
        While the exit server sees the same key, it can link your sessions. A tunnel that stays up keeps its key.
        """

    // Settings, appearance and advanced
    public static let appearance = "Appearance"
    public static let (light, dark, system) = ("Light", "Dark", "System")
    public static let advanced = "Advanced"
    public static let speedMtu = "Tunnel MTU for Speed"
    public static let speedMtuDetail = "Larger packets are faster. If pages stall, go back to 1280."
    public static let speedOnly = "This works only with Speed."
    public static let sni = "Relay SNI host"
    public static let sniDefault = "Default"
    public static let sniDetail = """
        The name that the relay connection shows to the network. For networks that block Obscura. Press Return to use a \
        new name. A change reconnects.
        """
    public static let sniInvalid = "Enter a host name, for example cdn.example.org"

    // Help
    public static let trouble = "Having trouble?"
    public static let troubleIntro = "If a connect fails:"
    public static let trouble1 = "Try Quick Connect."
    public static let trouble2 = "If the network has a sign-in page, disconnect, sign in, then connect again."
    public static let trouble3 = "Use TCP/TLS."
    public static let trouble4 = "Turn off other VPN and firewall apps."
    public static let openProtocol = "Open Protocol Settings"
    public static let diagnostics = "Diagnostics"
    public static let diagnosticsDetail = """
        One text file with the log and the state of the service. No account number, no address and no place. You choose where \
        to save it. Ombra sends it nowhere.
        """
    public static func diagnosticsFailed(_ error: String) -> String { "Ombra could not save the file. \(error)" }
    /// Below a button, also as {error} of `diagnosticsFailed`.
    public static let noAnswer = "No answer from the Ombra service."
    public static let diagnosticsFile = "Ombra Diagnostics.txt"
    public static let detailedLog = "Keep detailed logs"
    public static let detailedLogDetail = """
        For a problem that you can repeat. This second log has addresses and places. It stays on this Mac, and only an \
        administrator can read it. Off deletes it.
        """
    public static let detailedLogInclude = "Include the detailed log. It has addresses and places."
    /// In place of `detailedLogDetail`, for a user of this Mac who did not log in to the account.
    public static let detailedLogNotMine = "Only the user who logged in to this account can use the detailed log."
    public static let report = "Report a problem"
    public static let accountQuestions = "Questions about your account"
    public static let noSupport = "Obscura does not support Ombra."

    // About
    public static let aboutVersion = "Version \(version)"
    public static func updates(_ update: String) -> String { "Ombra never looks for updates. \(update)" }
    public static let whoSees = "Who sees what"
    public static let whoObscura = "Obscura: the relay and your account"
    public static let whoObscuraDetail = """
        Sees your IP address, account number and payments. Cannot read your traffic: it is encrypted for the exit.
        """
    public static let whoExit = "The exit, for example Mullvad"
    public static let whoExitDetail = """
        Sees the sites you visit and your DNS queries. Does not see your IP address or your account.
        """
    public static let whoOmbra = "Ombra on this Mac"
    public static let whoOmbraDetail = """
        Has no servers, no analytics and no trackers. Its requests to the Obscura API go outside the VPN, so your network can \
        see the API name.
        """
    public static let whoNote = """
        No single company sees both who you are and what you do. To link the two, Obscura and the exit would have to work \
        together.
        """
    public static let links = "Links"
    public static let sourceCode = "Source code"
    public static let upstream = "Obscura VPN client"
    public static let licences = "Open Source Licences"
    public static let terms = "Terms of Service and Privacy Policy"
    public static let obscuraLink = "obscura.com"
    public static let support = "Support the Ombra developer"
    public static let donateBitcoin = "Donate bitcoin"
    public static let x = "X"
    public static let nostr = "Nostr"
    public static let trademark = "WireGuard® is a registered trademark of Jason A. Donenfeld."
    public static let tips = "Speed test tips"
    public static let tip1 = """
        Test all protocols in the same place, with the same exit city, the Mac on its power adapter, Low Power Mode off and \
        other VPNs off.
        """
    public static let tip2 = """
        Speed should come close to plain WireGuard. Stealth needs more processor time. TCP/TLS is the slowest.
        """
    public static let tip3 = """
        Do 5 rounds, with the protocols in a random order in each round. Compare the middle result (the median), not the best \
        one.
        """
    public static let tip4 = """
        Test download and upload apart. With Stealth, the upload in the first 10 seconds can be lower than later.
        """
    public static let tip5 = "Test once on Wi-Fi and once on a cable, if you can."
    public static let tip6 = "Turn packet padding off for a fair test: it costs upload bandwidth."
    public static let tip7 = "If you can, use your own iperf3 server. Public speed test servers can be busy or limit the speed."

    // Account
    public static let accountNumber = "Account Number"
    public static let show = "Show"
    public static let hide = "Hide"
    /// The form of the hidden number, and of an empty field.
    public static let numberForm = "XXXX - XXXX - XXXX - XXXX - XXXX"
    public static let numberNote = """
        Anyone with this number can use your account. A copy stays on this Mac and leaves the clipboard after a minute.
        """
    /// After a log out that failed and a new start of the service, the account is there again, and it belongs to nobody (AN-3).
    public static let accountNotMine = """
        Another user of this Mac logged in to this account, or a log out did not finish. To use the account number here, log out \
        and log in again.
        """
    public static let wgConfigs = "WireGuard® Configurations"
    public static let onThisMac = "On this Mac"
    public static let onObscura = "On obscura.com"
    public static let logOut = "Log out"
    /// On the page Log In, after a log out that could not delete the number from the disk (AN-3).
    public static let logOutAgain = "The account number can still be on this Mac. Free some space, then log out again."
    public static func errLogout(_ error: String) -> String { "Failed to log out. \(error)" }
    public static let deleteAccount = "Delete Account"
    public static func errDelete(_ error: String) -> String { "Failed to delete account. \(error)" }
    /// macOS makes the sentence of these two.
    public static let authReason = "use your account number"
    public static let authDelete = "delete your account"
    public static func authFailed(_ error: String) -> String { "macOS could not ask for Touch ID or your password. \(error)" }

    // Log in
    public static let tagline = "A private client for the Obscura VPN."
    public static let loginField = "Obscura Account Number"
    public static let logIn = "Log In"
    public static let newHere = "New to Obscura?"
    public static let referral = "Use the referral of the Ombra developer"
    public static let referralDetail = """
        After your first payment, you and the developer each get one free month. Obscura links the two accounts until one \
        month after the free months.
        """
    public static let create = "Create an Account"
    public static let startTrial = "Start Trial"
    public static let legal = "By creating an account, you agree to the Terms of Service and Privacy Policy of Obscura."
    public static let loginTrouble = "Having trouble? Save Diagnostics…"

    // New account, open at login
    public static let newTitle = "Your account number"
    public static let newSave = """
        Please write down your account number or store it in an encrypted vault. Nobody can recover it.
        """
    public static let newSaved = "I saved my account number"
    public static let newProceed = "Proceed to Payment"
    public static let newPayment = "Payment"
    public static let newChecks = "Come back to Ombra after the payment. Ombra checks for it each minute."
    public static let newActive = "This account is active. You can connect now."
    public static let newDone = "Done"
    public static let newOther = "Want to use an existing account instead? Go back"
    public static let askLoginTitle = "Open at Login"
    public static let askLogin = "Do you want Ombra to open automatically when you log in?"
    public static let yes = "Yes"
    public static let no = "No"

    /// The tooltips, and the labels that only VoiceOver reads (UI 11.11).
    public nonisolated enum Help {
        /// {label} and the name of its key, for example "Disconnect (Command-Return)".
        public static func key(_ label: String, _ key: String) -> String { "\(label) (\(key))" }
        public static let mainKey = "Command-Return"
        /// Of "Connect to {choice}" in the main menu.
        public static let lastKey = "Option-Command-Return"
        public static let fixKey = "Shift-Command-Return"
        public static func web(_ title: String) -> String { "Open \(title) in the browser" }
        /// The tabs of the window, for VoiceOver.
        public static let sections = "Sections of Ombra"
        /// The main button of the toolbar has no words: the state, then the action with its key.
        public static func main(_ state: String, _ action: String) -> String { "\(state)\n\(action)" }
        public static let copyCommand = "Copy the command for Terminal"
        public static let diagnostics = "Save one text file for a report of a problem"

        // Open at login, log in, new account
        public static let askNo = "Do not open Ombra at login (Escape)"
        public static let askYes = "Open Ombra at login (Return)"
        public static let number = "The 20 digits of your account. Spaces and dashes are fine"
        public static let logIn = "Log in with this number (Return)"
        public static let referral = "Use a referral for the new account"
        public static let create = "Make a new account number"
        public static let waiting = "Waiting for Obscura"
        public static let saved = "You need the number for each log in"
        public static let payment = "Pay on obscura.com"
        public static let done = "Go to Ombra. It also works without a payment"
        public static let numberAgain = "Get the account number again"
        public static let otherAccount = "Leave this account and log in with another one"

        // Account
        public static let refresh = "Check the account now (Command-R)"
        public static let refreshing = "Checking the account"
        public static let show = "Show the account number"
        public static let hide = "Hide the account number"
        public static let hidden = "The account number is hidden"
        public static let configurations = "See and delete the devices of the account on obscura.com"
        public static let logOut = "Remove the account from this Mac"
        public static let delete = "Delete the account at Obscura for ever"

        // Settings
        public static let openAtLogin = "Show the menu bar icon after you log in to this Mac"
        public static let openLoginItems = "Open Login Items in System Settings"
        public static let autoConnect = "Connect each time Ombra starts"
        public static let blockAds = "Block names of advertisements"
        public static let blockTrackers = "Block names of trackers"
        public static let blockMalware = "Block names of malware"
        public static let blockGambling = "Block names of gambling sites"
        public static let blockAdult = "Block names of adult sites"
        public static let blockSocial = "Block names of social networks"
        public static let dnsAddress = "The address of a DNS server on the internet"
        public static let dnsAdd = "Add this server (Return in the field)"
        public static let padding = "Hide the size of the packets that this Mac sends"
        public static let smallMtu = "Use smaller packets"
        public static let killSwitch = "Bring the VPN back after a restart of this Mac"
        public static let strict = "Connect only with a leak lock that works"
        public static let lan = "Use printers, shares and AirPlay while the VPN is on"
        public static let rotateKey = "Make a new key for the next connect"
        public static let keyAge = "How often Ombra makes a new WireGuard key"
        public static let theme = "Light, dark, or as the system (Command-J)"
        public static let speedMtu = "The size of the packets in the tunnel, 1280 to 1420"
        public static let sni = "The server name in the connection to the relay. Press Return to use it"

        // Help and About
        public static let openProtocol = "Choose Stealth, Speed or TCP/TLS"
        public static let detailedLog = "Write a second log with more data"
        public static let tips = "Show or hide the tips"
        public static let licences = "Show the licences of Ombra and of the code that it uses"
        public static let licence = "Choose a licence"
        public static let closeLicences = "Close the licences (Escape)"
    }

    /// "1 day", "2 days".
    static func count(_ n: Int, _ one: String, _ many: String? = nil) -> String { "\(n) \(n == 1 ? one : many ?? one + "s")" }
}

public nonisolated extension Transport {
    /// For Settings.
    var name: String {
        switch self {
        case .stealth: "Stealth"
        case .speed: "Speed"
        case .tcpTls: "TCP/TLS"
        }
    }
}
