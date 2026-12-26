import OmbraKit
import SwiftUI

/// The page "Hosting Providers" (UI 8.8). Each change sends the full rules. A rule that needs another place asks first.
struct HostingRules: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    let page: HostingPage
    let rules: DaemonState.Hosting

    var body: some View {
        if page.isBlocked {
            Setting(value: rules, change: { Change(hosting: $0) }) { $rules in
                VStack(alignment: .leading, spacing: 8) {
                    ErrorNote(text: Texts.hostingBlocked)
                    ActionButton(title: Texts.allowAllProviders, help: Texts.allowAllProviders) { rules = .allowAll }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
            }
            .background(Color.ombraRedFill, in: .rect(cornerRadius: Card.radius))
        }
        if !page.hasLists { GroupNote(text: Texts.hostingNoLists) }
        RowGroup {
            // Why the switch is locked is true only now, so it has the place of the explanation.
            Setting(value: rules, change: { Change(hosting: $0) }) { rules in
                Row(title: page.different.title, detail: page.different.isReason ? page.different.detail : Texts.differentDetail) {
                    toggle(page.different, rules)
                }
            }
        }
        ForEach(page.hops, id: \.title) { hop in
            GroupTitle(text: "\(hop.title) · \(hop.summary)")
            RowGroup {
                Setting(value: rules, change: { Change(hosting: $0) }) { rules in
                    VStack(spacing: 0) {
                        ForEach(hop.switches) { company in
                            Row(title: company.title, detail: company.detail) { toggle(company, rules) }
                        }
                    }
                }
            }
            if let unknown = hop.unknown { GroupNote(text: unknown) }
        }
        if let error = navigator.moveError {
            ErrorNote(text: error.text(update: app.update)).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16)
        }
        GroupNote(text: Texts.hostingInfo)
    }

    private func toggle(_ item: HostingPage.Switch, _ rules: Binding<DaemonState.Hosting>) -> some View {
        // While the command waits, `rules` has the new value.
        Toggle(item.title, isOn: Binding { (rules.wrappedValue == item.rules) != item.isOn } set: { _ in
            if navigator.isFree(.rules(item.rules)) { rules.wrappedValue = item.rules }
        })
        .toggleStyle(.switch)
        .labelsHidden()
        .disabled(item.effect == .locked)
        .help(item.title)
        .accessibilityLabel(item.title)
    }
}
