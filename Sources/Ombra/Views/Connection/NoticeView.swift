import OmbraKit
import SwiftUI

/// The one notice of the page (UI 4.3). The text and the buttons come from the kit. The text is never cut.
struct NoticeView: View {
    @Environment(Navigator.self) private var navigator
    let notice: Notice

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: notice.isProblem ? "exclamationmark.triangle.fill" : "info.circle")
                .foregroundStyle(notice.isProblem ? Color.ombraRed : .ombraQuiet)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 10) {
                Text(verbatim: notice.text).fixedSize(horizontal: false, vertical: true)
                if !notice.fixes.isEmpty {
                    HStack {
                        ForEach(notice.fixes, id: \.label) { fix in
                            Button(fix.label) { navigator.perform(fix) }
                                .glassButton()
                                .help(fix == notice.fixes.first ? Texts.Help.key(fix.menuLabel, Texts.Help.fixKey) : fix.menuLabel)
                                .accessibilityLabel(fix.menuLabel)
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(14)
        .background(notice.isProblem ? Color.ombraRedFill : .ombraPanel, in: .rect(cornerRadius: 16))
        .contrastEdge(.rect(cornerRadius: 16))
        .accessibilityElement(children: .contain)
    }
}
