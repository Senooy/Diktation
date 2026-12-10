// Réglages : Général & Apparence, Cohere Transcribe 2 & Audio,
// Moteur IA (Apple Intelligence, Claude, Antigravity, ChatGPT, Ollama), Calendriers, Mises à jour.

import AppKit
import EventKit
import SwiftUI

enum SettingsTab: String, CaseIterable, Identifiable {
    case general, transcription, ai, calendars, updates
    var id: String { rawValue }
    var label: String {
        switch self {
        case .general: tr("Général", "General")
        case .transcription: tr("Cohere 2 & Audio", "Cohere 2 & Audio")
        case .ai: tr("Moteur IA", "AI Engine")
        case .calendars: tr("Calendriers", "Calendars")
        case .updates: tr("Mises à jour", "Updates")
        }
    }
    var icon: String {
        switch self {
        case .general: "slider.horizontal.3"
        case .transcription: "waveform"
        case .ai: "sparkles"
        case .calendars: "calendar"
        case .updates: "arrow.triangle.2.circlepath"
        }
    }
}

struct SettingsView: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var ai = AIService.shared
    @ObservedObject private var cal = CalendarService.shared
    @State private var tab: SettingsTab = .general
    @Namespace private var settingsTabNS

    @State private var anthropicKey = KeychainStore.load(account: AIProviderKind.anthropicAPI.keychainAccount)
    @State private var openaiKey = KeychainStore.load(account: AIProviderKind.openaiAPI.keychainAccount)
    @State private var aiModel = ""
    @State private var aiEndpoint = ""
    @State private var googleICS = ""
    @State private var testingAI = false
    @State private var testResult: String?
    @State private var testFailed = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                Text(tr("Réglages", "Settings")).display(32)

                HStack(spacing: 4) {
                    ForEach(SettingsTab.allCases) { item in
                        let active = tab == item
                        Button {
                            withAnimation(Motion.snappy) { tab = item }
                        } label: {
                            Text(item.label)
                                .body(12.5, weight: active ? .medium : .regular)
                                .foregroundStyle(active ? Ink.buttonInk : Ink.secondary)
                                .padding(.horizontal, 12)
                                .frame(height: 29)
                                .background {
                                    if active {
                                        Capsule()
                                            .fill(Ink.buttonFill)
                                            .matchedGeometryEffect(id: "settingsTab", in: settingsTabNS)
                                    } else {
                                        Capsule().fill(Ink.canvas)
                                            .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.85))
                                    }
                                }
                        }
                        .buttonStyle(PressStyle())
                    }
                }

                Group {
                    switch tab {
                    case .general: generalTab
                    case .transcription: transcriptionTab
                    case .ai: aiTab
                    case .calendars: calendarsTab
                    case .updates: updatesTab
                    }
                }
                .id(tab)
                .transition(.asymmetric(insertion: .opacity.combined(with: .offset(y: 5)), removal: .opacity))
                .animation(Motion.gentle, value: tab)
            }
            .frame(maxWidth: 740, alignment: .leading)
            .padding(.horizontal, 36)
            .padding(.top, 32)
            .padding(.bottom, 56)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .background(Ink.paper)
        .onAppear {
            aiModel = core.state.prefs.ai_model
            aiEndpoint = core.state.prefs.ai_endpoint
            googleICS = core.state.prefs.google_calendar_ics
            ai.refreshDetection(ollamaEndpoint: core.state.prefs.ai_endpoint)
        }
    }

    // MARK: - Général

    private var generalTab: some View {
        let s = core.state
        return VStack(alignment: .leading, spacing: 22) {
            settingsGroup(tr("Apparence", "Appearance"), subtitle: tr("Thème sombre par défaut, clair ou automatique selon macOS.", "Dark by default, light, or synced with macOS.")) {
                HStack(spacing: 8) {
                    Chip(label: tr("Sombre", "Dark"), active: s.prefs.theme == "dark") { core.setPref("theme", "dark") }
                    Chip(label: tr("Clair", "Light"), active: s.prefs.theme == "light") { core.setPref("theme", "light") }
                    Chip(label: tr("Système", "System"), active: s.prefs.theme == "system") { core.setPref("theme", "system") }
                }
                .padding(.vertical, 10)
            }

            settingsGroup(tr("Raccourci global", "Global shortcut"), subtitle: tr("Modificateurs seuls : fn, ⌃, ⌥, ⌘, ⇧, ⌥ droite, ⌘ droite.", "Modifier keys only.")) {
                ChordRecorderRow(title: tr("Dictée", "Dictation"), label: s.chord_label, recording: s.recording_chord, command: "record_chord")
            }

            settingsGroup(tr("Texte & Confidentialité", "Text & Privacy")) {
                ToggleRow(title: tr("Pastille flottante en réunion (Nub)", "Floating meeting indicator (Nub)"),
                          hint: tr("Reste discrètement au bord droit de l'écran pendant l'écoute.", "Sits discreetly on the right edge while listening."),
                          isOn: s.prefs.show_nub) { core.setPref("show_nub", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Retirer les hésitations", "Remove filler words"),
                          hint: tr("« euh », « heu », « hum »…", "“um”, “uh”, “hmm”…"),
                          isOn: s.prefs.remove_fillers) { core.setPref("remove_fillers", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Commandes vocales", "Voice commands"),
                          hint: tr("« à la ligne », « nouveau paragraphe »", "“new line”, “new paragraph”"),
                          isOn: s.prefs.voice_commands) { core.setPref("voice_commands", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Restaurer le presse-papiers", "Restore clipboard"),
                          hint: tr("Remet l'ancien contenu après le collage.", "Puts the previous clipboard back after pasting."),
                          isOn: s.prefs.restore_clipboard) { core.setPref("restore_clipboard", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Sons discrets", "Subtle sounds"),
                          hint: tr("Petit son au début et à la fin d'une dictée.", "Short sound on dictation start and stop."),
                          isOn: s.prefs.sounds) { core.setPref("sounds", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Conserver l'audio des dictées", "Keep dictation audio"),
                          hint: tr("Permet de re-transcrire ou d'analyser les intervenants.", "Allows re-transcription or speaker analysis."),
                          isOn: s.prefs.keep_audio) { core.setPref("keep_audio", $0) }
                Divider().overlay(Ink.hairline)
                ToggleRow(title: tr("Purger les dictées après 24 h", "Auto-delete dictations after 24h"),
                          hint: tr("Les notes de réunions ne sont jamais purgées automatiquement.", "Meeting notes are never auto-deleted."),
                          isOn: s.prefs.auto_delete) { core.setPref("auto_delete", $0) }
            }

            HStack {
                Text(s.data_dir).body(11).foregroundStyle(Ink.muted).lineLimit(1).truncationMode(.middle)
                Spacer()
                Button(tr("Ouvrir dans le Finder", "Reveal in Finder")) {
                    NSWorkspace.shared.open(URL(fileURLWithPath: s.data_dir))
                }.buttonStyle(QuietButtonStyle())
            }
        }
    }

    // MARK: - Cohere 2 & Audio

    private var transcriptionTab: some View {
        let s = core.state
        return VStack(alignment: .leading, spacing: 22) {
            settingsGroup(tr("Modèles Cohere Transcribe 2 (MLX FP16)", "Cohere Transcribe 2 models (MLX FP16)"), subtitle: s.engine.status) {
                ModelPicker()
            }

            settingsGroup(tr("Langue de transcription", "Transcription language"), subtitle: tr("Les 14 langues natives de Cohere Transcribe 2 + détection automatique.", "All 14 native Cohere Transcribe 2 languages + auto-detect.")) {
                FlowLayout {
                    ForEach(s.languages) { l in
                        Chip(label: l.label, active: s.prefs.language == l.code) { core.setPref("language", l.code) }
                    }
                }
                .padding(.vertical, 10)
            }

            settingsGroup(tr("Microphone", "Microphone"), subtitle: tr("Si le micro choisi est débranché, Diktation bascule sur celui du système.", "Falls back to system microphone if unplugged.")) {
                MicrophonePicker()
            }

            settingsGroup(tr("Séparation des intervenants (optionnel)", "Speaker diarization (optional)"),
                          subtitle: tr("Optionnel en réunion : sans ces modèles, Cohere Transcribe 2 génère directement des segments horodatés ultra-rapides.",
                                       "Optional for meetings: without these models, Cohere Transcribe 2 still generates fast timestamped segments.")) {
                SpeakerModelsView()
            }
        }
    }

    // MARK: - Moteur IA (Enhance & Chat)

    private var aiTab: some View {
        let s = core.state
        let selected = AIProviderKind(rawValue: s.prefs.ai_provider) ?? .auto
        return VStack(alignment: .leading, spacing: 22) {
            settingsGroup(
                tr("Fournisseur IA (Améliorer, Recettes & Chat)", "AI provider (Enhance, Recipes & Chat)"),
                subtitle: tr("Utilise vos abonnements locaux (Claude Code, Antigravity, ChatGPT/Codex), Apple Intelligence 100 % sur l'appareil, Ollama ou une clé API stockée dans le Trousseau macOS.",
                             "Uses your local subscriptions (Claude Code, Antigravity, ChatGPT/Codex), on-device Apple Intelligence, Ollama, or a Keychain-stored API key.")
            ) {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(AIProviderKind.allCases.enumerated()), id: \.element.id) { idx, kind in
                        if idx > 0 { Divider().overlay(Ink.hairline) }
                        Button {
                            core.setPref("ai_provider", kind.rawValue)
                            ai.updateActiveLabel(prefs: core.state.prefs)
                        } label: {
                            HStack(spacing: 10) {
                                Image(systemName: selected == kind ? "checkmark.circle.fill" : "circle")
                                    .foregroundStyle(selected == kind ? Ink.indigo : Ink.muted)
                                Text(kind.label).body(13, weight: selected == kind ? .medium : .regular).foregroundStyle(Ink.primary)
                                Spacer()
                                providerBadge(kind)
                            }
                            .padding(.vertical, 10)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            settingsGroup(tr("Clés API (Trousseau macOS) & Modèle", "API keys (macOS Keychain) & Model"),
                          subtitle: tr("Les clés ne sont jamais écrites en clair dans prefs.json.", "Keys are stored securely in macOS Keychain, never in prefs.json.")) {
                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Anthropic API Key (Claude)").body(11.5, weight: .medium).foregroundStyle(Ink.secondary)
                        HStack(spacing: 8) {
                            SecureField("sk-ant-…", text: $anthropicKey)
                                .textFieldStyle(.roundedBorder)
                            Button(tr("Enregistrer", "Save")) {
                                KeychainStore.save(key: anthropicKey, account: AIProviderKind.anthropicAPI.keychainAccount)
                                ai.refreshDetection(ollamaEndpoint: s.prefs.ai_endpoint)
                            }.buttonStyle(QuietButtonStyle())
                        }
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("OpenAI API Key (ChatGPT)").body(11.5, weight: .medium).foregroundStyle(Ink.secondary)
                        HStack(spacing: 8) {
                            SecureField("sk-…", text: $openaiKey)
                                .textFieldStyle(.roundedBorder)
                            Button(tr("Enregistrer", "Save")) {
                                KeychainStore.save(key: openaiKey, account: AIProviderKind.openaiAPI.keychainAccount)
                                ai.refreshDetection(ollamaEndpoint: s.prefs.ai_endpoint)
                            }.buttonStyle(QuietButtonStyle())
                        }
                    }

                    Divider().overlay(Ink.hairline)

                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(tr("Modèle (optionnel)", "Model override (optional)")).body(11.5, weight: .medium).foregroundStyle(Ink.secondary)
                            Field(placeholder: tr("Défaut du fournisseur", "Provider default"), text: $aiModel) {
                                core.setPref("ai_model", aiModel)
                            }
                            .onChange(of: aiModel) { _, v in core.setPref("ai_model", v) }
                        }
                        VStack(alignment: .leading, spacing: 4) {
                            Text("Endpoint Ollama / OpenAI").body(11.5, weight: .medium).foregroundStyle(Ink.secondary)
                            Field(placeholder: "http://127.0.0.1:11434", text: $aiEndpoint) {
                                core.setPref("ai_endpoint", aiEndpoint)
                                ai.refreshDetection(ollamaEndpoint: aiEndpoint)
                            }
                            .onChange(of: aiEndpoint) { _, v in core.setPref("ai_endpoint", v) }
                        }
                    }

                    HStack(spacing: 10) {
                        Button(testingAI ? tr("Test en cours…", "Testing…") : tr("Tester le moteur IA", "Test AI connection")) {
                            testingAI = true
                            testResult = nil
                            let prefs = core.state.prefs
                            Task {
                                let res = await ai.testConnection(prefs: prefs)
                                testingAI = false
                                switch res {
                                case .success(let msg): testResult = msg; testFailed = false
                                case .failure(let err): testResult = err.localizedDescription; testFailed = true
                                }
                            }
                        }
                        .buttonStyle(BlackButtonStyle())
                        .disabled(testingAI)

                        Button(tr("Actualiser la détection", "Re-detect CLIs")) {
                            ai.refreshDetection(ollamaEndpoint: s.prefs.ai_endpoint)
                        }
                        .buttonStyle(QuietButtonStyle())

                        if let testResult {
                            Text(testResult).body(12).foregroundStyle(testFailed ? Ink.coral : Ink.fresh).lineLimit(2)
                        }
                    }
                    .padding(.top, 4)
                }
                .padding(.vertical, 10)
            }
        }
    }

    @ViewBuilder
    private func providerBadge(_ kind: AIProviderKind) -> some View {
        switch kind {
        case .claudeCLI:
            statusPill(ok: ai.detected.claudePath != nil, okText: tr("Détecté", "Detected"), offText: tr("Absent", "Not found"))
        case .agyCLI:
            statusPill(ok: ai.detected.agyPath != nil, okText: tr("Détecté", "Detected"), offText: tr("Absent", "Not found"))
        case .codexCLI:
            statusPill(ok: ai.detected.codexPath != nil, okText: tr("Détecté", "Detected"), offText: tr("Absent", "Not found"))
        case .ollama:
            statusPill(ok: !ai.detected.ollamaModels.isEmpty,
                       okText: "\(ai.detected.ollamaModels.count) " + tr("modèles", "models"),
                       offText: tr("Hors ligne", "Offline"))
        case .anthropicAPI:
            statusPill(ok: ai.detected.hasAnthropicKey, okText: tr("Clé prête", "Key saved"), offText: tr("Non configuré", "Not set"))
        case .openaiAPI:
            statusPill(ok: ai.detected.hasOpenAIKey, okText: tr("Clé prête", "Key saved"), offText: tr("Non configuré", "Not set"))
        case .apple:
            statusPill(ok: core.state.llm.state != "unavailable", okText: tr("Sur ce Mac", "On-device"), offText: tr("Indisponible", "Unavailable"))
        case .auto:
            Text(ai.activeProviderLabel).body(11).foregroundStyle(Ink.indigo)
        }
    }

    private func statusPill(ok: Bool, okText: String, offText: String) -> some View {
        Text(ok ? okText : offText)
            .font(.system(size: 10.5, weight: .medium))
            .foregroundStyle(ok ? Ink.fresh : Ink.muted)
            .padding(.horizontal, 7).padding(.vertical, 3)
            .background(Capsule().fill(ok ? Ink.fresh.opacity(0.14) : Ink.elevated))
    }

    // MARK: - Calendriers

    private var calendarsTab: some View {
        let s = core.state
        return VStack(alignment: .leading, spacing: 22) {
            settingsGroup(
                tr("Apple Calendar (local)", "Apple Calendar (local)"),
                subtitle: tr("Lit vos événements locaux (iCloud, Google ou Exchange déjà synchronisés dans Calendrier macOS) pour afficher la carte « À venir ».",
                             "Reads events from macOS Calendar (iCloud, Google, or Exchange accounts already added to macOS) for the “Coming up” card.")
            ) {
                ToggleRow(title: tr("Activer Apple Calendar", "Enable Apple Calendar"),
                          hint: cal.appleAuthorized ? tr("Accès autorisé · \(cal.events.filter { $0.source == "apple" }.count) événements à venir", "Access granted · \(cal.events.filter { $0.source == "apple" }.count) upcoming events")
                              : tr("Autorisation macOS requise pour lire l'agenda.", "macOS permission required to read events."),
                          isOn: s.prefs.apple_calendar_enabled) {
                    core.setPref("apple_calendar_enabled", $0)
                    cal.refresh()
                }
                if s.prefs.apple_calendar_enabled && !cal.appleAuthorized {
                    Divider().overlay(Ink.hairline)
                    HStack {
                        Text(tr("Accordez l'accès en lecture à Calendrier macOS.", "Grant read access to macOS Calendar."))
                            .body(12).foregroundStyle(Ink.secondary)
                        Spacer()
                        Button(tr("Autoriser Apple Calendar", "Allow Apple Calendar")) {
                            cal.requestAppleAccess()
                        }.buttonStyle(BlackButtonStyle())
                    }
                    .padding(.vertical, 10)
                }
            }

            settingsGroup(
                tr("Google Agenda (flux iCal secret)", "Google Calendar (secret iCal URL)"),
                subtitle: tr("Dans Google Agenda → Paramètres de l'agenda → « Adresse secrète au format iCal » (.ics). Collez une URL par ligne (aucune clé Google Cloud requise).",
                             "In Google Calendar → Settings → “Secret address in iCal format” (.ics). Paste one URL per line (no Google Cloud app needed).")
            ) {
                VStack(alignment: .leading, spacing: 10) {
                    TextEditor(text: $googleICS)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Ink.primary)
                        .scrollContentBackground(.hidden)
                        .padding(10)
                        .frame(height: 82)
                        .background(RoundedRectangle(cornerRadius: 8).fill(Ink.elevated))
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(Ink.hairline, lineWidth: 0.9))

                    HStack {
                        if let err = cal.error {
                            Text(err).body(11.5).foregroundStyle(Ink.coral).lineLimit(2)
                        } else {
                            let count = cal.events.filter { $0.source == "google" }.count
                            Text(tr("\(count) événement(s) Google Agenda synchronisé(s)", "\(count) Google Calendar event(s) synced"))
                                .body(11.5).foregroundStyle(Ink.secondary)
                        }
                        Spacer()
                        Button(tr("Enregistrer & synchroniser", "Save & sync")) {
                            core.setPref("google_calendar_ics", googleICS)
                            cal.refresh()
                        }.buttonStyle(BlackButtonStyle())
                    }
                }
                .padding(.vertical, 10)
            }
        }
    }

    // MARK: - Mises à jour

    private var updatesTab: some View {
        settingsGroup(tr("Mises à jour automatiques (Sparkle)", "Automatic updates (Sparkle)")) {
            UpdateSettings()
        }
    }

    private func settingsGroup<Content: View>(_ title: String, subtitle: String? = nil, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            SectionHeader(title: title, subtitle: subtitle)
            Card(padding: 0) {
                VStack(alignment: .leading, spacing: 0) { content() }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 4)
            }
        }
    }
}

// MARK: - Composants partagés (Micro, Modèles Cohere 2, Raccourci)

struct ChordRecorderRow: View {
    @EnvironmentObject var core: CoreModel
    let title: String
    let label: String
    let recording: Bool
    let command: String

    var body: some View {
        HStack(spacing: 12) {
            Text(title).body(13).foregroundStyle(Ink.primary)
            Spacer()
            if recording {
                ListeningLabel()
            } else {
                ChordView(label: label)
            }
            Button(recording ? tr("Annuler", "Cancel") : tr("Modifier", "Change")) {
                core.send(command, ["on": !recording])
            }
            .buttonStyle(QuietButtonStyle())
        }
        .padding(.vertical, 10)
    }
}

struct MicrophonePicker: View {
    @EnvironmentObject var core: CoreModel

    var body: some View {
        let s = core.state
        let chosen = s.prefs.microphone
        let systemLabel = tr("Micro du système", "System microphone") + (s.default_microphone.map { " · \($0)" } ?? "")
        VStack(alignment: .leading, spacing: 0) {
            row(systemLabel, icon: "gearshape", selected: chosen.isEmpty) { core.setPref("microphone", "") }
            ForEach(s.microphones, id: \.self) { name in
                Divider().overlay(Ink.hairline)
                row(name, icon: icon(for: name), selected: chosen == name) { core.setPref("microphone", name) }
            }
            if !chosen.isEmpty && !s.microphones.isEmpty && !s.microphones.contains(chosen) {
                Divider().overlay(Ink.hairline)
                row(chosen + tr(" (débranché)", " (unplugged)"), icon: "mic.slash", selected: true, dimmed: true) {}
            }
            Divider().overlay(Ink.hairline)
            HStack {
                Spacer()
                Button(tr("Actualiser la liste", "Refresh list")) { core.send("list_mics") }
                    .buttonStyle(QuietButtonStyle())
            }
            .padding(.vertical, 8)
        }
        .onAppear { core.send("list_mics") }
    }

    private func row(_ label: String, icon: String, selected: Bool, dimmed: Bool = false, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: 13)).frame(width: 18).foregroundStyle(Ink.secondary)
                Text(label).body(13).foregroundStyle(dimmed ? Ink.muted : Ink.primary).lineLimit(1)
                Spacer()
                if selected {
                    Image(systemName: "checkmark").font(.system(size: 12, weight: .semibold)).foregroundStyle(Ink.indigo)
                }
            }
            .padding(.vertical, 10)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func icon(for name: String) -> String {
        let n = name.lowercased()
        if n.contains("airpods") || n.contains("headphone") || n.contains("casque") { return "headphones" }
        if n.contains("macbook") || n.contains("intégré") || n.contains("built-in") { return "laptopcomputer" }
        if n.contains("iphone") { return "iphone" }
        return "mic"
    }
}

struct ModelPicker: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var downloader = ModelDownloader.shared

    var body: some View {
        let s = core.state
        let current = s.models.first(where: \.loaded)?.file ?? s.prefs.model
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(s.catalog.enumerated()), id: \.element.id) { i, m in
                if i > 0 { Divider().overlay(Ink.hairline) }
                row(m, selected: m.installed && m.file == current, s: s)
            }
            Text(tr("Cohere Transcribe 2 tourne exclusivement en local sur le GPU Apple Silicon (MLX FP16) : ~55 ms en dictée, >200× le temps réel en réunion.",
                    "Cohere Transcribe 2 runs exclusively locally on the Apple Silicon GPU (MLX FP16): ~55 ms for dictation, >200× real-time for meetings."))
                .body(11.5).foregroundStyle(Ink.muted).fixedSize(horizontal: false, vertical: true)
                .padding(.vertical, 10)
        }
    }

    @ViewBuilder
    private func row(_ m: CatalogModel, selected: Bool, s: AppState) -> some View {
        let downloading = downloader.model?.file == m.file && downloader.isActive
        let failed: String? = {
            if downloader.model?.file == m.file, case .failed(let msg) = downloader.phase { return msg }
            return nil
        }()
        HStack(alignment: .center, spacing: 12) {
            Image(systemName: selected ? "checkmark.circle.fill" : (m.installed ? "circle" : "arrow.down.circle"))
                .font(.system(size: 15))
                .foregroundStyle(selected ? Ink.fresh : Ink.muted)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 6) {
                    Text(m.title).body(13, weight: selected ? .semibold : .regular).foregroundStyle(Ink.primary)
                    if m.recommended {
                        Text(tr("Recommandé", "Recommended"))
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(Ink.indigo)
                            .padding(.horizontal, 6).padding(.vertical, 2)
                            .background(Capsule().fill(Ink.lavender))
                    }
                }
                if downloading {
                    VStack(alignment: .leading, spacing: 4) {
                        ProgressView(value: downloader.progress).progressViewStyle(.linear).tint(Ink.indigo).frame(maxWidth: 260)
                        Text(downloader.phase == .verifying ? tr("Vérification SHA-256…", "Verifying SHA-256…")
                             : "\(ModelDownloader.format(bytes: downloader.received)) / \(ModelDownloader.format(bytes: downloader.total))"
                               + (downloader.speed > 0 ? " · " + ModelDownloader.format(speed: downloader.speed) : ""))
                            .body(11).foregroundStyle(Ink.muted)
                    }
                } else if let failed {
                    Text(failed).body(11).foregroundStyle(Ink.coral).lineLimit(2)
                } else {
                    Text([ModelDownloader.format(bytes: m.bytes),
                          m.subtitle.isEmpty ? nil : m.subtitle,
                          m.supports_language ? nil : tr("langue non prise en charge", "language unsupported")]
                        .compactMap { $0 }.joined(separator: " · "))
                        .body(11.5).foregroundStyle(m.supports_language ? Ink.secondary : Ink.coral)
                }
            }
            Spacer()
            if downloading {
                Button(tr("Pause", "Pause")) { downloader.cancel() }.buttonStyle(QuietButtonStyle())
            } else if m.installed {
                if !selected {
                    Button(tr("Utiliser", "Use")) { core.setPref("model", m.file) }.buttonStyle(QuietButtonStyle())
                }
            } else {
                Button(failed != nil || (downloader.model?.file == m.file && downloader.phase == .cancelled)
                       ? tr("Reprendre", "Resume") : tr("Télécharger", "Download")) {
                    if downloader.model?.file == m.file { downloader.retry() } else { downloader.start(m, into: s.install_dir) }
                }
                .buttonStyle(QuietButtonStyle())
                .disabled(downloader.isActive)
            }
        }
        .padding(.vertical, 10)
    }
}
