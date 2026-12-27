import OmbraKit
import SwiftUI

/// The page Help (UI 9.1), behind its row in Settings: cards with the steps for a connect that fails, the diagnostics, the ways
/// out of a Mac without internet, and the links.
struct HelpView: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator

    var body: some View {
        CardPage {
            PageTitle(text: Navigator.Section.help.title)
            GroupTitle(text: Texts.trouble)
            VStack(alignment: .leading, spacing: 10) {
                Text(Texts.troubleIntro)
                NumberedList {
                    Text(Texts.trouble1)
                    Text(Texts.trouble2)
                    Text(Texts.trouble3)
                    Text(Texts.trouble4)
                }
                ActionButton(title: Texts.openProtocol, help: Texts.Help.openProtocol) {
                    navigator.perform(.settings(.protocol))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .card()
            GroupTitle(text: Texts.diagnostics)
            RowGroup {
                Row(title: Texts.saveDiagnostics, detail: Texts.diagnosticsDetail) { DiagnosticsButton(title: Texts.save).glassButton() }
                if let state = app.state {
                    SwitchRow(title: Texts.detailedLog, detail: Texts.detailedLogDetail,
                              note: state.canUseDetails ? nil : Texts.detailedLogNotMine, value: state.settings.detailedLog,
                              isOff: !state.canUseDetails, help: Texts.Help.detailedLog) { Change(detailedLog: $0) }
                }
            }
            GroupTitle(text: WaysOut.title)
            WaysOutView(hasMenu: true).frame(maxWidth: .infinity, alignment: .leading).padding(16).card()
            DisclosureGroup {
                NumberedList {
                    Text(Texts.tip1)
                    Text(Texts.tip2)
                    Text(Texts.tip3)
                    Text(Texts.tip4)
                    Text(Texts.tip5)
                    Text(Texts.tip6)
                    Text(Texts.tip7)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 8)
            } label: {
                Text(Texts.tips).font(.title3).help(Texts.Help.tips)
            }
            .padding(16)
            .card()
            .padding(.top, 10)
            RowGroup {
                ButtonRow(title: Texts.report, help: Texts.Help.web(Texts.report), action: { navigator.open(.issues) }) {
                    RowArrow(symbol: "arrow.up.right")
                }
                ButtonRow(title: Texts.accountQuestions, detail: Texts.noSupport, help: Texts.Help.web(Texts.accountQuestions),
                          action: { navigator.open(.obscura) }) { RowArrow(symbol: "arrow.up.right") }
            }
            .padding(.top, 10)
        }
    }
}
