// Recherche rapide ⌘K : notes, réunions, espaces, recettes et dictées.

import SwiftUI

struct QuickSearchSheet: View {
    @EnvironmentObject var core: CoreModel
    @Binding var isPresented: Bool
    let onOpenNote: (Int64) -> Void
    let onOpenDictation: () -> Void
    let onCreateNote: (String) -> Void

    @State private var query = ""
    @FocusState private var focused: Bool

    private var matchingNotes: [MeetingEntry] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let items = core.state.meetings.items
        if q.isEmpty { return Array(items.prefix(8)) }
        return items.filter {
            $0.title.localizedCaseInsensitiveContains(q)
                || $0.search_blob.localizedCaseInsensitiveContains(q)
                || $0.participants.contains(where: { $0.localizedCaseInsensitiveContains(q) })
        }
    }

    private var matchingDictations: [HistoryEntry] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return [] }
        return Array(core.state.history.filter { $0.text.localizedCaseInsensitiveContains(q) }.prefix(5))
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 14))
                    .foregroundStyle(Ink.secondary)
                TextField(tr("Rechercher une note, un participant ou une dictée…", "Search notes, participants, or dictations…"), text: $query)
                    .textFieldStyle(.plain)
                    .body(14)
                    .foregroundStyle(Ink.primary)
                    .focused($focused)
                    .onSubmit {
                        if let first = matchingNotes.first {
                            onOpenNote(first.id)
                            isPresented = false
                        } else if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                            onCreateNote(query.trimmingCharacters(in: .whitespaces))
                            isPresented = false
                        }
                    }
                if !query.isEmpty {
                    Button { query = "" } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(Ink.muted)
                    }.buttonStyle(.plain)
                }
                Keycap(label: "esc")
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)

            Divider().overlay(Ink.hairline)

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                        Button {
                            onCreateNote(query.trimmingCharacters(in: .whitespaces))
                            isPresented = false
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: "plus.circle.fill").foregroundStyle(Ink.indigo)
                                Text(tr("Créer la note « \(query) »", "Create note “\(query)”"))
                                    .body(13, weight: .medium).foregroundStyle(Ink.primary)
                                Spacer()
                            }
                            .padding(.horizontal, 12).padding(.vertical, 8)
                            .background(RoundedRectangle(cornerRadius: 8).fill(Ink.hover))
                        }
                        .buttonStyle(.plain)
                    }

                    if !matchingNotes.isEmpty {
                        Text(tr("NOTES & RÉUNIONS", "NOTES & MEETINGS"))
                            .font(.system(size: 10, weight: .semibold)).tracking(0.8)
                            .foregroundStyle(Ink.muted).padding(.horizontal, 8)
                        VStack(spacing: 2) {
                            ForEach(matchingNotes) { note in
                                Button {
                                    onOpenNote(note.id)
                                    isPresented = false
                                } label: {
                                    HStack(spacing: 10) {
                                        Image(systemName: "doc.text")
                                            .font(.system(size: 12, weight: .light))
                                            .foregroundStyle(Ink.secondary)
                                            .frame(width: 24, height: 24)
                                            .background(RoundedRectangle(cornerRadius: 6).fill(Ink.elevated))
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(note.title).body(13, weight: .medium).foregroundStyle(Ink.primary).lineLimit(1)
                                            if !note.search_blob.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                                Text(note.search_blob.replacingOccurrences(of: "\n", with: " "))
                                                    .body(11.5).foregroundStyle(Ink.secondary).lineLimit(1)
                                            }
                                        }
                                        Spacer()
                                        Text(note.date.formatted(date: .abbreviated, time: .shortened))
                                            .body(11).foregroundStyle(Ink.muted).monospacedDigit()
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 8)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(QuickRowButtonStyle())
                            }
                        }
                    }

                    if !matchingDictations.isEmpty {
                        Text(tr("DICTÉES", "DICTATIONS"))
                            .font(.system(size: 10, weight: .semibold)).tracking(0.8)
                            .foregroundStyle(Ink.muted).padding(.horizontal, 8)
                        VStack(spacing: 2) {
                            ForEach(matchingDictations) { entry in
                                Button {
                                    NSPasteboard.general.clearContents()
                                    NSPasteboard.general.setString(entry.text, forType: .string)
                                    onOpenDictation()
                                    isPresented = false
                                } label: {
                                    HStack(spacing: 10) {
                                        Image(systemName: "waveform").font(.system(size: 11)).foregroundStyle(Ink.fresh)
                                            .frame(width: 24, height: 24)
                                            .background(RoundedRectangle(cornerRadius: 6).fill(Ink.elevated))
                                        Text(entry.text).body(12.5).foregroundStyle(Ink.primary).lineLimit(1)
                                        Spacer()
                                        Text(entry.date.formatted(date: .abbreviated, time: .shortened))
                                            .body(11).foregroundStyle(Ink.muted)
                                    }
                                    .padding(.horizontal, 10).padding(.vertical, 7)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(QuickRowButtonStyle())
                            }
                        }
                    }

                    if matchingNotes.isEmpty && matchingDictations.isEmpty {
                        Text(tr("Aucun résultat.", "No results."))
                            .body(13).foregroundStyle(Ink.muted)
                            .frame(maxWidth: .infinity, alignment: .center)
                            .padding(.vertical, 28)
                    }
                }
                .padding(12)
            }
            .frame(maxHeight: 380)
        }
        .frame(width: 560)
        .background(Ink.canvas)
        .onAppear { focused = true }
    }
}

private struct QuickRowButtonStyle: ButtonStyle {
    @State private var hovered = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(RoundedRectangle(cornerRadius: 8).fill(hovered ? Ink.hover : .clear))
            .onHover { hovered = $0 }
    }
}
