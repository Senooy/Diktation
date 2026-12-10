// Espace Note & Réunion : papier numérique calme, Markdown natif sans chrome superflu,
// tiroir Transcript en direct (Cohere Transcribe 2 MLX) et synthèse à la demande.

import AppKit
import SwiftUI
import UniformTypeIdentifiers

enum NoteTab: String, CaseIterable {
    case notes, enhanced, transcript
}

struct NoteWorkspaceView: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var capture = MeetingCapture.shared
    @ObservedObject private var ai = AIService.shared

    let meeting: MeetingEntry
    let onBack: () -> Void
    let onOpenSettings: () -> Void

    @State private var title: String
    @State private var notes: String
    @State private var enhancedNotes: String
    @State private var selectedRecipeID: String
    @State private var source: String
    @State private var speakerCount: Int
    @State private var names: [String: String]

    @State private var tab: NoteTab
    @State private var editingEnhanced = false
    @State private var showTranscriptDrawer = false
    @State private var showNoteChat = false
    @State private var showSpeakersPopover = false
    @State private var transcriptQuery = ""
    @State private var highlightedTurnIndex: Int?
    @State private var noteQuestion = ""
    @State private var copied = false
    @State private var exportError: String?
    @State private var autoEnhanceWhenReady = false
    @FocusState private var bottomBarFocused: Bool
    @Namespace private var noteTabNS

    init(meeting: MeetingEntry, onBack: @escaping () -> Void, onOpenSettings: @escaping () -> Void) {
        self.meeting = meeting
        self.onBack = onBack
        self.onOpenSettings = onOpenSettings
        _title = State(initialValue: meeting.title)
        _notes = State(initialValue: meeting.notes)
        _enhancedNotes = State(initialValue: meeting.enhanced_notes)
        _selectedRecipeID = State(initialValue: meeting.recipe_id.isEmpty ? "auto" : meeting.recipe_id)
        _source = State(initialValue: meeting.source.isEmpty ? "microphone_system" : meeting.source)
        _speakerCount = State(initialValue: meeting.speaker_count)
        _names = State(initialValue: meeting.names)
        _tab = State(initialValue: meeting.hasEnhanced ? .enhanced : .notes)
    }

    private var isRecording: Bool { core.state.meetings.recording_id == meeting.id }
    private var isProcessing: Bool { core.state.meetings.processing_id == meeting.id }
    private var isEnhancing: Bool { ai.enhancingID == meeting.id }
    private var recipes: [RecipeEntry] { core.state.meetings.recipes }
    private var activeRecipe: RecipeEntry? {
        recipes.first(where: { $0.id == selectedRecipeID }) ?? recipes.first
    }
    private var noteChatMessages: [ChatMessageEntry] {
        core.state.meetings.chat.filter { $0.meeting_id == meeting.id }
    }
    private var distinctSpeakers: [Int] {
        Array(Set(meeting.turns.map(\.speaker).filter { $0 > 0 })).sorted()
    }
    private var canEnhance: Bool {
        !isEnhancing && !isProcessing && (meeting.hasTranscript || !notes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    var body: some View {
        VStack(spacing: 0) {
            topToolbar

            HStack(spacing: 0) {
                ZStack(alignment: .bottom) {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 20) {
                            headerBlock

                            if let err = capture.error { NoticeBox(text: err) }
                            if !meeting.error.isEmpty { NoticeBox(text: meeting.error) }
                            if let err = ai.lastError { NoticeBox(text: err) }
                            if let err = exportError { NoticeBox(text: err) }
                            if !core.state.engine.ready {
                                NoticeBox(
                                    text: tr("Téléchargez Cohere Transcribe 2 Nano dans les réglages.", "Download Cohere Transcribe 2 Nano in Settings."),
                                    action: tr("Réglages", "Settings"),
                                    run: onOpenSettings
                                )
                            }

                            noteBody
                        }
                        .frame(maxWidth: 680, alignment: .leading)
                        .padding(.horizontal, 44)
                        .padding(.top, 18)
                        .padding(.bottom, 130)
                        .frame(maxWidth: .infinity, alignment: .center)
                    }

                    // Fondu doux + chat inline + barre flottante calme
                    VStack(spacing: 0) {
                        if showNoteChat {
                            inlineNoteChatPanel
                                .frame(maxWidth: 640)
                                .padding(.horizontal, 28)
                                .padding(.bottom, 10)
                                .transition(
                                    .asymmetric(
                                        insertion: .opacity.combined(with: .scale(scale: 0.97, anchor: .bottom)).combined(with: .offset(y: 10)),
                                        removal: .opacity.combined(with: .scale(scale: 0.98, anchor: .bottom))
                                    )
                                )
                        }

                        LinearGradient(
                            colors: [Ink.paper.opacity(0), Ink.paper.opacity(0.86), Ink.paper],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                        .frame(height: 28)
                        .allowsHitTesting(false)

                        floatingBottomBar
                            .frame(maxWidth: 640)
                            .padding(.horizontal, 28)
                            .padding(.bottom, 20)
                            .background(Ink.paper)
                    }
                }

                if showTranscriptDrawer {
                    Rectangle().fill(Ink.hairline).frame(width: 0.8)
                    liveTranscriptDrawer
                        .frame(width: 320)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
        }
        .background(Ink.paper)
        .animation(Motion.gentle, value: showTranscriptDrawer)
        .animation(Motion.modal, value: showNoteChat)
        .animation(Motion.snappy, value: isRecording)
        .animation(Motion.snappy, value: tab)
        .onChange(of: meeting.enhanced_notes) { _, newValue in
            if newValue != enhancedNotes {
                enhancedNotes = newValue
                if !newValue.isEmpty && !isRecording { tab = .enhanced }
            }
        }
        .onChange(of: meeting.status) { oldStatus, newStatus in
            if oldStatus == "processing" && newStatus == "ready" && autoEnhanceWhenReady {
                autoEnhanceWhenReady = false
                triggerEnhance()
            }
        }
        .onChange(of: isRecording) { _, rec in
            if rec { showTranscriptDrawer = true }
        }
    }

    // MARK: - Barre supérieure minimaliste (sans filet ni boîtes lourdes)

    private var topToolbar: some View {
        HStack(spacing: 6) {
            GhostIconButton(symbol: "chevron.left", help: tr("Retour à l'accueil", "Back to Home"), action: onBack)

            let sp = core.state.meetings.spaces.first(where: { $0.id == meeting.space_id })
            PillMenu(icon: sp?.icon ?? "lock",
                     iconColor: Ink.muted,
                     title: sp?.name ?? tr("Mes notes", "My notes"),
                     borderless: true) {
                ForEach(core.state.meetings.spaces) { space in
                    Button {
                        core.send("meeting_edit", ["id": meeting.id, "space_id": space.id])
                    } label: {
                        Label(space.name, systemImage: space.id == meeting.space_id ? "checkmark" : space.icon)
                    }
                }
            }

            Spacer()

            if !isRecording && !isProcessing {
                PillMenu(icon: source == "microphone_system" ? "laptopcomputer" : "mic",
                         iconColor: Ink.muted,
                         title: source == "microphone_system" ? tr("Micro + Mac", "Mic + Mac") : tr("Micro", "Mic"),
                         borderless: true) {
                    Button { source = "microphone_system" } label: {
                        Label(tr("Visio (Micro + Son du Mac)", "Video call (Mic + Mac audio)"),
                              systemImage: source == "microphone_system" ? "checkmark" : "laptopcomputer")
                    }
                    Button { source = "microphone" } label: {
                        Label(tr("Présentiel (Micro seul)", "In-person (Mic only)"),
                              systemImage: source == "microphone" ? "checkmark" : "mic")
                    }
                }
            }

            if !distinctSpeakers.isEmpty || (core.state.speakers_ready && meeting.hasTranscript) {
                GhostIconButton(symbol: "person.2", help: tr("Intervenants", "Speakers")) {
                    showSpeakersPopover.toggle()
                }
                .popover(isPresented: $showSpeakersPopover, arrowEdge: .bottom) {
                    speakersPopoverContent
                }
            }

            GhostIconButton(symbol: copied ? "checkmark" : "doc.on.doc",
                            tint: copied ? Ink.fresh : Ink.secondary,
                            help: tr("Copier en Markdown", "Copy Markdown")) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(exportMarkdown(), forType: .string)
                copied = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { copied = false }
            }

            GhostIconButton(symbol: "square.and.arrow.up", help: tr("Exporter (.md)", "Export (.md)"), action: saveMarkdownFile)

            GhostIconButton(symbol: "trash", help: tr("Corbeille", "Trash"), disabled: isRecording || isProcessing) {
                core.send("meeting_trash", ["id": meeting.id])
                onBack()
            }
        }
        .padding(.horizontal, 18)
        .padding(.top, 10)
        .padding(.bottom, 6)
    }

    // MARK: - En-tête éditorial calme

    private var headerBlock: some View {
        VStack(alignment: .leading, spacing: 12) {
            TextField(tr("Sans titre", "Untitled"), text: $title)
                .textFieldStyle(.plain)
                .font(BrandFont.serif(30, weight: .regular))
                .foregroundStyle(Ink.primary)
                .onChange(of: title) { _, val in
                    core.send("meeting_edit", ["id": meeting.id, "title": val])
                }

            // Ligne métadonnées + onglets texte discrets
            HStack(spacing: 12) {
                HStack(spacing: 6) {
                    Text(meeting.date.formatted(date: .abbreviated, time: .shortened))
                        .body(12).foregroundStyle(Ink.muted)
                    if meeting.seconds > 1 {
                        Text("·").foregroundStyle(Ink.muted.opacity(0.6))
                        Text(formatDuration(Int(meeting.seconds)))
                            .body(12).foregroundStyle(Ink.muted).monospacedDigit()
                    }
                    if !meeting.participants.isEmpty {
                        Text("·").foregroundStyle(Ink.muted.opacity(0.6))
                        Text(meeting.participants.prefix(2).joined(separator: ", "))
                            .body(12).foregroundStyle(Ink.muted).lineLimit(1)
                    }
                }

                Spacer()

                // Onglets texte épurés (pas de gros contrôle segmenté)
                HStack(spacing: 14) {
                    quietTab(.notes, label: tr("Notes", "Notes"))
                    if meeting.hasEnhanced || isEnhancing || meeting.hasTranscript {
                        quietTab(.enhanced, label: tr("Synthèse", "Summary"))
                    }
                    if !meeting.turns.isEmpty || isRecording {
                        quietTab(.transcript, label: tr("Transcript", "Transcript"))
                    }
                }
            }
        }
    }

    private func quietTab(_ target: NoteTab, label: String) -> some View {
        let active = tab == target
        return Button {
            withAnimation(Motion.snappy) { tab = target }
        } label: {
            VStack(spacing: 4) {
                Text(label)
                    .body(12.5, weight: active ? .medium : .regular)
                    .foregroundStyle(active ? Ink.primary : Ink.muted)
                ZStack {
                    Rectangle().fill(.clear).frame(height: 1.5)
                    if active {
                        Rectangle()
                            .fill(Ink.primary.opacity(0.8))
                            .frame(height: 1.5)
                            .matchedGeometryEffect(id: "noteTabLine", in: noteTabNS)
                    }
                }
            }
        }
        .buttonStyle(.plain)
    }

    // MARK: - Corps de la note

    @ViewBuilder
    private var noteBody: some View {
        Group {
            switch tab {
            case .notes:
                NativeMarkdownEditor(
                    text: $notes,
                    placeholder: tr("Prenez vos notes…", "Write your notes…"),
                    minHeight: 460,
                    showToolbar: false
                )
                .onChange(of: notes) { _, val in
                    core.send("meeting_edit", ["id": meeting.id, "notes": val])
                }

            case .enhanced:
                enhancedTabContent

            case .transcript:
                transcriptFullView
            }
        }
        .id(tab)
        .transition(.asymmetric(
            insertion: .opacity.combined(with: .offset(y: 4)),
            removal: .opacity
        ))
    }

    @ViewBuilder
    private var enhancedTabContent: some View {
            if isEnhancing {
                HStack(spacing: 10) {
                    ProgressView().controlSize(.small)
                    Text(tr("Rédaction de la synthèse (\(ai.activeProviderLabel))…", "Writing summary (\(ai.activeProviderLabel))…"))
                        .body(13).foregroundStyle(Ink.secondary)
                }
                .padding(.top, 12)
            } else if enhancedNotes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    Text(tr("Aucune synthèse générée.", "No summary yet."))
                        .body(13.5).foregroundStyle(Ink.secondary)
                    if canEnhance {
                        Button(tr("Générer la synthèse", "Generate summary"), action: triggerEnhance)
                            .buttonStyle(QuietButtonStyle())
                    }
                }
                .padding(.top, 12)
            } else {
                VStack(alignment: .leading, spacing: 14) {
                    HStack(spacing: 10) {
                        PillMenu(icon: activeRecipe?.icon ?? "doc.text",
                                 iconColor: Ink.muted,
                                 title: activeRecipe?.name ?? "Auto",
                                 borderless: true) {
                            ForEach(recipes) { recipe in
                                Button {
                                    selectedRecipeID = recipe.id
                                    core.send("meeting_edit", ["id": meeting.id, "recipe_id": recipe.id])
                                    triggerEnhance()
                                } label: {
                                    Label(recipe.name, systemImage: recipe.id == selectedRecipeID ? "checkmark" : recipe.icon)
                                }
                            }
                        }
                        Spacer()
                        Button(editingEnhanced ? tr("Aperçu", "Preview") : tr("Modifier", "Edit")) {
                            editingEnhanced.toggle()
                        }
                        .buttonStyle(.plain)
                        .body(12).foregroundStyle(Ink.muted)
                    }

                    if editingEnhanced {
                        NativeMarkdownEditor(
                            text: $enhancedNotes,
                            placeholder: tr("Synthèse…", "Summary…"),
                            minHeight: 420,
                            showToolbar: false
                        )
                        .onChange(of: enhancedNotes) { _, val in
                            core.send("meeting_edit", ["id": meeting.id, "enhanced_notes": val])
                        }
                    } else {
                        MarkdownBlockView(
                            markdown: enhancedNotes,
                            onTimestampTap: { jumpToTranscript(seconds: $0) },
                            onToggleCheckbox: { toggleEnhancedCheckbox(at: $0) }
                        )
                    }
                }
            }
    }

    // MARK: - Vue Transcript & Tiroir Live

    private var transcriptFullView: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                Field(placeholder: tr("Rechercher dans le transcript…", "Search transcript…"), text: $transcriptQuery)
                if meeting.hasTranscript {
                    Button(tr("Copier", "Copy")) {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(meeting.formattedTranscript, forType: .string)
                    }.buttonStyle(QuietButtonStyle())
                }
                if !isRecording && !isProcessing && !meeting.audio.isEmpty {
                    Button(tr("Relancer", "Re-run")) {
                        core.send("meeting_retry", ["id": meeting.id, "speakers": speakerCount])
                    }.buttonStyle(QuietButtonStyle())
                }
            }

            if meeting.turns.isEmpty {
                Text(isRecording ? tr("Écoute en cours…", "Listening…")
                     : tr("Aucun passage transcrit.", "No transcript yet."))
                    .body(13).foregroundStyle(Ink.muted).padding(.top, 8)
            } else {
                let filtered = Array(meeting.turns.enumerated()).filter { _, t in
                    transcriptQuery.isEmpty
                        || t.text.localizedCaseInsensitiveContains(transcriptQuery)
                        || meeting.speakerName(for: t).localizedCaseInsensitiveContains(transcriptQuery)
                }
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(filtered, id: \.offset) { idx, turn in
                        let highlighted = highlightedTurnIndex == idx
                        HStack(alignment: .top, spacing: 14) {
                            Text(turn.time)
                                .font(.system(size: 11.5, design: .monospaced))
                                .foregroundStyle(highlighted ? Ink.primary : Ink.muted)
                                .frame(width: 42, alignment: .leading)
                                .padding(.top, 2)
                            VStack(alignment: .leading, spacing: 3) {
                                if turn.speaker > 0 {
                                    Text(meeting.speakerName(for: turn) + (turn.overlap ? tr(" · superposé", " · overlap") : ""))
                                        .body(11.5, weight: .medium)
                                        .foregroundStyle(speakerColor(turn.speaker))
                                }
                                Text(turn.text)
                                    .body(14).foregroundStyle(Ink.primary)
                                    .lineSpacing(3)
                                    .textSelection(.enabled)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.vertical, 6)
                        .padding(.horizontal, highlighted ? 10 : 0)
                        .background(RoundedRectangle(cornerRadius: 8).fill(highlighted ? Ink.hover : .clear))
                    }
                }
            }
        }
    }

    private var liveTranscriptDrawer: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                HStack(spacing: 7) {
                    if isRecording { Circle().fill(Ink.fresh).frame(width: 6.5, height: 6.5) }
                    Text(tr("Transcript", "Transcript")).body(12.5, weight: .medium).foregroundStyle(Ink.primary)
                }
                Spacer()
                GhostIconButton(symbol: "xmark") { showTranscriptDrawer = false }
            }
            .padding(.horizontal, 14).padding(.vertical, 10)

            Rectangle().fill(Ink.hairline).frame(height: 0.8)

            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        if meeting.turns.isEmpty {
                            Text(isRecording ? tr("En écoute…", "Listening…") : tr("Aucun passage.", "Empty."))
                                .body(12.5).foregroundStyle(Ink.muted).padding(.top, 8)
                        } else {
                            ForEach(Array(meeting.turns.enumerated()), id: \.offset) { idx, turn in
                                VStack(alignment: .leading, spacing: 2) {
                                    HStack(spacing: 6) {
                                        Text(turn.time).font(.system(size: 10.5, design: .monospaced)).foregroundStyle(Ink.muted)
                                        if turn.speaker > 0 {
                                            Text(meeting.speakerName(for: turn))
                                                .body(11, weight: .medium)
                                                .foregroundStyle(speakerColor(turn.speaker))
                                        }
                                    }
                                    Text(turn.text).body(13).foregroundStyle(Ink.primary).lineSpacing(2.5)
                                        .fixedSize(horizontal: false, vertical: true)
                                        .textSelection(.enabled)
                                }
                                .padding(8)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(RoundedRectangle(cornerRadius: 8).fill(highlightedTurnIndex == idx ? Ink.hover : .clear))
                                .id(idx)
                            }
                        }
                    }
                    .padding(12)
                }
                .onChange(of: meeting.turns.count) { _, count in
                    if count > 0 { withAnimation { proxy.scrollTo(count - 1, anchor: .bottom) } }
                }
            }
        }
        .background(Ink.sidebar)
    }

    // MARK: - Chat inline & barre flottante calme

    private var inlineNoteChatPanel: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(tr("Discussion · \(ai.activeProviderLabel)", "Chat · \(ai.activeProviderLabel)"))
                    .body(12, weight: .medium).foregroundStyle(Ink.secondary)
                Spacer()
                if !noteChatMessages.isEmpty {
                    Button(tr("Effacer", "Clear")) {
                        core.send("meeting_chat_clear", ["meeting_id": meeting.id])
                    }.buttonStyle(.plain).body(11.5).foregroundStyle(Ink.muted)
                }
                GhostIconButton(symbol: "xmark") { showNoteChat = false }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)

            Rectangle().fill(Ink.hairline).frame(height: 0.8)

            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    if noteChatMessages.isEmpty {
                        Text(tr("Posez une question sur cet échange ou demandez un email de suivi.",
                                "Ask about this note or draft a follow-up email."))
                            .body(12.5).foregroundStyle(Ink.muted)
                    } else {
                        ForEach(noteChatMessages) { msg in ChatBubble(message: msg) }
                    }
                    if ai.chatting {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.small)
                            Text(tr("Rédaction…", "Writing…")).body(12).foregroundStyle(Ink.secondary)
                        }
                    }
                }
                .padding(14)
            }
            .frame(maxHeight: 260)
        }
        .background(RoundedRectangle(cornerRadius: 16).fill(Ink.canvas).shadow(color: .black.opacity(0.28), radius: 18, y: 8))
        .overlay(RoundedRectangle(cornerRadius: 16).stroke(Ink.hairline, lineWidth: 0.9))
    }

    private var floatingBottomBar: some View {
        HStack(spacing: 10) {
            if isRecording {
                HStack(spacing: 8) {
                    Oscillator(period: 1.5, autoreverses: true) { phase in
                        Circle().fill(Ink.fresh).frame(width: 7.5, height: 7.5).opacity(0.4 + 0.6 * phase)
                    }
                    Text(formatDuration(core.state.meetings.elapsed))
                        .font(.system(size: 12.5, weight: .medium, design: .monospaced))
                        .foregroundStyle(Ink.primary)
                        .contentTransition(.numericText())
                        .animation(Motion.snappy, value: core.state.meetings.elapsed)
                    HStack(spacing: 2.5) {
                        let level = max(capture.levels.max() ?? 0.2, 0.14)
                        ForEach(0..<5, id: \.self) { i in
                            let h = 4 + CGFloat(level) * CGFloat([8, 14, 17, 11, 7][i])
                            Capsule().fill(Ink.fresh.opacity(0.9)).frame(width: 2.2, height: min(17, h))
                        }
                    }
                }
                .padding(.leading, 6)

                Spacer()

                Button { showTranscriptDrawer.toggle() } label: {
                    Text(tr("Transcript", "Transcript"))
                }
                .buttonStyle(QuietButtonStyle())

                Button {
                    autoEnhanceWhenReady = true
                    core.send("meeting_stop", ["id": meeting.id])
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: "stop.fill").font(.system(size: 9))
                        Text(tr("Arrêter", "Stop"))
                    }
                    .body(12.5, weight: .medium)
                    .foregroundStyle(.white)
                    .padding(.horizontal, 14).frame(height: 30)
                    .background(Capsule().fill(Ink.coral))
                }
                .buttonStyle(.plain)
            } else if isProcessing {
                ProgressView().controlSize(.small).padding(.leading, 6)
                Text(tr("Transcription en cours…", "Transcribing…")).body(13).foregroundStyle(Ink.secondary)
                Spacer()
            } else {
                // Bouton d'écoute tactile sobre à gauche
                Button(action: startRecording) {
                    HStack(spacing: 6) {
                        Circle().fill(Ink.fresh).frame(width: 7, height: 7)
                        Text(meeting.hasTranscript ? tr("Reprendre", "Resume") : tr("Écouter", "Listen"))
                            .body(12.5, weight: .medium)
                            .foregroundStyle(Ink.primary)
                    }
                    .padding(.horizontal, 12).frame(height: 32)
                    .background(Capsule().fill(Ink.canvas))
                    .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.85))
                }
                .buttonStyle(.plain)
                .disabled(!core.state.engine.ready || core.state.busy || capture.preparingID != nil)

                TextField(tr("Poser une question…", "Ask anything"), text: $noteQuestion)
                    .textFieldStyle(.plain)
                    .body(13.5)
                    .foregroundStyle(Ink.primary)
                    .focused($bottomBarFocused)
                    .onSubmit { sendNoteQuestion(noteQuestion) }

                if noteQuestion.trimmingCharacters(in: .whitespaces).isEmpty {
                    if canEnhance {
                        PillMenu(icon: nil, title: activeRecipe?.name ?? "Auto", borderless: true) {
                            ForEach(recipes) { recipe in
                                Button {
                                    selectedRecipeID = recipe.id
                                    core.send("meeting_edit", ["id": meeting.id, "recipe_id": recipe.id])
                                } label: {
                                    Label(recipe.name, systemImage: recipe.id == selectedRecipeID ? "checkmark" : recipe.icon)
                                }
                            }
                        }
                        Button(action: triggerEnhance) {
                            Text(isEnhancing ? tr("Synthèse…", "Writing…")
                                 : (meeting.hasEnhanced ? tr("Régénérer", "Regenerate") : tr("Synthétiser", "Enhance")))
                        }
                        .buttonStyle(BlackButtonStyle())
                        .disabled(isEnhancing)
                    } else if meeting.hasTranscript {
                        Button(tr("Transcript", "Transcript")) { showTranscriptDrawer.toggle() }
                            .buttonStyle(QuietButtonStyle())
                    }
                } else {
                    Button { sendNoteQuestion(noteQuestion) } label: {
                        Image(systemName: "arrow.up")
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(Ink.buttonInk)
                            .frame(width: 28, height: 28)
                            .background(Circle().fill(Ink.buttonFill))
                    }
                    .buttonStyle(.plain)
                    .disabled(ai.chatting)
                }
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 50)
        .background(
            Capsule()
                .fill(Ink.elevated.opacity(0.95))
                .shadow(color: .black.opacity(bottomBarFocused ? 0.36 : 0.26), radius: bottomBarFocused ? 22 : 18, y: bottomBarFocused ? 9 : 7)
        )
        .overlay(Capsule().stroke(bottomBarFocused ? Ink.secondary.opacity(0.35) : Ink.hairline, lineWidth: bottomBarFocused ? 1.1 : 0.9))
        .animation(Motion.snappy, value: bottomBarFocused)
        .animation(Motion.snappy, value: noteQuestion.isEmpty)
    }

    // MARK: - Popover Intervenants

    private var speakersPopoverContent: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(tr("Intervenants", "Speakers")).body(13, weight: .medium).foregroundStyle(Ink.primary)
            if !distinctSpeakers.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(distinctSpeakers, id: \.self) { num in
                        let key = String(num)
                        HStack(spacing: 8) {
                            Circle().fill(speakerColor(num)).frame(width: 7, height: 7)
                            TextField(tr("Intervenant \(num)", "Speaker \(num)"), text: Binding(
                                get: { names[key] ?? "" },
                                set: { val in
                                    names[key] = val
                                    core.send("meeting_edit", ["id": meeting.id, "names": names])
                                }
                            ))
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 180)
                        }
                    }
                }
            }
            if core.state.speakers_ready && !meeting.audio.isEmpty {
                Divider()
                HStack {
                    Text(tr("Nombre", "Count")).body(12).foregroundStyle(Ink.secondary)
                    Picker("", selection: $speakerCount) {
                        Text(tr("Auto", "Auto")).tag(0)
                        ForEach(1...8, id: \.self) { n in Text("\(n)").tag(n) }
                    }.labelsHidden().frame(width: 80)
                    Button(tr("Relancer", "Re-run")) {
                        showSpeakersPopover = false
                        core.send("meeting_retry", ["id": meeting.id, "speakers": speakerCount])
                    }.buttonStyle(QuietButtonStyle())
                }
            }
        }
        .padding(16)
        .frame(width: 260)
    }

    // MARK: - Actions

    private func startRecording() {
        core.send("meeting_start", [
            "id": meeting.id,
            "speakers": speakerCount,
            "source": source,
        ])
    }

    private func triggerEnhance() {
        guard let recipe = activeRecipe else { return }
        let m = meeting
        let prefs = core.state.prefs
        tab = .enhanced
        Task {
            await ai.enhance(meeting: m, recipe: recipe, prefs: prefs)
        }
    }

    private func sendNoteQuestion(_ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !ai.chatting else { return }
        noteQuestion = ""
        showNoteChat = true
        let m = meeting
        let all = core.state.meetings.items
        let history = noteChatMessages
        let prefs = core.state.prefs
        Task {
            await ai.ask(question: q, meeting: m, allMeetings: all, history: history, prefs: prefs)
        }
    }

    private func toggleEnhancedCheckbox(at lineIndex: Int) {
        var lines = enhancedNotes.components(separatedBy: "\n")
        guard lines.indices.contains(lineIndex) else { return }
        let line = lines[lineIndex]
        if let r = line.range(of: "- [ ] ") {
            lines[lineIndex] = line.replacingCharacters(in: r, with: "- [x] ")
        } else if let r = line.range(of: "- [x] ") ?? line.range(of: "- [X] ") {
            lines[lineIndex] = line.replacingCharacters(in: r, with: "- [ ] ")
        } else {
            return
        }
        enhancedNotes = lines.joined(separator: "\n")
        core.send("meeting_edit", ["id": meeting.id, "enhanced_notes": enhancedNotes])
    }

    private func jumpToTranscript(seconds: Int) {
        guard !meeting.turns.isEmpty else { return }
        let target = Double(seconds)
        let bestIdx = meeting.turns.enumerated().min(by: { abs($0.element.start - target) < abs($1.element.start - target) })?.offset
        highlightedTurnIndex = bestIdx
        showTranscriptDrawer = true
    }

    private func speakerColor(_ num: Int) -> Color {
        let palette: [Color] = [Ink.indigo, Ink.fresh, Ink.amber, Color(hex: 0xB497C9), Color(hex: 0x7AB3B8), Ink.coral]
        return palette[(max(1, num) - 1) % palette.count]
    }

    private func formatDuration(_ secs: Int) -> String {
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, s) : String(format: "%02d:%02d", m, s)
    }

    private func exportMarkdown() -> String {
        var out = "# \(title)\n\n"
        out += "_\(meeting.date.formatted(date: .abbreviated, time: .shortened))_\n\n"
        if !enhancedNotes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            out += "\(enhancedNotes)\n\n"
        }
        if !notes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            out += "## \(tr("Notes", "Notes"))\n\n\(notes)\n\n"
        }
        if !meeting.turns.isEmpty {
            out += "## \(tr("Transcript", "Transcript"))\n\n\(meeting.formattedTranscript)\n"
        }
        return out
    }

    private func saveMarkdownFile() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.plainText]
        let safe = title.replacingOccurrences(of: "/", with: "-").trimmingCharacters(in: .whitespaces)
        panel.nameFieldStringValue = "\(safe.isEmpty ? "note" : safe).md"
        if panel.runModal() == .OK, let url = panel.url {
            do {
                try exportMarkdown().write(to: url, atomically: true, encoding: .utf8)
                exportError = nil
            } catch {
                exportError = error.localizedDescription
            }
        }
    }
}
