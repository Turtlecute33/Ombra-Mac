import OmbraKit
import SwiftUI

/// The four places of the window, in the middle of the toolbar (UI 2.5). Help and About have no tab: Settings and the main menu
/// open them, and then no tab is selected.
struct SectionTabs: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    static let sections: [Navigator.Section] = [.connection, .location, .account, .settings]

    var body: some View {
        // The badge has a time, so it reads the account again each minute (UI 2.6).
        WhileShown {
            TimelineView(.everyMinute) { _ in
                Picker(Texts.Help.sections, selection: selection) {
                    ForEach(Self.sections, id: \.self) { section in
                        let badge = section == .account ? app.account.badge : nil
                        // All tabs have the width of the longest one, so the badge is only a dot here (UI 2.6). Connection has
                        // its words.
                        Text(verbatim: badge == nil ? section.title : "\(section.title) •")
                            .tag(section as Navigator.Section?)
                            .help(Texts.Help.key(section.title, "Command-\((Self.sections.firstIndex(of: section) ?? 0) + 1)"))
                            .accessibilityLabel(badge.map { "\(section.title), \($0.text)" } ?? section.title)
                    }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                // The system writes the selected label in white, and white on the orange of the dark mode has only 2.6:1 (UX-11).
                .tint(nil)
            }
        }
    }

    private var selection: Binding<Navigator.Section?> {
        Binding { Self.sections.contains(navigator.section) ? navigator.section : nil } set: {
            if let section = $0 { navigator.section = section }
        }
    }
}

/// The badge of an account that ends soon, in words (UI 2.6). It opens Account. The time goes on without a new state, so it reads
/// the account again each minute.
struct AccountBadge: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    var body: some View {
        WhileShown {
            TimelineView(.everyMinute) { _ in
                if let badge = app.account.badge {
                    Button { navigator.show(.account) } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "clock").accessibilityHidden(true)
                            Text(verbatim: "\(Navigator.Section.account.title): \(badge.text)").monospacedDigit()
                            Image(systemName: "chevron.right").imageScale(.small).accessibilityHidden(true)
                        }
                        .font(.callout)
                        .foregroundStyle(badge.tone.color)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .help(Texts.manageAccount)
                }
            }
        }
    }
}
