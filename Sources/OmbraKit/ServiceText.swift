import Foundation
import ServiceManagement

/// The page of a service that does not answer or has a fault (UI G2, DESIGN §8.6). Its title is `Wording.headline`. The view
/// shows, from top to bottom: `lock`, `sentence` with `button`, the ways 2 and 3 of `WaysOut`, and `reinstall`, which is last
/// because it needs the internet. Nothing here reads the system, except `hasHomebrew`.
public nonisolated struct ServiceText: Equatable, Sendable {
    /// If the Mac can have internet now. Nil: the app does not know it.
    public let lock: String?
    public let sentence: String
    public let button: ServiceButton?
    /// With Homebrew it ends with the command: a full stop would look like a part of the name (AP-7). Else show the link
    /// "Releases".
    public let reinstall: String

    /// `installed` and `running`: `CFBundleVersion` of `Contents/Info.plist` on the disk, and of this process. `status`: of the
    /// plist of the daemon. `filterState`: the sysctl `net.filter_state`, a list of words.
    public init(state: DaemonState?, lastWanted: Bool, installed: String?, running: String?, status: SMAppService.Status,
                filterState: String?, hasHomebrew: Bool) {
        let hasFault = state?.problem == .serviceFault
        reinstall = Self.reinstall(hasHomebrew: hasHomebrew)
        lock = if hasFault, let state, state.phase != .off && state.lock != .ok {
            "The VPN is not up. This Mac uses the internet without it."
        } else if filterState?.split(separator: " ").contains("pf") == true {
            // The word can stay while `pf` is off (LG-1).
            "This Mac can be without internet, because the leak lock can still be on."
        } else if lastWanted {
            "The VPN can be down. This Mac can use the internet without it."
        } else {
            nil
        }
        // Without a file on the disk, the app is deleted and not updated.
        (sentence, button) = if hasFault {
            ("Try again. If this does not help, disconnect and install Ombra again.", .tryAgain)
        } else if let installed, installed != running {
            ("Ombra was updated.", .openAgain)
        } else if status == .requiresApproval {
            ("The Ombra service is off in System Settings.", .openLoginItems)
        } else if status == .notFound || status == .notRegistered {
            ("The Ombra service is not installed.", nil)
        } else {
            ("The Ombra service does not start.", nil)
        }
    }

    /// Homebrew installed Ombra. If not, it came from a package.
    public static func hasHomebrew() -> Bool { FileManager.default.fileExists(atPath: "/opt/homebrew/Caskroom/ombra") }

    static let updateCommand = "brew upgrade ombra"

    /// {update} of UI 11.6. `isWaiting`: the VPN connects, so the user must disconnect first.
    static func update(hasHomebrew: Bool, isWaiting: Bool) -> String {
        switch (hasHomebrew, isWaiting) {
        case (true, false): "Update it in Terminal: \(updateCommand)"
        case (true, true): "Copy the command, disconnect, then run it in Terminal: \(updateCommand)"
        case (false, false): "Install the newest package in the same way as the first time."
        case (false, true): "Disconnect, then install the newest package in the same way as the first time."
        }
    }

    static func reinstall(hasHomebrew: Bool) -> String {
        hasHomebrew ? "Then install Ombra again: brew reinstall --cask ombra"
            : "Then install the newest package again, in the same way as the first time."
    }
}

public nonisolated enum ServiceButton: CaseIterable, Sendable {
    /// `connect`. Only with this one, the page also has "Save Diagnostics…", and "Disconnect" while the VPN is wanted.
    case tryAgain
    /// Start the app on the disk in place of this one.
    case openAgain
    case openLoginItems

    public var label: String {
        switch self {
        case .tryAgain: Texts.tryAgain
        case .openAgain: "Open Again"
        case .openLoginItems: Texts.openLoginItems
        }
    }
}

/// The switch "Launch Ombra at login" (UI 8.1). It shows what macOS has.
public nonisolated struct LoginItemText: Equatable, Sendable {
    public let isOn: Bool
    /// With "Open Login Items" below it.
    public let error: String?

    /// `hasFailed`: macOS did not accept the last change.
    public init(_ status: SMAppService.Status, hasFailed: Bool) {
        isOn = status == .enabled || status == .requiresApproval
        error = hasFailed ? Texts.loginFailed : status == .requiresApproval ? Texts.loginApproval : nil
    }
}

/// The ways out of a locked Mac (DESIGN §5.13), with the words of the package scripts. None needs the internet.
public nonisolated enum WaysOut {
    public static let title = "If this Mac has no internet"
    /// Way 1. It needs a session with the service.
    public static let menu = "Disconnect in the menu of Ombra."
    /// Way 2, above `command`.
    public static let terminal = "In Terminal:"
    public static let command = "sudo /Library/PrivilegedHelperTools/app.ombra.mac.daemon --cleanup"
    /// Above `flush`.
    public static let gone = "If this file is gone:"
    public static let flush = "sudo pfctl -a com.apple/000.ombra -F all"
    /// Way 3.
    public static let settings = "Turn off Ombra in System Settings > General > Login Items, then restart this Mac."
}
