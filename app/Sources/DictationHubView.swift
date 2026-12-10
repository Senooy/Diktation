// Hub Dictée globale : historique des dictées, dictionnaire,
// raccourcis vocaux, style par app (Apple Intelligence) et zone d'essai.

import AppKit
import SwiftUI

enum DictationTab: String, CaseIterable, Identifiable {
    case history, dictionary, snippets, style
    var id: String { rawValue }
    var label: String {
        switch self {
        case .history: tr("Historique", "History")
        case .dictionary: tr("Dictionnaire", "Dictionary")
        case .snippets: tr("Raccourcis vocaux", "Voice shortcuts")
        case .style: tr("Style & Commande", "Style & Command")
        }
    }
}

struct DictationHubView: View {
    @EnvironmentObject var core: CoreModel
    @State private var tab: DictationTab = .history
    @State private var showPractice = false
    @Namespace private var dictationTabNS

    var body: some View {
        let s = core.state
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 6) {
                        Text(tr("Dictée globale", "Global dictation")).display(32)
                        HStack(spacing: 8) {
                            ChordView(label: s.chord_label)
                            Text(tr("Maintenez dans n'importe quelle app pour dicter instantanément via Cohere Transcribe 2.",
                                    "Hold in any app to dictate instantly via Cohere Transcribe 2."))
                                .body(12.5).foregroundStyle(Ink.secondary)
                        }
                    }
                    Spacer()
                    Button { showPractice = true } label: {
                        Label(tr("Essayer la dictée", "Try dictation"), systemImage: "waveform")
                    }
                    .buttonStyle(BlackButtonStyle())
                }

                // Statistiques compactes
                HStack(spacing: 12) {
                    statChip(value: "\(s.stats.count)", label: tr("dictées", "dictations"))
                    statChip(value: "\(s.stats.words)", label: tr("mots", "words"))
                    statChip(value: "\(Int((s.stats.seconds / 60).rounded())) min", label: tr("parlées", "spoken"))
                    Spacer()
                    HStack(spacing: 4) {
                        ForEach(DictationTab.allCases) { item in
                            let active = tab == item
                            Button {
                                withAnimation(Motion.snappy) { tab = item }
                            } label: {
                                Text(item.label)
                                    .body(12, weight: active ? .medium : .regular)
                                    .foregroundStyle(active ? Ink.buttonInk : Ink.secondary)
                                    .padding(.horizontal, 11)
                                    .frame(height: 28)
                                    .background {
                                        if active {
                                            Capsule()
                                                .fill(Ink.buttonFill)
                                                .matchedGeometryEffect(id: "dictTab", in: dictationTabNS)
                                        } else {
                                            Capsule().fill(Ink.canvas)
                                                .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.85))
                                        }
                                    }
                            }
                            .buttonStyle(PressStyle())
                        }
                    }
                }

                Group {
                    switch tab {
                    case .history: HistorySection()
                    case .dictionary: DictionarySection()
                    case .snippets: SnippetsSection()
                    case .style: StyleSection()
                    }
                }
                .id(tab)
                .transition(.asymmetric(insertion: .opacity.combined(with: .offset(y: 5)), removal: .opacity))
                .animation(Motion.gentle, value: tab)
            }
            .frame(maxWidth: 780, alignment: .leading)
            .padding(.horizontal, 36)
            .padding(.top, 32)
            .padding(.bottom, 48)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .background(Ink.paper)
        .sheet(isPresented: $showPractice) {
            DictationPractice().environmentObject(core)
        }
    }

    private func statChip(value: String, label: String) -> some View {
        HStack(spacing: 5) {
            Text(value).body(13, weight: .semibold).foregroundStyle(Ink.primary).monospacedDigit()
            Text(label).body(12).foregroundStyle(Ink.secondary)
        }
        .padding(.horizontal, 10).padding(.vertical, 5)
        .background(Capsule().fill(Ink.canvas))
        .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.8))
    }
}

// MARK: - Historique des dictées

private struct HistorySection: View {
    @EnvironmentObject var core: CoreModel
    @State private var query = ""
    @State private var copied: Int64?
    @State private var confirmClear = false

    var body: some View {
        let entries = core.state.history.filter { query.isEmpty || $0.text.localizedCaseInsensitiveContains(query) }
        VStack(alignment: .leading, spacing: 16) {
            HStack(spacing: 10) {
                Field(placeholder: tr("Rechercher dans les dictées…", "Search dictations…"), text: $query)
                if !core.state.history.isEmpty {
                    Button(tr("Tout effacer", "Clear all")) { confirmClear = true }
                        .buttonStyle(QuietButtonStyle(destructive: true))
                }
            }
            if entries.isEmpty {
                Card {
                    Text(query.isEmpty
                         ? tr("Aucune dictée pour l'instant. Maintenez \(core.state.chord_label) dans n'importe quelle app.",
                              "No dictations yet. Hold \(core.state.chord_label) in any app.")
                         : tr("Aucun résultat.", "No results."))
                        .body(13).foregroundStyle(Ink.secondary)
                }
            }
            ForEach(groups(entries), id: \.0) { day, items in
                VStack(alignment: .leading, spacing: 8) {
                    Text(day).body(11.5, weight: .semibold).foregroundStyle(Ink.muted)
                    Card(padding: 0) {
                        ForEach(Array(items.enumerated()), id: \.element.id) { i, e in
                            if i > 0 { Divider().overlay(Ink.hairline) }
                            HistoryRow(entry: e, copied: copied == e.id, canRetranscribe: core.state.engine.ready) {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(e.text, forType: .string)
                                withAnimation(.snappy) { copied = e.id }
                                DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
                                    if copied == e.id { withAnimation(.snappy) { copied = nil } }
                                }
                            }
                        }
                    }
                }
            }
        }
        .alert(tr("Effacer tout l'historique ?", "Clear the whole history?"), isPresented: $confirmClear) {
            Button(tr("Effacer", "Clear"), role: .destructive) { core.send("clear_history") }
            Button(tr("Annuler", "Cancel"), role: .cancel) {}
        } message: {
            Text(tr("Les textes et l'audio enregistrés seront supprimés de ce Mac.", "Saved texts and audio will be deleted from this Mac."))
        }
    }

    private func groups(_ entries: [HistoryEntry]) -> [(String, [HistoryEntry])] {
        let cal = Calendar.current
        var out: [(String, [HistoryEntry])] = []
        for e in entries {
            let label: String
            if cal.isDateInToday(e.date) { label = tr("Aujourd'hui", "Today") }
            else if cal.isDateInYesterday(e.date) { label = tr("Hier", "Yesterday") }
            else { label = e.date.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated).locale(L10n.locale)) }
            if out.last?.0 == label { out[out.count - 1].1.append(e) } else { out.append((label, [e])) }
        }
        return out
    }
}

private struct HistoryRow: View {
    @EnvironmentObject var core: CoreModel
    let entry: HistoryEntry
    let copied: Bool
    let canRetranscribe: Bool
    let copy: () -> Void
    @State private var hovered = false
    @State private var showSpeakers = true

    var body: some View {
        let e = entry
        HStack(alignment: .top, spacing: 14) {
            Text(e.date.formatted(date: .omitted, time: .shortened))
                .body(11.5).foregroundStyle(Ink.muted).monospacedDigit()
                .frame(width: 44, alignment: .leading).padding(.top, 2)
            VStack(alignment: .leading, spacing: 6) {
                Text(e.text.isEmpty ? tr("(vide)", "(empty)") : e.text)
                    .body(13.5).foregroundStyle(Ink.primary).textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                if core.state.analysis_id == e.id || core.state.retranscribing_id == e.id {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text(core.state.analysis_id == e.id ? tr("Analyse des intervenants…", "Analyzing speakers…") : tr("Transcription…", "Transcribing…")).body(12)
                    }
                }
                if !e.turns.isEmpty {
                    DisclosureGroup(tr("Intervenants · \(Set(e.turns.map(\.speaker)).count)", "Speakers · \(Set(e.turns.map(\.speaker)).count)"), isExpanded: $showSpeakers) {
                        VStack(alignment: .leading, spacing: 8) {
                            ForEach(Array(e.turns.enumerated()), id: \.offset) { _, turn in
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("\(turn.time) · \(turn.label)" + (turn.overlap ? tr(" · voix superposées", " · overlapping voices") : ""))
                                        .body(11).foregroundStyle(Ink.muted)
                                    Text(turn.text).body(13).foregroundStyle(Ink.primary).textSelection(.enabled)
                                }
                            }
                            Button(tr("Copier avec les intervenants", "Copy with speakers")) {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(e.turns.map { "[\($0.time)] \($0.label): \($0.text)" }.joined(separator: "\n\n"), forType: .string)
                            }.buttonStyle(QuietButtonStyle())
                        }.padding(.top, 6)
                    }
                }
                Text([e.app, String(format: "%.1f s", e.seconds), "\(e.millis) ms"].filter { !$0.isEmpty }.joined(separator: " · "))
                    .body(11).foregroundStyle(Ink.muted)
            }
            Spacer(minLength: 8)
            HStack(spacing: 6) {
                Button(action: copy) {
                    Label(copied ? tr("Copié", "Copied") : tr("Copier", "Copy"), systemImage: copied ? "checkmark" : "doc.on.doc")
                }
                if e.has_audio && canRetranscribe {
                    Button { core.send("retranscribe", ["id": e.id]) } label: { Image(systemName: "arrow.clockwise") }
                        .help(tr("Re-transcrire", "Re-transcribe"))
                        .disabled(core.state.busy || core.state.analysis_id != nil || core.state.retranscribing_id != nil)
                    Menu {
                        Button(tr("Détecter automatiquement", "Detect automatically")) { core.send("analyze_speakers", ["id": e.id]) }
                        ForEach(1...8, id: \.self) { count in
                            Button(tr("\(count) intervenant(s)", "\(count) speaker(s)")) {
                                core.send("analyze_speakers", ["id": e.id, "speakers": count])
                            }
                        }
                    } label: { Image(systemName: "person.2.wave.2") }
                        .disabled(!core.state.speakers_ready || core.state.busy || core.state.analysis_id != nil || core.state.retranscribing_id != nil)
                }
                Button { core.send("delete", ["id": e.id]) } label: { Image(systemName: "trash") }
            }
            .buttonStyle(QuietButtonStyle())
            .opacity(hovered || copied ? 1 : 0)
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .background(hovered ? Ink.hover : .clear)
        .contentShape(Rectangle())
        .onHover { h in withAnimation(.easeOut(duration: 0.12)) { hovered = h } }
    }
}

// MARK: - Dictionnaire & Corrections

private struct DictionarySection: View {
    @EnvironmentObject var core: CoreModel
    @State private var word = ""
    @State private var from = ""
    @State private var to = ""

    var body: some View {
        let prefs = core.state.prefs
        VStack(alignment: .leading, spacing: 24) {
            VStack(alignment: .leading, spacing: 10) {
                SectionHeader(title: tr("Vocabulaire", "Vocabulary"),
                              subtitle: tr("Noms propres, marques et jargon transmis lors de la reformulation.", "Names, brands and jargon preserved during rewriting."))
                HStack(spacing: 8) {
                    Field(placeholder: tr("Ajouter un mot…", "Add a word…"), text: $word, onSubmit: addWord)
                    Button(tr("Ajouter", "Add"), action: addWord).buttonStyle(BlackButtonStyle())
                }
                FlowLayout {
                    ForEach(prefs.dictionary, id: \.self) { w in
                        HStack(spacing: 6) {
                            Text(w).body(12.5).foregroundStyle(Ink.primary)
                            Button { core.setPref("dictionary", prefs.dictionary.filter { $0 != w }) } label: {
                                Image(systemName: "xmark").font(.system(size: 8.5, weight: .bold))
                            }.buttonStyle(.plain).foregroundStyle(Ink.muted)
                        }
                        .padding(.horizontal, 10).frame(height: 28)
                        .background(Capsule().fill(Ink.canvas))
                        .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.8))
                    }
                }
            }
            VStack(alignment: .leading, spacing: 10) {
                SectionHeader(title: tr("Corrections automatiques", "Automatic corrections"),
                              subtitle: tr("Remplacements systématiques après la transcription.", "Automatic replacements applied after transcription."))
                HStack(spacing: 8) {
                    Field(placeholder: tr("Le moteur écrit…", "Engine writes…"), text: $from, onSubmit: addReplacement)
                    Image(systemName: "arrow.right").foregroundStyle(Ink.muted)
                    Field(placeholder: tr("Remplacer par…", "Replace with…"), text: $to, onSubmit: addReplacement)
                    Button(tr("Ajouter", "Add"), action: addReplacement).buttonStyle(BlackButtonStyle())
                }
                if !prefs.replacements.isEmpty {
                    Card(padding: 0) {
                        ForEach(Array(prefs.replacements.enumerated()), id: \.offset) { i, r in
                            if i > 0 { Divider().overlay(Ink.hairline) }
                            HStack(spacing: 10) {
                                Text(r.from).body(13).foregroundStyle(Ink.secondary)
                                Image(systemName: "arrow.right").font(.system(size: 10)).foregroundStyle(Ink.muted)
                                Text(r.to).body(13).foregroundStyle(Ink.primary)
                                Spacer()
                                Button {
                                    var list = prefs.replacements
                                    list.remove(at: i)
                                    core.setReplacements(list)
                                } label: { Image(systemName: "trash") }
                                .buttonStyle(QuietButtonStyle())
                            }
                            .padding(.horizontal, 16).frame(height: 44)
                        }
                    }
                }
            }
        }
    }

    private func addWord() {
        let w = word.trimmingCharacters(in: .whitespaces)
        guard !w.isEmpty else { return }
        var list = core.state.prefs.dictionary
        if !list.contains(where: { $0.caseInsensitiveCompare(w) == .orderedSame }) { list.append(w) }
        core.setPref("dictionary", list)
        word = ""
    }

    private func addReplacement() {
        let f = from.trimmingCharacters(in: .whitespaces)
        guard !f.isEmpty else { return }
        core.setReplacements(core.state.prefs.replacements + [Replacement(from: f, to: to.trimmingCharacters(in: .whitespaces))])
        from = ""; to = ""
    }
}

// MARK: - Raccourcis vocaux

private struct SnippetsSection: View {
    @EnvironmentObject var core: CoreModel
    @State private var trigger = ""
    @State private var text = ""

    var body: some View {
        let snippets = core.state.prefs.snippets
        VStack(alignment: .leading, spacing: 18) {
            Card {
                VStack(alignment: .leading, spacing: 10) {
                    Text(tr("QUAND JE DIS", "WHEN I SAY")).font(.system(size: 10, weight: .semibold)).tracking(0.8).foregroundStyle(Ink.muted)
                    Field(placeholder: tr("mon adresse mail", "my email address"), text: $trigger)
                    Text(tr("INSÉRER", "INSERT")).font(.system(size: 10, weight: .semibold)).tracking(0.8).foregroundStyle(Ink.muted).padding(.top, 4)
                    TextEditor(text: $text)
                        .font(BrandFont.text(13))
                        .foregroundStyle(Ink.primary)
                        .scrollContentBackground(.hidden)
                        .padding(8).frame(height: 76)
                        .background(RoundedRectangle(cornerRadius: 8).fill(Ink.elevated))
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Ink.hairline, lineWidth: 0.8))
                    HStack {
                        Spacer()
                        Button(tr("Ajouter le raccourci", "Add shortcut"), action: add).buttonStyle(BlackButtonStyle())
                    }
                }
            }
            if !snippets.isEmpty {
                Card(padding: 0) {
                    ForEach(Array(snippets.enumerated()), id: \.offset) { i, s in
                        if i > 0 { Divider().overlay(Ink.hairline) }
                        HStack(alignment: .top, spacing: 12) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text("« \(s.trigger) »").body(12.5, weight: .medium).foregroundStyle(Ink.indigo)
                                Text(s.text).body(13).foregroundStyle(Ink.primary).fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer()
                            Button {
                                var list = snippets
                                list.remove(at: i)
                                core.setSnippets(list)
                            } label: { Image(systemName: "trash") }.buttonStyle(QuietButtonStyle())
                        }
                        .padding(14)
                    }
                }
            }
        }
    }

    private func add() {
        let t = trigger.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        core.setSnippets(core.state.prefs.snippets + [Snippet(trigger: t, text: text)])
        trigger = ""; text = ""
    }
}

// MARK: - Style & Mode commande

private struct StyleSection: View {
    @EnvironmentObject var core: CoreModel

    var body: some View {
        let s = core.state
        VStack(alignment: .leading, spacing: 18) {
            if (s.prefs.rewrite || s.prefs.command) && s.llm.state == "unavailable" {
                NoticeBox(text: s.llm.reason)
            }
            Card(padding: 4) {
                ToggleRow(title: tr("Reformuler selon l'app (Apple Intelligence)", "Rewrite per app (Apple Intelligence)"),
                          hint: tr("Ton choisi par catégorie ; « Tel quel » colle la dictée brute.", "Tone per category; “As is” pastes raw dictation."),
                          isOn: s.prefs.rewrite) { core.setPref("rewrite", $0) }
                    .padding(.horizontal, 12)
            }
            VStack(spacing: 8) {
                ForEach(s.categories) { cat in
                    Card(padding: 14) {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(cat.label).body(13.5, weight: .medium).foregroundStyle(Ink.primary)
                                Text(cat.examples).body(11.5).foregroundStyle(Ink.muted)
                            }
                            Spacer()
                            HStack(spacing: 5) {
                                ForEach(s.tones) { tone in
                                    Chip(label: tone.label, active: cat.tone == tone.id) {
                                        core.setTone(category: cat.id, tone: tone.id)
                                    }
                                }
                            }
                        }
                    }
                    .opacity(s.prefs.rewrite ? 1 : 0.45)
                    .disabled(!s.prefs.rewrite)
                }
            }
            Card(padding: 4) {
                ToggleRow(title: tr("Activer le mode commande", "Enable command mode"),
                          hint: tr("Sélectionnez du texte, maintenez le raccourci et dites quoi en faire.", "Select text, hold shortcut and say what to do."),
                          isOn: s.prefs.command) { core.setPref("command", $0) }
                    .padding(.horizontal, 12)
                Divider().overlay(Ink.hairline)
                ChordRecorderRow(title: tr("Raccourci commande", "Command shortcut"),
                                 label: s.command_chord_label, recording: s.recording_command, command: "record_command")
                    .padding(.horizontal, 12)
                    .opacity(s.prefs.command ? 1 : 0.45)
                    .disabled(!s.prefs.command)
            }
        }
    }
}
