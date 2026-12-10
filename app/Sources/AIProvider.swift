// Orchestrateur IA multi-fournisseurs pour Enhance notes, Recettes et Chat :
// - Apple Intelligence natif (diktation-llm, map-reduce automatique pour les réunions longues)
// - Abonnements CLI locaux officiels : Claude Code (`claude`), Antigravity (`agy`), Codex/ChatGPT (`codex`)
// - Ollama local (API /api/chat)
// - API officielles Anthropic (Claude) & OpenAI (ChatGPT) avec clés stockées dans le Trousseau macOS.

import Foundation
import Security

enum AIProviderKind: String, CaseIterable, Identifiable, Sendable {
    case auto
    case apple
    case claudeCLI = "claude_cli"
    case agyCLI = "agy_cli"
    case codexCLI = "codex_cli"
    case ollama
    case anthropicAPI = "anthropic_api"
    case openaiAPI = "openai_api"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .auto: tr("Automatique (meilleur disponible)", "Automatic (best available)")
        case .apple: tr("Apple Intelligence (100 % local)", "Apple Intelligence (100% on-device)")
        case .claudeCLI: tr("Claude (abonnement via CLI `claude`)", "Claude (subscription via `claude` CLI)")
        case .agyCLI: tr("Antigravity (abonnement via CLI `agy`)", "Antigravity (subscription via `agy` CLI)")
        case .codexCLI: tr("ChatGPT / Codex (abonnement via CLI `codex`)", "ChatGPT / Codex (subscription via `codex` CLI)")
        case .ollama: tr("Ollama (modèle local)", "Ollama (local model)")
        case .anthropicAPI: tr("Claude API (clé Anthropic)", "Claude API (Anthropic key)")
        case .openaiAPI: tr("ChatGPT API (clé OpenAI)", "ChatGPT API (OpenAI key)")
        }
    }

    var shortName: String {
        switch self {
        case .auto: "Auto"
        case .apple: "Apple Intelligence"
        case .claudeCLI: "Claude"
        case .agyCLI: "Antigravity"
        case .codexCLI: "ChatGPT"
        case .ollama: "Ollama"
        case .anthropicAPI: "Claude API"
        case .openaiAPI: "ChatGPT API"
        }
    }

    var needsAPIKey: Bool { self == .anthropicAPI || self == .openaiAPI }
    var keychainAccount: String { "ai-key-\(rawValue)" }
}

enum KeychainStore {
    private static let service = "dev.local.diktation.ai"

    static func save(key: String, account: String) {
        let trimmed = key.trimmingCharacters(in: .whitespacesAndNewlines)
        delete(account: account)
        guard !trimmed.isEmpty, let data = trimmed.data(using: .utf8) else { return }
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecValueData as String: data,
        ]
        SecItemAdd(query as CFDictionary, nil)
    }

    static func load(account: String) -> String {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var result: AnyObject?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess, let data = result as? Data, let value = String(data: data, encoding: .utf8) else {
            return ""
        }
        return value
    }

    static func delete(account: String) {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
    }
}

struct AIStatusSnapshot: Sendable {
    let claudePath: String?
    let agyPath: String?
    let codexPath: String?
    let ollamaModels: [String]
    let hasAnthropicKey: Bool
    let hasOpenAIKey: Bool
}

struct AIRequestConfig: Sendable {
    let provider: AIProviderKind
    let model: String
    let endpoint: String
    let language: String
    let anthropicKey: String
    let openaiKey: String
    let claudePath: String?
    let agyPath: String?
    let codexPath: String?
    let ollamaModels: [String]
    let appleAvailable: Bool
}

@MainActor
final class AIService: ObservableObject {
    static let shared = AIService()

    @Published private(set) var enhancingID: Int64?
    @Published private(set) var chatting = false
    @Published private(set) var lastError: String?
    @Published private(set) var activeProviderLabel: String = "Apple Intelligence"
    @Published private(set) var detected = AIStatusSnapshot(
        claudePath: nil, agyPath: nil, codexPath: nil, ollamaModels: [],
        hasAnthropicKey: false, hasOpenAIKey: false
    )

    private init() {
        refreshDetection()
    }

    func refreshDetection(ollamaEndpoint: String = "http://127.0.0.1:11434") {
        Task.detached(priority: .utility) {
            let claude = Self.findExecutable("claude")
            let agy = Self.findExecutable("agy")
            let codex = Self.findExecutable("codex")
            let models = await Self.fetchOllamaModels(endpoint: ollamaEndpoint)
            let hasAnth = !KeychainStore.load(account: AIProviderKind.anthropicAPI.keychainAccount).isEmpty
            let hasOpen = !KeychainStore.load(account: AIProviderKind.openaiAPI.keychainAccount).isEmpty
            let snap = AIStatusSnapshot(
                claudePath: claude, agyPath: agy, codexPath: codex, ollamaModels: models,
                hasAnthropicKey: hasAnth, hasOpenAIKey: hasOpen
            )
            await MainActor.run {
                self.detected = snap
                self.updateActiveLabel(prefs: CoreModel.shared.state.prefs)
            }
        }
    }

    func updateActiveLabel(prefs: Prefs) {
        let cfg = makeConfig(prefs: prefs)
        activeProviderLabel = Self.resolveProvider(cfg).shortName
    }

    private func makeConfig(prefs: Prefs) -> AIRequestConfig {
        let kind = AIProviderKind(rawValue: prefs.ai_provider) ?? .auto
        let appleOK = CoreModel.shared.state.llm.state != "unavailable"
        return AIRequestConfig(
            provider: kind,
            model: prefs.ai_model,
            endpoint: prefs.ai_endpoint.isEmpty ? "http://127.0.0.1:11434" : prefs.ai_endpoint,
            language: prefs.language,
            anthropicKey: KeychainStore.load(account: AIProviderKind.anthropicAPI.keychainAccount),
            openaiKey: KeychainStore.load(account: AIProviderKind.openaiAPI.keychainAccount),
            claudePath: detected.claudePath,
            agyPath: detected.agyPath,
            codexPath: detected.codexPath,
            ollamaModels: detected.ollamaModels,
            appleAvailable: appleOK
        )
    }

    /// Fusionne les notes personnelles brutes + la transcription complète selon la Recette choisie.
    func enhance(meeting: MeetingEntry, recipe: RecipeEntry, prefs: Prefs) async {
        guard enhancingID == nil else { return }
        enhancingID = meeting.id
        lastError = nil
        let cfg = makeConfig(prefs: prefs)
        let chosen = Self.resolveProvider(cfg)
        activeProviderLabel = chosen.shortName

        let title = meeting.title
        let rawNotes = meeting.notes
        let transcript = meeting.formattedTranscript
        let participants = meeting.participants
        let recipePrompt = recipe.prompt
        let recipeId = recipe.id

        guard !rawNotes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !transcript.isEmpty else {
            lastError = tr("Ajoutez quelques notes ou enregistrez la réunion avant d'améliorer la note.",
                           "Add some notes or record the meeting before enhancing.")
            enhancingID = nil
            return
        }

        let result: Result<String, Error> = await Task.detached(priority: .userInitiated) {
            do {
                let output = try await Self.runEnhance(
                    title: title,
                    rawNotes: rawNotes,
                    transcript: transcript,
                    participants: participants,
                    recipePrompt: recipePrompt,
                    cfg: cfg
                )
                return .success(output)
            } catch {
                return .failure(error)
            }
        }.value

        enhancingID = nil
        switch result {
        case .success(let markdown):
            CoreModel.shared.send("meeting_edit", [
                "id": meeting.id,
                "enhanced_notes": markdown,
                "recipe_id": recipeId,
            ])
        case .failure(let error):
            lastError = error.localizedDescription
        }
    }

    /// Pose une question sur la note active ou sur l'ensemble des notes (Chat / Ask anything).
    func ask(
        question: String,
        meeting: MeetingEntry?,
        allMeetings: [MeetingEntry],
        history: [ChatMessageEntry],
        prefs: Prefs
    ) async {
        let trimmed = question.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !chatting else { return }
        chatting = true
        lastError = nil
        let cfg = makeConfig(prefs: prefs)
        activeProviderLabel = Self.resolveProvider(cfg).shortName

        var addArgs: [String: Any] = ["role": "user", "content": trimmed]
        if let mid = meeting?.id { addArgs["meeting_id"] = mid }
        CoreModel.shared.send("meeting_chat_add", addArgs)

        let contextText = Self.buildChatContext(meeting: meeting, allMeetings: allMeetings, question: trimmed)
        let recentHistory = history.suffix(8).map { ($0.role, $0.content) }

        let result: Result<String, Error> = await Task.detached(priority: .userInitiated) {
            do {
                let system = L10n.isFrench
                    ? "Tu es l'assistant personnel intégré à Diktation. Réponds de façon claire, structurée et concise en français en te basant strictement sur les notes et transcriptions fournies. Cite les titres des notes ou horodatages [MM:SS] quand c'est utile. N'invente jamais de faits absents du contexte."
                    : "You are Diktation's built-in personal assistant. Answer clearly, concisely, and accurately based strictly on the provided notes and transcripts. Cite note titles or [MM:SS] timestamps when helpful. Never invent facts not in context."
                var prompt = "=== CONTEXTE ===\n\(contextText)\n\n"
                if !recentHistory.isEmpty {
                    prompt += "=== HISTORIQUE RÉCENT ===\n"
                    for (r, c) in recentHistory {
                        prompt += "\(r == "user" ? "User" : "Assistant"): \(c)\n"
                    }
                    prompt += "\n"
                }
                prompt += "=== QUESTION ===\n\(trimmed)"
                let answer = try await Self.dispatch(system: system, prompt: prompt, maxTokens: 1600, cfg: cfg)
                return .success(answer)
            } catch {
                return .failure(error)
            }
        }.value

        chatting = false
        switch result {
        case .success(let answer):
            var replyArgs: [String: Any] = ["role": "assistant", "content": answer]
            if let mid = meeting?.id { replyArgs["meeting_id"] = mid }
            CoreModel.shared.send("meeting_chat_add", replyArgs)
        case .failure(let error):
            lastError = error.localizedDescription
        }
    }

    func testConnection(prefs: Prefs) async -> Result<String, Error> {
        let cfg = makeConfig(prefs: prefs)
        let chosen = Self.resolveProvider(cfg)
        return await Task.detached(priority: .userInitiated) {
            do {
                let out = try await Self.dispatch(
                    system: "Reply with exactly: OK",
                    prompt: "Health check. Reply with OK.",
                    maxTokens: 20,
                    cfg: cfg
                )
                return .success("\(chosen.shortName) : \(out.trimmingCharacters(in: .whitespacesAndNewlines))")
            } catch {
                return .failure(error)
            }
        }.value
    }

    // MARK: - Résolution & exécution (nonisolated)

    nonisolated static func resolveProvider(_ cfg: AIRequestConfig) -> AIProviderKind {
        if cfg.provider != .auto { return cfg.provider }
        if cfg.claudePath != nil { return .claudeCLI }
        if cfg.agyPath != nil { return .agyCLI }
        if cfg.codexPath != nil { return .codexCLI }
        if !cfg.anthropicKey.isEmpty { return .anthropicAPI }
        if !cfg.openaiKey.isEmpty { return .openaiAPI }
        if !cfg.ollamaModels.isEmpty { return .ollama }
        return .apple
    }

    nonisolated private static func buildChatContext(meeting: MeetingEntry?, allMeetings: [MeetingEntry], question: String) -> String {
        if let m = meeting {
            var parts = ["Titre : \(m.title)", "Date : \(m.date.formatted(date: .abbreviated, time: .shortened))"]
            if !m.participants.isEmpty { parts.append("Participants : \(m.participants.joined(separator: ", "))") }
            if !m.enhanced_notes.isEmpty { parts.append("--- Note enrichie ---\n\(m.enhanced_notes)") }
            if !m.notes.isEmpty { parts.append("--- Notes personnelles ---\n\(m.notes)") }
            if !m.turns.isEmpty {
                let trText = String(m.formattedTranscript.prefix(24_000))
                parts.append("--- Transcription ---\n\(trText)")
            }
            return parts.joined(separator: "\n\n")
        }
        // Global cross-notes retrieval: score notes by keyword overlap + recency.
        let tokens = question.lowercased()
            .components(separatedBy: CharacterSet.alphanumerics.inverted)
            .filter { $0.count >= 3 }
        let scored = allMeetings.map { m -> (MeetingEntry, Int) in
            let hay = "\(m.title) \(m.search_blob) \(m.participants.joined(separator: " "))".lowercased()
            let hits = tokens.reduce(0) { $0 + (hay.contains($1) ? 3 : 0) }
            return (m, hits)
        }
        let sorted = scored.sorted { a, b in
            if a.1 != b.1 { return a.1 > b.1 }
            return a.0.at > b.0.at
        }
        let top = sorted.prefix(10).map(\.0)
        if top.isEmpty { return "(Aucune note enregistrée)" }
        return top.map { m in
            let dateStr = m.date.formatted(date: .abbreviated, time: .shortened)
            let body = !m.enhanced_notes.isEmpty ? m.enhanced_notes
                : (!m.notes.isEmpty ? m.notes : m.search_blob)
            let snippet = String(body.prefix(1800))
            return "### \(m.title) (\(dateStr))\n\(snippet)"
        }.joined(separator: "\n\n---\n\n")
    }

    nonisolated private static func runEnhance(
        title: String,
        rawNotes: String,
        transcript: String,
        participants: [String],
        recipePrompt: String,
        cfg: AIRequestConfig
    ) async throws -> String {
        let langHint = cfg.language == "en"
            ? "Write in English."
            : (cfg.language == "fr" ? "Rédige en français." : "Match the language of the notes and transcript.")
        let system = """
        You are an expert meeting notes editor.
        \(langHint)
        Instructions for this recipe:
        \(recipePrompt)
        Rules:
        - Output clean Markdown only (no preamble like "Here is your summary").
        - Preserve every point the user personally wrote in their rough notes, expanding them with accurate context from the transcript.
        - Include exact [MM:SS] timestamp citations from the transcript when referencing key statements or decisions.
        - Never hallucinate names, figures, or commitments not present in the notes or transcript.
        """

        let chosen = resolveProvider(cfg)
        var effectiveTranscript = transcript
        // Apple Intelligence a une fenêtre de contexte compacte (~4k tokens) :
        // map-reduce automatique si la transcription dépasse 7 500 caractères.
        if chosen == .apple && effectiveTranscript.count > 7_500 {
            effectiveTranscript = try await condenseTranscriptForSmallContext(transcript: effectiveTranscript, cfg: cfg)
        } else if effectiveTranscript.count > 90_000 {
            effectiveTranscript = String(effectiveTranscript.prefix(90_000))
        }

        var userPrompt = "Titre : \(title)\n"
        if !participants.isEmpty {
            userPrompt += "Participants : \(participants.joined(separator: ", "))\n"
        }
        if !rawNotes.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            userPrompt += "\n=== NOTES PERSONNELLES DE L'UTILISATEUR ===\n\(rawNotes)\n"
        }
        if !effectiveTranscript.isEmpty {
            userPrompt += "\n=== TRANSCRIPTION HORODATÉE ===\n\(effectiveTranscript)\n"
        }

        return try await dispatch(system: system, prompt: userPrompt, maxTokens: 2400, cfg: cfg)
    }

    nonisolated private static func condenseTranscriptForSmallContext(transcript: String, cfg: AIRequestConfig) async throws -> String {
        let lines = transcript.components(separatedBy: "\n")
        var chunks: [String] = []
        var current = ""
        for line in lines {
            if current.count + line.count > 6_500 && !current.isEmpty {
                chunks.append(current)
                current = ""
            }
            current += line + "\n"
        }
        if !current.isEmpty { chunks.append(current) }

        var summaries: [String] = []
        for chunk in chunks.prefix(12) {
            let s = try await callAppleIntelligence(
                system: "Summarize the key facts, decisions, numbers, and action items from this meeting excerpt as concise bullet points keeping [MM:SS] timestamps.",
                prompt: chunk,
                maxTokens: 600
            )
            summaries.append(s)
        }
        return summaries.joined(separator: "\n\n")
    }

    nonisolated private static func dispatch(system: String, prompt: String, maxTokens: Int, cfg: AIRequestConfig) async throws -> String {
        let chosen = resolveProvider(cfg)
        switch chosen {
        case .claudeCLI:
            guard let path = cfg.claudePath else {
                throw AIError(tr("CLI `claude` introuvable.", "`claude` CLI not found."))
            }
            var args = ["-p", "--output-format", "text"]
            if !cfg.model.isEmpty { args += ["--model", cfg.model] }
            let combined = "\(system)\n\n---\n\n\(prompt)"
            return try runCLI(path: path, arguments: args, stdinText: combined, timeout: 120)

        case .agyCLI:
            guard let path = cfg.agyPath else {
                throw AIError(tr("CLI `agy` introuvable.", "`agy` CLI not found."))
            }
            var args = ["-p", "--output-format", "text", "--disable-slash-commands"]
            if !cfg.model.isEmpty { args += ["--model", cfg.model] }
            let combined = "\(system)\n\n---\n\n\(prompt)"
            return try runCLI(path: path, arguments: args, stdinText: combined, timeout: 120)

        case .codexCLI:
            guard let path = cfg.codexPath else {
                throw AIError(tr("CLI `codex` introuvable.", "`codex` CLI not found."))
            }
            var args = ["exec"]
            if !cfg.model.isEmpty { args += ["-m", cfg.model] }
            args.append("-")
            let combined = "\(system)\n\n---\n\n\(prompt)"
            return try runCLI(path: path, arguments: args, stdinText: combined, timeout: 120)

        case .anthropicAPI:
            guard !cfg.anthropicKey.isEmpty else {
                throw AIError(tr("Ajoutez votre clé API Anthropic dans Réglages → Moteur IA.", "Add your Anthropic API key in Settings → AI Engine."))
            }
            return try await callAnthropicAPI(system: system, prompt: prompt, model: cfg.model.isEmpty ? "claude-sonnet-4-5" : cfg.model, apiKey: cfg.anthropicKey, maxTokens: maxTokens)

        case .openaiAPI:
            guard !cfg.openaiKey.isEmpty else {
                throw AIError(tr("Ajoutez votre clé API OpenAI dans Réglages → Moteur IA.", "Add your OpenAI API key in Settings → AI Engine."))
            }
            let base = cfg.endpoint.contains("11434") || cfg.endpoint.isEmpty ? "https://api.openai.com/v1" : cfg.endpoint
            return try await callOpenAICompatible(system: system, prompt: prompt, model: cfg.model.isEmpty ? "gpt-4o-mini" : cfg.model, baseURL: base, apiKey: cfg.openaiKey, maxTokens: maxTokens)

        case .ollama:
            let model = cfg.model.isEmpty ? (cfg.ollamaModels.first ?? "llama3.2") : cfg.model
            return try await callOllama(system: system, prompt: prompt, model: model, endpoint: cfg.endpoint)

        case .apple, .auto:
            return try await callAppleIntelligence(system: system, prompt: prompt, maxTokens: min(maxTokens, 1400))
        }
    }

    // MARK: - Adaptateurs fournisseurs

    nonisolated private static func findExecutable(_ name: String) -> String? {
        let fm = FileManager.default
        let home = NSHomeDirectory()
        var dirs = (ProcessInfo.processInfo.environment["PATH"] ?? "").components(separatedBy: ":")
        dirs.append(contentsOf: [
            "\(home)/.hermes/node/bin",
            "\(home)/.local/bin",
            "\(home)/.nvm/current/bin",
            "/opt/homebrew/bin",
            "/usr/local/bin",
        ])
        for dir in dirs where !dir.isEmpty {
            let candidate = (dir as NSString).appendingPathComponent(name)
            if fm.isExecutableFile(atPath: candidate) { return candidate }
        }
        return nil
    }

    nonisolated private static func runCLI(path: String, arguments: [String], stdinText: String, timeout: TimeInterval) throws -> String {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: path)
        proc.arguments = arguments
        var env = ProcessInfo.processInfo.environment
        let home = NSHomeDirectory()
        let extra = "\(home)/.hermes/node/bin:\(home)/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin"
        env["PATH"] = [env["PATH"], extra].compactMap { $0 }.joined(separator: ":")
        proc.environment = env

        let stdinPipe = Pipe()
        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        proc.standardInput = stdinPipe
        proc.standardOutput = stdoutPipe
        proc.standardError = stderrPipe

        try proc.run()
        if let data = stdinText.data(using: .utf8) {
            try? stdinPipe.fileHandleForWriting.write(contentsOf: data)
        }
        try? stdinPipe.fileHandleForWriting.close()

        let deadline = Date().addingTimeInterval(timeout)
        while proc.isRunning && Date() < deadline {
            Thread.sleep(forTimeInterval: 0.05)
        }
        if proc.isRunning {
            proc.terminate()
            throw AIError(tr("Délai dépassé pour l'outil IA (\(Int(timeout)) s).", "AI CLI timed out (\(Int(timeout)) s)."))
        }

        let outData = stdoutPipe.fileHandleForReading.readDataToEndOfFile()
        let errData = stderrPipe.fileHandleForReading.readDataToEndOfFile()
        let stdout = String(data: outData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let stderr = String(data: errData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""

        guard proc.terminationStatus == 0, !stdout.isEmpty else {
            let detail = stderr.isEmpty ? "exit \(proc.terminationStatus)" : String(stderr.prefix(240))
            throw AIError(detail)
        }
        return stdout
    }

    nonisolated private static func callAppleIntelligence(system: String, prompt: String, maxTokens: Int) async throws -> String {
        guard let exe = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("diktation-llm"),
              FileManager.default.isExecutableFile(atPath: exe.path) else {
            throw AIError(tr("Outil Apple Intelligence (diktation-llm) introuvable.", "Apple Intelligence helper (diktation-llm) not found."))
        }
        let payload: [String: Any] = [
            "id": 1,
            "op": "respond",
            "instructions": system,
            "prompt": String(prompt.prefix(11_000)),
            "max_tokens": maxTokens,
        ]
        let reqData = try JSONSerialization.data(withJSONObject: payload)
        guard let reqLine = String(data: reqData, encoding: .utf8) else {
            throw AIError("JSON encoding failed")
        }
        let raw = try runCLI(path: exe.path, arguments: [], stdinText: reqLine + "\n", timeout: 60)
        guard let firstLine = raw.components(separatedBy: "\n").first,
              let data = firstLine.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw AIError(tr("Réponse invalide d'Apple Intelligence.", "Invalid Apple Intelligence response."))
        }
        if let err = obj["error"] as? String { throw AIError(err) }
        guard let text = obj["text"] as? String, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw AIError(tr("Apple Intelligence n'a rien renvoyé.", "Apple Intelligence returned empty output."))
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    nonisolated private static func callAnthropicAPI(system: String, prompt: String, model: String, apiKey: String, maxTokens: Int) async throws -> String {
        guard let url = URL(string: "https://api.anthropic.com/v1/messages") else { throw AIError("Invalid Anthropic URL") }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = 90
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue(apiKey, forHTTPHeaderField: "x-api-key")
        req.setValue("2023-06-01", forHTTPHeaderField: "anthropic-version")
        let body: [String: Any] = [
            "model": model,
            "max_tokens": maxTokens,
            "system": system,
            "messages": [["role": "user", "content": prompt]],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, resp) = try await URLSession.shared.data(for: req)
        if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            let msg = String(data: data, encoding: .utf8) ?? "HTTP \(http.statusCode)"
            throw AIError("Anthropic \(http.statusCode): \(String(msg.prefix(200)))")
        }
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let content = obj["content"] as? [[String: Any]],
              let text = content.first?["text"] as? String else {
            throw AIError("Unexpected Anthropic response")
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    nonisolated private static func callOpenAICompatible(system: String, prompt: String, model: String, baseURL: String, apiKey: String, maxTokens: Int) async throws -> String {
        let trimmed = baseURL.hasSuffix("/") ? String(baseURL.dropLast()) : baseURL
        guard let url = URL(string: "\(trimmed)/chat/completions") else { throw AIError("Invalid OpenAI URL") }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = 90
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.setValue("Bearer \(apiKey)", forHTTPHeaderField: "Authorization")
        let body: [String: Any] = [
            "model": model,
            "max_tokens": maxTokens,
            "messages": [
                ["role": "system", "content": system],
                ["role": "user", "content": prompt],
            ],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, resp) = try await URLSession.shared.data(for: req)
        if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            let msg = String(data: data, encoding: .utf8) ?? "HTTP \(http.statusCode)"
            throw AIError("OpenAI \(http.statusCode): \(String(msg.prefix(200)))")
        }
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let choices = obj["choices"] as? [[String: Any]],
              let msg = choices.first?["message"] as? [String: Any],
              let text = msg["content"] as? String else {
            throw AIError("Unexpected OpenAI response")
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    nonisolated private static func callOllama(system: String, prompt: String, model: String, endpoint: String) async throws -> String {
        let base = endpoint.hasSuffix("/") ? String(endpoint.dropLast()) : endpoint
        guard let url = URL(string: "\(base)/api/chat") else { throw AIError("Invalid Ollama URL") }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.timeoutInterval = 120
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let body: [String: Any] = [
            "model": model,
            "stream": false,
            "messages": [
                ["role": "system", "content": system],
                ["role": "user", "content": prompt],
            ],
        ]
        req.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, resp) = try await URLSession.shared.data(for: req)
        if let http = resp as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw AIError("Ollama HTTP \(http.statusCode)")
        }
        guard let obj = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let msg = obj["message"] as? [String: Any],
              let text = msg["content"] as? String else {
            throw AIError("Unexpected Ollama response")
        }
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    nonisolated private static func fetchOllamaModels(endpoint: String) async -> [String] {
        let base = endpoint.hasSuffix("/") ? String(endpoint.dropLast()) : endpoint
        guard let url = URL(string: "\(base)/api/tags") else { return [] }
        var req = URLRequest(url: url)
        req.timeoutInterval = 2
        guard let (data, resp) = try? await URLSession.shared.data(for: req),
              let http = resp as? HTTPURLResponse, (200...299).contains(http.statusCode),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let models = obj["models"] as? [[String: Any]] else {
            return []
        }
        return models.compactMap { $0["name"] as? String }
    }
}

struct AIError: LocalizedError, Sendable {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}
