import OmbraKit
import SwiftUI

/// The page About (UI 9.3), behind its row in Settings: the app and its version, who sees what, and the links as rows. Each link
/// opens the browser: the app itself makes no network connection.
struct AboutView: View {
    @Environment(AppModel.self) private var app
    @Environment(Navigator.self) private var navigator
    @ViewState private var showsLicences = false

    var body: some View {
        CardPage {
            VStack(spacing: 6) {
                Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 84, height: 84).accessibilityHidden(true)
                Text(verbatim: Texts.appName).font(.largeTitle.weight(.semibold)).accessibilityAddTraits(.isHeader)
                Text(verbatim: Texts.aboutVersion).font(.title3).monospacedDigit().foregroundStyle(Color.ombraQuiet)
            }
            .padding(.bottom, 8)
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: Texts.independent)
                Note(text: Texts.updates(app.update))
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
            .card()
            GroupTitle(text: Texts.whoSees)
            RowGroup {
                Row(title: Texts.whoObscura, detail: Texts.whoObscuraDetail)
                Row(title: Texts.whoExit, detail: Texts.whoExitDetail)
                Row(title: Texts.whoOmbra, detail: Texts.whoOmbraDetail)
            }
            GroupNote(text: Texts.whoNote)
            GroupTitle(text: Texts.links)
            RowGroup {
                link(Texts.releases, .releases)
                link(Texts.sourceCode, .source)
                link(Texts.upstream, .core)
                link(Texts.obscuraLink, .obscura)
                link(Texts.terms, .terms)
                ButtonRow(title: Texts.licences, help: Texts.Help.licences) { showsLicences = true }
            }
            GroupTitle(text: Texts.support)
            RowGroup {
                link(Texts.donateBitcoin, .donate)
                link(Texts.x, .x)
                link(Texts.nostr, .nostr)
            }
            GroupNote(text: Texts.trademark)
        }
        .sheet(isPresented: $showsLicences) { LicencesView() }
    }

    /// A row that opens the browser. While the VPN connects, `Navigator` asks first (UI 7.4).
    private func link(_ title: String, _ page: WebPage) -> some View {
        ButtonRow(title: title, help: Texts.Help.web(title), action: { navigator.open(page) }) { RowArrow(symbol: "arrow.up.right") }
    }
}
