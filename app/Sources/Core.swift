// Pont vers le cœur Rust (src/ffi.rs) : état décodé, commandes, pastille.

import AppKit
import Foundation
import OSLog

private let coreLog = Logger(subsystem: "dev.local.diktation", category: "core")

// MARK: - État envoyé par le cœur

struct SpeakerTurn: Decodable, Equatable {
    let start: Double
    let end: Double
    let speaker: Int
    let text: String
    let overlap: Bool

    var label: String { tr("Intervenant \(speaker)", "Speaker \(speaker)") }
    var time: String { String(format: "%02d:%02d", Int(start) / 60, Int(start) % 60) }
}

struct HistoryEntry: Decodable, Identifiable, Equatable {
    let id: Int64
    let at: Int64
    let text: String
    let app: String
    let seconds: Double
    let millis: Int64
    let has_audio: Bool
    let turns: [SpeakerTurn]

    var date: Date { Date(timeIntervalSince1970: TimeInterval(at)) }
}

struct Stats: Decodable, Equatable {
    let count: Int
    let words: Int
    let seconds: Double
}

struct EngineState: Decodable, Equatable {
    let ready: Bool
    let failed: Bool
    let status: String
}

struct LlmState: Decodable, Equatable {
    let state: String
    let reason: String
}

struct ModelFile: Decodable, Equatable, Identifiable {
    let file: String
    let label: String
    let loaded: Bool
    var id: String { file }
}

struct Language: Decodable, Equatable, Identifiable {
    let code: String
    let label: String
    var id: String { code }
}

struct CategoryInfo: Decodable, Equatable, Identifiable {
    let id: String
    let label: String
    let examples: String
    let tone: String
}

/// Modèle téléchargeable (Cohere Transcribe 2 multi-fichiers ou diarisation).
struct CatalogModel: Decodable, Equatable, Identifiable, Sendable {
    struct File: Decodable, Equatable, Sendable {
        let name: String
        let url: String
        let bytes: Int64
        let sha256: String
    }
    let file: String
    let title: String
    let subtitle: String
    let label: String
    /// Taille totale exacte de tous les fichiers à télécharger.
    let bytes: Int64
    /// `cohere2` (MLX FP16) ou `diarization` (Pyannote / TitaNet).
    let engine: String
    /// Archive tar.bz2 à extraire dans `archive_dir` (pour Pyannote).
    let archive: Bool
    let archive_dir: String
    let files: [File]
    /// Prend en charge la langue de dictée choisie.
    let supports_language: Bool
    let recommended: Bool
    let installed: Bool
    var id: String { file }
}

struct ToneInfo: Decodable, Equatable, Identifiable {
    let id: String
    let label: String
}

struct Snippet: Codable, Equatable, Hashable {
    var trigger: String
    var text: String
}

struct Replacement: Codable, Equatable, Hashable {
    var from: String
    var to: String
}

/// Réglages, lus pour l'affichage. L'écriture passe par `CoreModel.setPref`
/// sur le JSON brut, pour ne jamais perdre un champ que Swift ne connaît pas.
struct Prefs: Decodable, Equatable {
    var language: String = "fr"
    var model: String = ""
    var dictionary: [String] = []
    var replacements: [Replacement] = []
    var snippets: [Snippet] = []
    var remove_fillers = true
    var voice_commands = true
    var sounds = true
    var keep_audio = true
    var auto_delete = false
    var restore_clipboard = true
    var rewrite = true
    var command = true
    var microphone = ""
    var theme = "dark"
    var ai_provider = "auto"
    var ai_model = ""
    var ai_endpoint = "http://127.0.0.1:11434"
    var apple_calendar_enabled = true
    var google_calendar_ics = ""
    var show_nub = true

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func get<T: Decodable>(_ k: Key, _ d: T) -> T { (try? c.decode(T.self, forKey: k)) ?? d }
        language = get(.language, "fr")
        model = get(.model, "")
        dictionary = get(.dictionary, [])
        replacements = get(.replacements, [])
        snippets = get(.snippets, [])
        remove_fillers = get(.remove_fillers, true)
        voice_commands = get(.voice_commands, true)
        sounds = get(.sounds, true)
        keep_audio = get(.keep_audio, true)
        auto_delete = get(.auto_delete, false)
        restore_clipboard = get(.restore_clipboard, true)
        rewrite = get(.rewrite, true)
        command = get(.command, true)
        microphone = get(.microphone, "")
        theme = get(.theme, "dark")
        ai_provider = get(.ai_provider, "auto")
        ai_model = get(.ai_model, "")
        ai_endpoint = get(.ai_endpoint, "http://127.0.0.1:11434")
        apple_calendar_enabled = get(.apple_calendar_enabled, true)
        google_calendar_ics = get(.google_calendar_ics, "")
        show_nub = get(.show_nub, true)
    }

    enum Key: String, CodingKey {
        case language, model, dictionary, replacements, snippets, remove_fillers, voice_commands, sounds,
             keep_audio, auto_delete, restore_clipboard, rewrite, command, microphone,
             theme, ai_provider, ai_model, ai_endpoint, apple_calendar_enabled, google_calendar_ics, show_nub
    }
}

struct SpaceEntry: Decodable, Equatable, Identifiable, Sendable {
    let id: String
    let name: String
    let icon: String
    let color: String
    let sort_order: Int
}

struct RecipeEntry: Decodable, Equatable, Identifiable, Sendable {
    let id: String
    let name: String
    let icon: String
    let prompt: String
    let is_builtin: Bool
}

struct ChatMessageEntry: Decodable, Equatable, Identifiable, Sendable {
    let id: Int64
    let meeting_id: Int64?
    let role: String
    let content: String
    let created_at: Int64

    var date: Date { Date(timeIntervalSince1970: Double(created_at)) }
}

struct MeetingEntry: Decodable, Equatable, Identifiable {
    let id: Int64
    let at: Int64
    let title: String
    let notes: String
    let enhanced_notes: String
    let recipe_id: String
    let space_id: String
    let status: String
    let seconds: Double
    let turns: [SpeakerTurn]
    let names: [String: String]
    let participants: [String]
    let calendar_uid: String
    let deleted_at: Int64
    let error: String
    let audio: String
    let language: String
    let model: String
    let speaker_count: Int
    let detail_loaded: Bool
    let source: String
    let search_blob: String

    var date: Date { Date(timeIntervalSince1970: Double(at)) }
    var hasTranscript: Bool { !turns.isEmpty }
    var hasEnhanced: Bool { !enhanced_notes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var statusLabel: String {
        switch status {
        case "draft": tr("Brouillon", "Draft")
        case "recording": tr("En écoute", "Listening")
        case "processing": tr("Transcription…", "Transcribing…")
        case "ready": tr("Prête", "Ready")
        case "interrupted": tr("Interrompue", "Interrupted")
        default: tr("À reprendre", "Needs retry")
        }
    }

    func speakerName(for turn: SpeakerTurn) -> String {
        if turn.speaker == 0 { return tr("Transcription", "Transcript") }
        let key = String(turn.speaker)
        if let custom = names[key], !custom.trimmingCharacters(in: .whitespaces).isEmpty {
            return custom
        }
        return turn.label
    }

    var formattedTranscript: String {
        turns.map { t in
            let who = t.speaker > 0 ? "\(speakerName(for: t)): " : ""
            return "[\(t.time)] \(who)\(t.text)"
        }.joined(separator: "\n")
    }
}

struct MeetingsState: Decodable, Equatable {
    var items: [MeetingEntry] = []
    var trashed: [MeetingEntry] = []
    var spaces: [SpaceEntry] = []
    var recipes: [RecipeEntry] = []
    var chat: [ChatMessageEntry] = []
    var recording_id: Int64?
    var processing_id: Int64?
    var selected_id: Int64?
    var elapsed: Int = 0
    var error: String?
}

struct AppState: Decodable, Equatable {
    var prefs = Prefs()
    var meetings = MeetingsState()
    var chord_label = "fn"
    var command_chord_label = "fn + ⌃"
    var history: [HistoryEntry] = []
    var stats = Stats(count: 0, words: 0, seconds: 0)
    var engine = EngineState(ready: false, failed: false, status: tr("Démarrage…", "Starting…"))
    var accessibility = true
    var hotkey_active = false
    var fn_conflict = false
    var llm = LlmState(state: "unknown", reason: "")
    var recording_chord = false
    var recording_command = false
    var last_error: String?
    var busy = false
    var models: [ModelFile] = []
    var catalog: [CatalogModel] = []
    var speaker_models: [CatalogModel] = []
    var speakers_ready = false
    var analysis_id: Int64?
    var retranscribing_id: Int64?
    var install_dir = ""
    var audio_started = false
    var microphones: [String] = []
    var default_microphone: String?
    var model_dirs: [String] = []
    var data_dir = ""
    var languages: [Language] = []
    var categories: [CategoryInfo] = []
    var tones: [ToneInfo] = []
}

struct PillState: Decodable, Equatable {
    var visible = false
    var mode = "listening"
    var hands_free = false
    var command = false
    var secs = 0
    var message = ""
    var levels: [Double] = Array(repeating: 0, count: 18)
    var bundle_id = ""
}

// MARK: - Modèle observé par l'interface

@MainActor
final class CoreModel: ObservableObject {
    static let shared = CoreModel()

    @Published private(set) var state = AppState()
    @Published private(set) var pill = PillState()
    /// Reflet observable de `CoreModel.onboarded` : la fenêtre bascule de
    /// l'accueil à la fenêtre principale quand il passe à vrai.
    @Published private(set) var isOnboarded = CoreModel.onboarded
    private var rawPrefs: [String: Any] = [:]

    private init() {}

    /// Accueil terminé (premier lancement fait).
    static var onboarded: Bool {
        get { UserDefaults.standard.bool(forKey: "onboarded") }
        set { UserDefaults.standard.set(newValue, forKey: "onboarded") }
    }

    /// Dernière étape de l'accueil : mémorise et révèle la fenêtre principale.
    func finishOnboarding() {
        CoreModel.onboarded = true
        isOnboarded = true
    }

    func start() {
        // Langue du cœur, et autorisations retenues tant que l'accueil n'est
        // pas terminé (il les demande à l'étape qui les explique).
        setenv("DIKTATION_LANG", L10n.code, 1)
        setenv("DIKTATION_ONBOARDING", CoreModel.onboarded ? "0" : "1", 1)
        _ = dk_start({ event, _ in
            guard let event else { return }
            let data = Data(bytes: event, count: strlen(event))
            Task { @MainActor in CoreModel.shared.handle(data) }
        }, nil)
    }

    private func handle(_ data: Data) {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let type = obj["type"] as? String else { return }
        switch type {
        case "changed":
            refresh()
        case "pill":
            if let p = try? JSONDecoder().decode(PillState.self, from: data) {
                // 30 événements par seconde pendant l'écoute : publier chacun
                // redessinerait toute la fenêtre. Seul l'essai de l'accueil
                // affiche les niveaux en direct ; ailleurs, on ne publie que
                // les changements de mode.
                if !isOnboarded || p.visible != pill.visible || p.mode != pill.mode || p.hands_free != pill.hands_free
                    || p.command != pill.command || p.message != pill.message || p.bundle_id != pill.bundle_id {
                    pill = p
                }
                PillPanel.shared.update(p)
            }
        default:
            break
        }
    }

    func refresh() {
        guard let ptr = dk_state() else { return }
        defer { dk_free(ptr) }
        let data = Data(bytes: ptr, count: strlen(ptr))
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let prefs = obj["prefs"] as? [String: Any] {
            rawPrefs = prefs
        }
        do {
            let s = try JSONDecoder().decode(AppState.self, from: data)
            if s != state {
                state = s
                MeetingCapture.shared.reconcile(recordingID: s.meetings.recording_id)
                FloatingNubController.shared.sync(state: s)
            }
        } catch {
            coreLog.error("Échec décodage AppState : \(error.localizedDescription, privacy: .public)")
        }
    }

    // MARK: Commandes

    func send(_ cmd: String, _ args: [String: Any] = [:]) {
        if cmd == "meeting_start", args["source"] as? String == "microphone_system", let id = args["id"] as? Int64 {
            MeetingCapture.shared.start(id: id, speakers: args["speakers"] as? Int ?? 0, microphone: state.prefs.microphone)
            return
        }
        if cmd == "meeting_stop", let id = args["id"] as? Int64, MeetingCapture.shared.handles(id) {
            Task { await MeetingCapture.shared.stop(id: id) }
            return
        }
        sendRaw(cmd, args)
    }

    func sendRaw(_ cmd: String, _ args: [String: Any] = [:]) {
        var payload = args
        payload["cmd"] = cmd
        guard let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8) else { return }
        json.withCString { dk_send($0) }
    }

    /// Change un réglage et renvoie l'ensemble au cœur.
    func setPref(_ key: String, _ value: Any) {
        rawPrefs[key] = value
        send("set_prefs", ["prefs": rawPrefs])
    }

    func setTone(category: String, tone: String) {
        var tones = rawPrefs["tones"] as? [String: Any] ?? [:]
        tones[category] = tone
        setPref("tones", tones)
    }

    func setSnippets(_ list: [Snippet]) {
        setPref("snippets", list.map { ["trigger": $0.trigger, "text": $0.text] })
    }

    func setReplacements(_ list: [Replacement]) {
        setPref("replacements", list.map { ["from": $0.from, "to": $0.to] })
    }
}
