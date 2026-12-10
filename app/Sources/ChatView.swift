// Chat (« Poser une question » / ⌘J) : interroger toutes ses notes ou un espace précis.

import SwiftUI

struct ChatView: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var ai = AIService.shared
    @Binding var pendingPrompt: String?

    @State private var input = ""
    @State private var scopeSpaceID: String = "all"

    private var globalMessages: [ChatMessageEntry] {
        core.state.meetings.chat.filter { $0.meeting_id == nil }
    }

    private var scopedMeetings: [MeetingEntry] {
        if scopeSpaceID == "all" { return core.state.meetings.items }
        return core.state.meetings.items.filter { $0.space_id == scopeSpaceID }
    }

    private let starters: [(String, String)] = [
        ("checklist", tr("Liste mes tâches et actions récentes", "List my recent todos and action items")),
        ("calendar", tr("Résume mes réunions de cette semaine", "Summarize my meetings from this week")),
        ("exclamationmark.bubble", tr("Quels points restent en suspens ?", "What open questions or blockers remain?")),
        ("envelope", tr("Prépare un email de suivi de ma dernière réunion", "Draft a follow-up email for my latest meeting")),
    ]

    var body: some View {
        VStack(spacing: 0) {
            // En-tête
            HStack(spacing: 12) {
                Text(tr("Chat", "Chat")).display(26)
                let scopeTitle = scopeSpaceID == "all"
                    ? tr("Toutes les notes (\(core.state.meetings.items.count))", "All notes (\(core.state.meetings.items.count))")
                    : (core.state.meetings.spaces.first(where: { $0.id == scopeSpaceID })?.name ?? "")
                PillMenu(icon: scopeSpaceID == "all" ? "tray.full" : "folder", title: scopeTitle) {
                    Button(tr("Toutes les notes (\(core.state.meetings.items.count))", "All notes (\(core.state.meetings.items.count))")) {
                        scopeSpaceID = "all"
                    }
                    Divider()
                    ForEach(core.state.meetings.spaces) { sp in
                        Button {
                            scopeSpaceID = sp.id
                        } label: {
                            Label(sp.name, systemImage: sp.id == scopeSpaceID ? "checkmark" : sp.icon)
                        }
                    }
                }
                Spacer()
                HStack(spacing: 6) {
                    Circle().fill(Ink.indigo).frame(width: 6, height: 6)
                    Text(ai.activeProviderLabel).body(11.5).foregroundStyle(Ink.secondary)
                }
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Capsule().fill(Ink.canvas))
                .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.8))

                if !globalMessages.isEmpty {
                    Button(tr("Effacer", "Clear")) {
                        core.send("meeting_chat_clear")
                    }.buttonStyle(QuietButtonStyle())
                }
            }
            .padding(.horizontal, 36)
            .padding(.top, 28)
            .padding(.bottom, 16)

            Divider().overlay(Ink.hairline)

            // Fil de messages
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        if globalMessages.isEmpty {
                            VStack(spacing: 18) {
                                Image(systemName: "bubble.left.and.bubble.right")
                                    .font(.system(size: 26, weight: .ultraLight))
                                    .foregroundStyle(Ink.muted)
                                Text(tr("Interrogez vos notes", "Ask your notes"))
                                    .display(26).multilineTextAlignment(.center)
                                LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 10) {
                                    ForEach(starters, id: \.1) { icon, prompt in
                                        Button {
                                            send(prompt)
                                        } label: {
                                            HStack(spacing: 8) {
                                                Image(systemName: icon).font(.system(size: 12, weight: .light)).foregroundStyle(Ink.secondary)
                                                Text(prompt).body(12.5).foregroundStyle(Ink.primary).multilineTextAlignment(.leading)
                                                Spacer()
                                            }
                                            .padding(12)
                                            .background(RoundedRectangle(cornerRadius: 11).fill(Ink.canvas))
                                            .overlay(RoundedRectangle(cornerRadius: 11).stroke(Ink.hairline, lineWidth: 0.85))
                                        }
                                        .buttonStyle(PressStyle())
                                    }
                                }
                                .frame(maxWidth: 580)
                                .padding(.top, 6)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.top, 64)
                        } else {
                            ForEach(globalMessages) { msg in
                                ChatBubble(message: msg)
                                    .id(msg.id)
                            }
                            if ai.chatting {
                                HStack(spacing: 8) {
                                    ProgressView().controlSize(.small)
                                    Text(tr("Réflexion avec \(ai.activeProviderLabel)…", "Thinking with \(ai.activeProviderLabel)…"))
                                        .body(12.5).foregroundStyle(Ink.secondary)
                                }
                                .padding(.vertical, 6)
                                .id("loading")
                            }
                        }
                        if let err = ai.lastError {
                            NoticeBox(text: err)
                        }
                    }
                    .frame(maxWidth: 720, alignment: .leading)
                    .padding(.horizontal, 36)
                    .padding(.vertical, 24)
                    .frame(maxWidth: .infinity)
                }
                .onChange(of: globalMessages.count) { _, _ in
                    if let last = globalMessages.last?.id {
                        withAnimation { proxy.scrollTo(last, anchor: .bottom) }
                    }
                }
            }

            // Barre flottante de saisie
            HStack(spacing: 10) {
                TextField(tr("Poser une question sur vos notes…", "Ask anything about your notes…"), text: $input)
                    .textFieldStyle(.plain)
                    .body(13.5)
                    .foregroundStyle(Ink.primary)
                    .onSubmit { send(input) }
                Button {
                    send(input)
                } label: {
                    Image(systemName: "arrow.up")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(Ink.buttonInk)
                        .frame(width: 28, height: 28)
                        .background(Circle().fill(input.trimmingCharacters(in: .whitespaces).isEmpty || ai.chatting ? Ink.muted : Ink.buttonFill))
                }
                .buttonStyle(.plain)
                .disabled(input.trimmingCharacters(in: .whitespaces).isEmpty || ai.chatting)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .background(Capsule().fill(Ink.elevated).shadow(color: .black.opacity(0.22), radius: 14, y: 6))
            .overlay(Capsule().stroke(Ink.hairline, lineWidth: 1))
            .frame(maxWidth: 680)
            .padding(.horizontal, 28)
            .padding(.bottom, 22)
            .padding(.top, 8)
        }
        .background(Ink.paper)
        .onAppear {
            ai.updateActiveLabel(prefs: core.state.prefs)
            if let q = pendingPrompt, !q.isEmpty {
                pendingPrompt = nil
                send(q)
            }
        }
        .onChange(of: pendingPrompt) { _, q in
            if let q, !q.isEmpty {
                pendingPrompt = nil
                send(q)
            }
        }
    }

    private func send(_ text: String) {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !ai.chatting else { return }
        input = ""
        let meetings = scopedMeetings
        let history = globalMessages
        let prefs = core.state.prefs
        Task {
            await ai.ask(question: q, meeting: nil, allMeetings: meetings, history: history, prefs: prefs)
        }
    }
}

struct ChatBubble: View {
    let message: ChatMessageEntry
    @State private var copied = false

    private var isUser: Bool { message.role == "user" }

    var body: some View {
        HStack(alignment: .top) {
            if isUser { Spacer(minLength: 80) }
            VStack(alignment: .leading, spacing: 6) {
                if isUser {
                    Text(message.content)
                        .body(13.5).foregroundStyle(Ink.primary)
                        .textSelection(.enabled)
                        .padding(.horizontal, 14).padding(.vertical, 10)
                        .background(RoundedRectangle(cornerRadius: 14).fill(Ink.elevated))
                        .overlay(RoundedRectangle(cornerRadius: 14).stroke(Ink.hairline, lineWidth: 0.8))
                } else {
                    MarkdownBlockView(markdown: message.content)
                    HStack(spacing: 8) {
                        Button {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(message.content, forType: .string)
                            copied = true
                            DispatchQueue.main.asyncAfter(deadline: .now() + 1.4) { copied = false }
                        } label: {
                            Label(copied ? tr("Copié", "Copied") : tr("Copier", "Copy"), systemImage: copied ? "checkmark" : "doc.on.doc")
                                .body(11).foregroundStyle(Ink.muted)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.top, 2)
                }
            }
            if !isUser { Spacer(minLength: 40) }
        }
    }
}
