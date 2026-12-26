import OmbraKit
import SwiftUI

/// The sheet "Open Source Licences" of About (UI 9.3): the files that `scripts/licences.zsh` makes. The name of a file is its
/// title. Its first line lists the crates that use the text (DESIGN §13.3).
struct LicencesView: View {
    @Environment(\.dismiss) private var dismiss
    /// Only the picture tool gives another one: it has no bundle.
    var folder = Bundle.main.resourceURL?.appending(path: "Licences")
    @ViewState private var files: [URL] = []
    @ViewState private var selection: URL?

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                List(files, id: \.self, selection: $selection) { file in
                    Text(verbatim: file.deletingPathExtension().lastPathComponent)
                }
                .frame(width: 220)
                .help(Texts.Help.licence)
                .accessibilityLabel(Texts.licences)
                Divider()
                ScrollView {
                    Text(verbatim: selection.flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? "")
                        .font(.callout.monospaced())
                        .textSelection(.enabled)
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                // A new text starts at its top.
                .id(selection)
            }
            Divider()
            HStack {
                Text(Texts.licences).font(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                ActionButton(title: Texts.newDone, help: Texts.Help.closeLicences) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
            .padding(12)
        }
        .frame(width: 720, height: 480)
        .onAppear {
            let all = folder.flatMap { try? FileManager.default.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil) }
            files = (all ?? []).filter { $0.pathExtension == "txt" }
                .sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
            selection = files.first
        }
    }
}
