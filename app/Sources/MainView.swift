// Interface principale Diktation :
// - Barre latérale escamotable (#1C1C1D) : Accueil, Chat, Dictée, Espaces, barre d'outils basse
// - Canvas centré (#232324) : « À venir » (Apple Calendar + Google Agenda), fil chronologique des notes,
//   barre flottante « Poser une question », éditeur Markdown + IA, Corbeille et recherche ⌘K.

import AppKit
import SwiftUI

enum NavRoute: Equatable {
    case home
    case space(String)
    case note(Int64)
    case chat
    case dictation
    case recipes
    case settings
    case trash
}

struct MainView: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var cal = CalendarService.shared
    @ObservedObject private var ai = AIService.shared

    @State private var route: NavRoute = .home
    @State private var sidebarVisible = true
    @State private var showQuickSearch = false
    @State private var showNewSpace = false
    @State private var newSpaceName = ""
    @State private var newSpaceIcon = "folder"
    @State private var newSpaceColor = "#7BA4FF"
    @State private var pendingChatPrompt: String?
    @State private var waitingForNewNote = false
    @Namespace private var sidebarNS

    private var routeAnimationKey: String {
        switch route {
        case .home: "home"
        case .space(let id): "space-\(id)"
        case .note(let id): "note-\(id)"
        case .chat: "chat"
        case .dictation: "dictation"
        case .recipes: "recipes"
        case .settings: "settings"
        case .trash: "trash"
        }
    }

    var body: some View {
        ZStack {
            HStack(spacing: 0) {
                if sidebarVisible {
                    sidebar
                        .transition(.move(edge: .leading).combined(with: .opacity))
                    Rectangle().fill(Ink.hairline).frame(width: 0.9)
                }
                VStack(spacing: 0) {
                    if !isNoteRoute {
                        topBar
                            .transition(.opacity)
                    }
                    mainContent
                        .id(routeAnimationKey)
                        .transition(
                            .asymmetric(
                                insertion: .opacity.combined(with: .offset(y: isNoteRoute ? 8 : 5)),
                                removal: .opacity
                            )
                        )
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                .background(Ink.paper)
            }
            .animation(Motion.gentle, value: sidebarVisible)
            .animation(Motion.gentle, value: routeAnimationKey)

            // Modales flottantes organiques (⌘K & Nouvel espace)
            FloatingModalOverlay(isPresented: $showQuickSearch) {
                QuickSearchSheet(
                    isPresented: $showQuickSearch,
                    onOpenNote: { id in openNote(id) },
                    onOpenDictation: { navigate(.dictation) },
                    onCreateNote: { title in createAndOpenNote(title: title) }
                )
                .environmentObject(core)
            }

            FloatingModalOverlay(isPresented: $showNewSpace) {
                newSpaceSheet
            }
        }
        .animation(Motion.modal, value: showQuickSearch)
        .animation(Motion.modal, value: showNewSpace)
        .frame(minWidth: 1020, minHeight: 700)
        .ignoresSafeArea()
        .preferredColorScheme(AppAppearance.colorScheme(for: core.state.prefs.theme))
        .onAppear {
            cal.refresh()
            ai.updateActiveLabel(prefs: core.state.prefs)
        }
        .onChange(of: core.state.meetings.selected_id) { _, id in
            if waitingForNewNote, let id {
                waitingForNewNote = false
                navigate(.note(id))
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .diktationOpenSearch)) { _ in
            withAnimation(Motion.modal) { showQuickSearch = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: .diktationNewNote)) { _ in
            createAndOpenNote()
        }
        .onReceive(NotificationCenter.default.publisher(for: .diktationOpenChat)) { _ in
            navigate(.chat)
        }
        .onReceive(NotificationCenter.default.publisher(for: .diktationOpenSettings)) { _ in
            navigate(.settings)
        }
    }

    private func navigate(_ next: NavRoute) {
        withAnimation(Motion.snappy) { route = next }
    }

    private var isNoteRoute: Bool {
        if case .note = route { return true }
        return false
    }

    // MARK: - Barre supérieure (titre + bouton + Nouvelle note)

    private var topBar: some View {
        HStack(spacing: 10) {
            if !sidebarVisible {
                HStack(spacing: 6) {
                    Button { withAnimation(.easeOut(duration: 0.18)) { sidebarVisible = true } } label: {
                        Image(systemName: "sidebar.left").font(.system(size: 13)).foregroundStyle(Ink.secondary)
                            .frame(width: 28, height: 28).background(RoundedRectangle(cornerRadius: 7).fill(Ink.hover))
                    }.buttonStyle(.plain)
                    Button { showQuickSearch = true } label: {
                        Image(systemName: "magnifyingglass").font(.system(size: 12.5)).foregroundStyle(Ink.secondary)
                            .frame(width: 28, height: 28).background(RoundedRectangle(cornerRadius: 7).fill(Ink.hover))
                    }.buttonStyle(.plain)
                }
                .padding(.leading, 74)
            }

            if let recID = core.state.meetings.recording_id {
                Button { openNote(recID) } label: {
                    HStack(spacing: 7) {
                        Oscillator(period: 1.4, autoreverses: true) { phase in
                            Circle().fill(Ink.fresh).frame(width: 7, height: 7).opacity(0.4 + 0.6 * phase)
                        }
                        Text(tr("Réunion en cours · \(formatShortTime(core.state.meetings.elapsed))",
                                "Recording · \(formatShortTime(core.state.meetings.elapsed))"))
                            .body(12, weight: .medium).foregroundStyle(Ink.fresh).monospacedDigit()
                    }
                    .padding(.horizontal, 11).padding(.vertical, 5)
                    .background(Capsule().fill(Ink.fresh.opacity(0.14)))
                    .overlay(Capsule().stroke(Ink.fresh.opacity(0.3), lineWidth: 0.8))
                }
                .buttonStyle(.plain)
            }

            Spacer()

            Button { createAndOpenNote() } label: {
                HStack(spacing: 6) {
                    Image(systemName: "plus").font(.system(size: 11.5, weight: .semibold))
                    Text(tr("Nouvelle note", "New note"))
                }
            }
            .buttonStyle(QuietButtonStyle())
            .keyboardShortcut("n", modifiers: .command)
        }
        .padding(.horizontal, 22)
        .padding(.top, 12)
        .padding(.bottom, 8)
    }

    // MARK: - Barre latérale gauche

    private var sidebar: some View {
        let s = core.state
        return VStack(alignment: .leading, spacing: 0) {
            // Contrôles de fenêtre + toggle sidebar + recherche ⌘K
            HStack(spacing: 8) {
                Spacer().frame(width: 66)
                Button { withAnimation(.easeOut(duration: 0.18)) { sidebarVisible = false } } label: {
                    Image(systemName: "sidebar.left")
                        .font(.system(size: 13))
                        .foregroundStyle(Ink.secondary)
                        .frame(width: 26, height: 26)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(tr("Masquer la barre latérale", "Hide sidebar"))

                Button { showQuickSearch = true } label: {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 12.5))
                        .foregroundStyle(Ink.secondary)
                        .frame(width: 26, height: 26)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(tr("Rechercher (⌘K)", "Search (⌘K)"))

                Spacer()
            }
            .padding(.top, 10)
            .padding(.bottom, 16)
            .padding(.horizontal, 10)

            // Navigation principale
            VStack(alignment: .leading, spacing: 2) {
                SidebarNavButton(icon: "house", title: tr("Accueil", "Home"), active: route == .home, ns: sidebarNS) {
                    navigate(.home)
                }
                SidebarNavButton(icon: "bubble.left", title: tr("Chat", "Chat"), active: route == .chat, ns: sidebarNS) {
                    navigate(.chat)
                }
                SidebarNavButton(icon: "waveform", title: tr("Dictée", "Dictation"), active: route == .dictation, ns: sidebarNS) {
                    navigate(.dictation)
                }
            }
            .padding(.horizontal, 10)

            // Section Espaces
            HStack {
                Text(tr("Espaces", "Spaces"))
                    .body(11.5, weight: .medium)
                    .foregroundStyle(Ink.muted)
                Spacer()
                Button { showNewSpace = true } label: {
                    Image(systemName: "plus")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Ink.muted)
                        .frame(width: 20, height: 20)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(tr("Créer un espace", "New space"))
            }
            .padding(.horizontal, 18)
            .padding(.top, 24)
            .padding(.bottom, 6)

            ScrollView(showsIndicators: false) {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(s.meetings.spaces) { sp in
                        let isActive = route == .space(sp.id)
                        SidebarSpaceButton(space: sp, active: isActive, ns: sidebarNS) {
                            navigate(.space(sp.id))
                        }
                        .contextMenu {
                            if sp.id != "my-notes" {
                                Button(tr("Supprimer l'espace", "Delete space"), role: .destructive) {
                                    core.send("meeting_space_delete", ["space_id": sp.id])
                                    if route == .space(sp.id) { navigate(.home) }
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 10)
            }

            Spacer()

            // Barre d'icônes utilitaires en bas (Recettes, Réglages, Corbeille)
            HStack(spacing: 12) {
                utilityIcon("doc.plaintext", active: route == .recipes, help: tr("Recettes & Modèles", "Recipes & Templates")) {
                    navigate(.recipes)
                }
                utilityIcon("gearshape", active: route == .settings, help: tr("Réglages (⌘,)", "Settings (⌘,)")) {
                    navigate(.settings)
                }
                utilityIcon("trash", active: route == .trash, badge: s.meetings.trashed.count, help: tr("Corbeille", "Trash")) {
                    navigate(.trash)
                }
                Spacer()
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 10)

            // Pied discret : statut moteur local sans boîte lourde
            HStack(spacing: 7) {
                StatusDot(ok: s.engine.ready && s.accessibility)
                Text(s.engine.ready ? activeModelShortName(s) : tr("Chargement…", "Loading…"))
                    .body(11.5).foregroundStyle(Ink.secondary).lineLimit(1)
                Spacer()
                Text(ai.activeProviderLabel)
                    .body(11).foregroundStyle(Ink.muted).lineLimit(1)
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 14)
        }
        .frame(width: 200)
        .background(Ink.sidebar)
    }

    private func utilityIcon(_ symbol: String, active: Bool, badge: Int = 0, help: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            ZStack(alignment: .topTrailing) {
                Image(systemName: symbol)
                    .font(.system(size: 13.5))
                    .foregroundStyle(active ? Ink.primary : Ink.secondary)
                    .frame(width: 26, height: 26)
                    .background(RoundedRectangle(cornerRadius: 6).fill(active ? Ink.selection : .clear))
                if badge > 0 {
                    Circle().fill(Ink.coral).frame(width: 6, height: 6).offset(x: 1, y: -1)
                }
            }
        }
        .buttonStyle(.plain)
        .help(help)
    }

    // MARK: - Contenu central selon la route

    @ViewBuilder
    private var mainContent: some View {
        switch route {
        case .home:
            WorkspaceHomeView(
                spaceFilter: nil,
                onOpenNote: { openNote($0) },
                onStartCalendarEvent: { startFromCalendar($0) },
                onAskAnything: { prompt in
                    pendingChatPrompt = prompt
                    route = .chat
                },
                onOpenSettings: { route = .settings }
            )
        case .space(let sid):
            WorkspaceHomeView(
                spaceFilter: sid,
                onOpenNote: { openNote($0) },
                onStartCalendarEvent: { startFromCalendar($0) },
                onAskAnything: { prompt in
                    pendingChatPrompt = prompt
                    route = .chat
                },
                onOpenSettings: { route = .settings }
            )
        case .note(let id):
            if let meeting = core.state.meetings.items.first(where: { $0.id == id }) {
                if meeting.detail_loaded {
                    NoteWorkspaceView(
                        meeting: meeting,
                        onBack: { route = .home },
                        onOpenSettings: { route = .settings }
                    )
                    .id(meeting.id)
                } else {
                    ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
                        .onAppear { core.send("meeting_select", ["id": id]) }
                }
            } else {
                VStack(spacing: 12) {
                    Text(tr("Note introuvable", "Note not found")).display(22)
                    Button(tr("Retour à l'accueil", "Back to Home")) { route = .home }.buttonStyle(QuietButtonStyle())
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        case .chat:
            ChatView(pendingPrompt: $pendingChatPrompt)
        case .dictation:
            DictationHubView()
        case .recipes:
            RecipesView()
        case .settings:
            SettingsView()
        case .trash:
            TrashView(onOpenNote: { openNote($0) })
        }
    }

    // MARK: - Actions de navigation

    private func openNote(_ id: Int64) {
        core.send("meeting_select", ["id": id])
        navigate(.note(id))
    }

    private func createAndOpenNote(title: String? = nil) {
        var args: [String: Any] = ["source": "microphone_system"]
        if let title, !title.isEmpty { args["title"] = title }
        if case .space(let sid) = route { args["space_id"] = sid }
        waitingForNewNote = true
        core.send("meeting_create", args)
    }

    private func startFromCalendar(_ event: CalendarEventItem) {
        var args: [String: Any] = [
            "title": event.title,
            "calendar_uid": event.id,
            "participants": event.attendees,
            "source": "microphone_system",
        ]
        if case .space(let sid) = route { args["space_id"] = sid }
        waitingForNewNote = true
        core.send("meeting_create", args)
    }

    private func activeModelShortName(_ s: AppState) -> String {
        if let loaded = s.models.first(where: \.loaded) {
            return loaded.file.contains("nano") ? "Cohere 2 Nano" : "Cohere 2"
        }
        return "Cohere 2"
    }

    private func formatShortTime(_ secs: Int) -> String {
        String(format: "%02d:%02d", secs / 60, secs % 60)
    }

    // MARK: - Feuille création d'espace

    private var newSpaceSheet: some View {
        let icons = ["folder", "briefcase", "person.2", "sparkles", "building.2", "hammer", "book", "star"]
        let colors = ["#7BA4FF", "#3FD487", "#F5B942", "#C084FC", "#FF6B6B", "#38BDF8"]
        return VStack(alignment: .leading, spacing: 16) {
            Text(tr("Nouvel espace", "New space")).display(22)
            Field(placeholder: tr("Ex. Clients, Produit, Équipe…", "e.g. Clients, Product, Team…"), text: $newSpaceName)
            HStack(spacing: 8) {
                ForEach(icons, id: \.self) { sym in
                    Button { newSpaceIcon = sym } label: {
                        Image(systemName: sym)
                            .foregroundStyle(newSpaceIcon == sym ? Ink.buttonInk : Ink.secondary)
                            .frame(width: 30, height: 30)
                            .background(RoundedRectangle(cornerRadius: 8).fill(newSpaceIcon == sym ? Ink.buttonFill : Ink.elevated))
                    }.buttonStyle(.plain)
                }
            }
            HStack(spacing: 10) {
                ForEach(colors, id: \.self) { hex in
                    Button { newSpaceColor = hex } label: {
                        Circle()
                            .fill(Color(hexString: hex))
                            .frame(width: 22, height: 22)
                            .overlay(Circle().stroke(Color.white, lineWidth: newSpaceColor == hex ? 2 : 0))
                    }.buttonStyle(.plain)
                }
            }
            HStack {
                Spacer()
                Button(tr("Annuler", "Cancel")) { showNewSpace = false }.buttonStyle(QuietButtonStyle())
                Button(tr("Créer", "Create")) {
                    core.send("meeting_space_create", ["name": newSpaceName, "icon": newSpaceIcon, "color": newSpaceColor])
                    newSpaceName = ""
                    showNewSpace = false
                }
                .buttonStyle(BlackButtonStyle())
                .disabled(newSpaceName.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(24)
        .frame(width: 380)
        .background(Ink.canvas)
    }
}

// MARK: - Accueil & Vue Espace

private struct WorkspaceHomeView: View {
    @EnvironmentObject var core: CoreModel
    @ObservedObject private var cal = CalendarService.shared

    let spaceFilter: String?
    let onOpenNote: (Int64) -> Void
    let onStartCalendarEvent: (CalendarEventItem) -> Void
    let onAskAnything: (String) -> Void
    let onOpenSettings: () -> Void

    @State private var eventPage = 0
    @State private var askInput = ""
    @FocusState private var askFocused: Bool

    private var filteredNotes: [MeetingEntry] {
        let items = core.state.meetings.items
        guard let spaceFilter else { return items }
        return items.filter { $0.space_id == spaceFilter }
    }

    private var activeSpace: SpaceEntry? {
        guard let spaceFilter else { return nil }
        return core.state.meetings.spaces.first(where: { $0.id == spaceFilter })
    }

    private var pagedEvents: [CalendarEventItem] {
        let pageSize = 3
        let start = eventPage * pageSize
        guard start < cal.events.count else { return Array(cal.events.prefix(pageSize)) }
        return Array(cal.events[start..<min(cal.events.count, start + pageSize)])
    }

    var body: some View {
        let s = core.state
        ZStack(alignment: .bottom) {
            ScrollView {
                VStack(alignment: .leading, spacing: 26) {
                    // Alertes système uniquement si nécessaire
                    if !s.accessibility || s.engine.failed || s.last_error != nil {
                        VStack(spacing: 8) {
                            if !s.accessibility {
                                NoticeBox(text: tr("Autorisez l'Accessibilité pour le raccourci global de dictée (\(s.chord_label)) et le collage.",
                                                   "Allow Accessibility for global dictation (\(s.chord_label)) and pasting."),
                                          action: tr("Autoriser", "Allow")) { core.send("prompt_accessibility") }
                            }
                            if s.engine.failed {
                                NoticeBox(text: s.engine.status, action: tr("Réglages", "Settings"), run: onOpenSettings)
                            }
                            if let err = s.last_error {
                                NoticeBox(text: err, action: "OK") { core.send("dismiss_error") }
                            }
                        }
                    }

                    // Carte « À venir » (Coming up) sur l'accueil
                    if spaceFilter == nil {
                        comingUpSection
                    } else if let sp = activeSpace {
                        HStack(spacing: 12) {
                            Image(systemName: sp.icon)
                                .font(.system(size: 18))
                                .foregroundStyle(Color(hexString: sp.color))
                                .frame(width: 38, height: 38)
                                .background(RoundedRectangle(cornerRadius: 10).fill(Ink.canvas))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(Ink.hairline, lineWidth: 0.8))
                            Text(sp.name).display(30)
                        }
                    }

                    // Fil chronologique des notes groupées par jour
                    notesFeedSection
                }
                .frame(maxWidth: 680, alignment: .leading)
                .padding(.horizontal, 36)
                .padding(.top, 10)
                .padding(.bottom, 110)
                .frame(maxWidth: .infinity, alignment: .center)
            }

            // Fondu doux sous la barre flottante « Poser une question »
            VStack(spacing: 0) {
                LinearGradient(
                    colors: [Ink.paper.opacity(0), Ink.paper.opacity(0.88), Ink.paper],
                    startPoint: .top,
                    endPoint: .bottom
                )
                .frame(height: 36)
                .allowsHitTesting(false)

                HStack(spacing: 10) {
                    TextField(tr("Poser une question…", "Ask anything"), text: $askInput)
                        .textFieldStyle(.plain)
                        .body(14)
                        .foregroundStyle(Ink.primary)
                        .focused($askFocused)
                        .onSubmit {
                            let q = askInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !q.isEmpty else { return }
                            askInput = ""
                            onAskAnything(q)
                        }

                    if askInput.trimmingCharacters(in: .whitespaces).isEmpty {
                        Button {
                            onAskAnything(tr("Liste toutes mes tâches et actions récentes issues de mes notes.", "List all recent todos and action items from my notes."))
                        } label: {
                            HStack(spacing: 6) {
                                Image(systemName: "checklist").font(.system(size: 11)).foregroundStyle(Ink.secondary)
                                Text(tr("Tâches récentes", "List recent todos")).body(12.5).foregroundStyle(Ink.primary)
                            }
                            .padding(.horizontal, 12).frame(height: 32)
                            .background(Capsule().fill(Ink.canvas))
                            .overlay(Capsule().stroke(Ink.hairline, lineWidth: 0.85))
                        }
                        .buttonStyle(.plain)
                    } else {
                        Button {
                            let q = askInput.trimmingCharacters(in: .whitespacesAndNewlines)
                            askInput = ""
                            onAskAnything(q)
                        } label: {
                            Image(systemName: "arrow.up")
                                .font(.system(size: 11.5, weight: .semibold))
                                .foregroundStyle(Ink.buttonInk)
                                .frame(width: 30, height: 30)
                                .background(Circle().fill(Ink.buttonFill))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.leading, 20)
                .padding(.trailing, 9)
                .frame(height: 50)
                .background(Capsule().fill(Ink.elevated.opacity(0.95)).shadow(color: .black.opacity(askFocused ? 0.36 : 0.26), radius: askFocused ? 24 : 20, y: askFocused ? 9 : 7))
                .overlay(Capsule().stroke(askFocused ? Ink.secondary.opacity(0.35) : Ink.hairline, lineWidth: askFocused ? 1.05 : 0.9))
                .animation(Motion.snappy, value: askFocused)
                .animation(Motion.snappy, value: askInput.isEmpty)
                .frame(maxWidth: 660)
                .padding(.horizontal, 36)
                .padding(.bottom, 22)
                .background(Ink.paper)
            }
        }
    }

    // MARK: - Section « Coming up / À venir »

    private var comingUpSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                Text(tr("À venir", "Coming up")).display(30)
                Spacer()
                if cal.events.count > 3 {
                    HStack(spacing: 12) {
                        Button { eventPage = max(0, eventPage - 1) } label: {
                            Image(systemName: "chevron.left").font(.system(size: 12, weight: .medium))
                                .foregroundStyle(eventPage > 0 ? Ink.primary : Ink.muted.opacity(0.4))
                        }.buttonStyle(.plain).disabled(eventPage == 0)

                        Button {
                            let maxPage = max(0, (cal.events.count - 1) / 3)
                            eventPage = min(maxPage, eventPage + 1)
                        } label: {
                            Image(systemName: "chevron.right").font(.system(size: 12, weight: .medium))
                                .foregroundStyle((eventPage + 1) * 3 < cal.events.count ? Ink.primary : Ink.muted.opacity(0.4))
                        }.buttonStyle(.plain).disabled((eventPage + 1) * 3 >= cal.events.count)
                    }
                } else {
                    Button { cal.refresh() } label: {
                        Image(systemName: "arrow.clockwise").font(.system(size: 11.5)).foregroundStyle(Ink.muted)
                    }.buttonStyle(.plain).help(tr("Actualiser les agendas", "Refresh calendars"))
                }
            }

            if !pagedEvents.isEmpty {
                Card(padding: 6, radius: 14) {
                    ForEach(Array(pagedEvents.enumerated()), id: \.element.id) { idx, ev in
                        if idx > 0 { Divider().overlay(Ink.hairline).padding(.horizontal, 12) }
                        ComingUpRow(event: ev) {
                            onStartCalendarEvent(ev)
                        }
                    }
                }
            } else {
                Card(padding: 16, radius: 14) {
                    HStack(spacing: 14) {
                        Image(systemName: "calendar")
                            .font(.system(size: 18))
                            .foregroundStyle(Ink.indigo)
                            .frame(width: 36, height: 36)
                            .background(RoundedRectangle(cornerRadius: 9).fill(Ink.lavender))
                        VStack(alignment: .leading, spacing: 3) {
                            Text(cal.appleAuthorized || !core.state.prefs.google_calendar_ics.isEmpty
                                 ? tr("Aucune réunion prévue dans les prochains jours", "No upcoming meetings in the next few days")
                                 : tr("Connectez Apple Calendar ou Google Agenda", "Connect Apple Calendar or Google Calendar"))
                                .body(13, weight: .medium).foregroundStyle(Ink.primary)
                            Text(tr("Vos réunions apparaîtront ici pour ouvrir une note en un clic.",
                                    "Your meetings will appear here to start a note in one click."))
                                .body(12).foregroundStyle(Ink.secondary)
                        }
                        Spacer()
                        if !cal.appleAuthorized && core.state.prefs.apple_calendar_enabled {
                            Button(tr("Autoriser", "Connect")) { cal.requestAppleAccess() }.buttonStyle(QuietButtonStyle())
                        } else {
                            Button(tr("Configurer", "Configure"), action: onOpenSettings).buttonStyle(QuietButtonStyle())
                        }
                    }
                }
            }
        }
    }

    // MARK: - Fil des notes chronologique

    private var notesFeedSection: some View {
        VStack(alignment: .leading, spacing: 20) {
            if filteredNotes.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Text(tr("Aucune note pour le moment", "No notes yet"))
                        .body(14, weight: .medium).foregroundStyle(Ink.secondary)
                    Text(tr("Cliquez sur « + Nouvelle note » en haut à droite ou appuyez sur ⌘N pour démarrer une note ou une réunion.",
                            "Click “+ New note” in the top right or press ⌘N to start a note or meeting."))
                        .body(12.5).foregroundStyle(Ink.muted)
                }
                .padding(.top, 12)
            } else {
                ForEach(groupedNotes(filteredNotes), id: \.0) { label, notes in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(label)
                            .body(12, weight: .medium)
                            .foregroundStyle(Ink.muted)
                            .padding(.horizontal, 6)

                        VStack(spacing: 2) {
                            ForEach(notes) { note in
                                NoteFeedRow(
                                    note: note,
                                    isRecording: core.state.meetings.recording_id == note.id,
                                    spaces: core.state.meetings.spaces,
                                    onOpen: { onOpenNote(note.id) },
                                    onMove: { sid in core.send("meeting_edit", ["id": note.id, "space_id": sid]) },
                                    onTrash: { core.send("meeting_trash", ["id": note.id]) }
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    private func groupedNotes(_ notes: [MeetingEntry]) -> [(String, [MeetingEntry])] {
        let cal = Calendar.current
        var out: [(String, [MeetingEntry])] = []
        for n in notes {
            let label: String
            if cal.isDateInToday(n.date) { label = tr("Aujourd'hui", "Today") }
            else if cal.isDateInYesterday(n.date) { label = tr("Hier", "Yesterday") }
            else { label = n.date.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated).locale(L10n.locale)) }
            if out.last?.0 == label { out[out.count - 1].1.append(n) } else { out.append((label, [n])) }
        }
        return out
    }
}

private struct ComingUpRow: View {
    let event: CalendarEventItem
    let onTap: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 14) {
                // Date en grand serif
                HStack(alignment: .center, spacing: 8) {
                    Text(event.dayNumber)
                        .font(BrandFont.serif(28, weight: .regular))
                        .foregroundStyle(Ink.primary)
                        .monospacedDigit()
                        .frame(width: 34, alignment: .trailing)

                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 4) {
                            Text(event.monthName).body(11.5, weight: .medium).foregroundStyle(Ink.primary)
                            if event.isHappeningNow {
                                Circle().fill(Ink.coral).frame(width: 5, height: 5)
                            }
                        }
                        Text(event.weekdayShort).body(11).foregroundStyle(Ink.muted)
                    }
                    .frame(width: 78, alignment: .leading)
                }

                // Barre verticale colorée du calendrier
                RoundedRectangle(cornerRadius: 2)
                    .fill(Color(hexString: event.colorHex, fallback: Ink.indigo))
                    .frame(width: 3, height: 30)

                VStack(alignment: .leading, spacing: 2) {
                    Text(event.title).body(13.5, weight: .medium).foregroundStyle(Ink.primary).lineLimit(1)
                    Text(event.timeRange).body(11.5).foregroundStyle(Ink.muted).monospacedDigit()
                }

                Spacer()

                if hovered {
                    HStack(spacing: 5) {
                        Image(systemName: "plus").font(.system(size: 10, weight: .bold))
                        Text(tr("Prendre des notes", "Take notes")).body(11.5, weight: .medium)
                    }
                    .foregroundStyle(Ink.buttonInk)
                    .padding(.horizontal, 10).padding(.vertical, 5)
                    .background(Capsule().fill(Ink.buttonFill))
                    .transition(.opacity.combined(with: .offset(x: 6)))
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovered ? Ink.hover : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .onHover { h in withAnimation(Motion.snappy) { hovered = h } }
    }
}

private struct NoteFeedRow: View {
    let note: MeetingEntry
    let isRecording: Bool
    let spaces: [SpaceEntry]
    let onOpen: () -> Void
    let onMove: (String) -> Void
    let onTrash: () -> Void
    @State private var hovered = false

    private var subtitle: String {
        if !note.participants.isEmpty { return note.participants.prefix(2).joined(separator: ", ") }
        return tr("Moi", "Me")
    }

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 7)
                        .fill(isRecording ? Ink.fresh.opacity(0.16) : Ink.elevated)
                        .frame(width: 28, height: 28)
                    Image(systemName: isRecording ? "waveform" : "doc.text")
                        .font(.system(size: 12.5, weight: .light))
                        .foregroundStyle(isRecording ? Ink.fresh : Ink.secondary)
                }

                VStack(alignment: .leading, spacing: 2) {
                    Text(note.title.isEmpty ? tr("Sans titre", "Untitled") : note.title)
                        .body(13.5, weight: .regular)
                        .foregroundStyle(Ink.primary)
                        .lineLimit(1)
                    Text(subtitle)
                        .body(12)
                        .foregroundStyle(Ink.muted)
                        .lineLimit(1)
                }

                Spacer()

                Text(note.date.formatted(date: .omitted, time: .shortened))
                    .body(12)
                    .foregroundStyle(Ink.muted)
                    .monospacedDigit()
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: 10).fill(hovered ? Ink.hover : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .onHover { h in withAnimation(Motion.hover) { hovered = h } }
        .contextMenu {
            Menu(tr("Déplacer vers l'espace", "Move to space")) {
                ForEach(spaces) { sp in
                    Button(sp.name) { onMove(sp.id) }
                }
            }
            Divider()
            Button(tr("Mettre à la corbeille", "Move to Trash"), role: .destructive, action: onTrash)
        }
    }
}

// MARK: - Boutons de barre latérale avec glissement organique (matchedGeometryEffect)

private struct SidebarNavButton: View {
    let icon: String
    let title: String
    let active: Bool
    let ns: Namespace.ID
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon)
                    .font(.system(size: 13.5, weight: .light))
                    .frame(width: 18)
                Text(title).body(13.5, weight: .regular)
                Spacer()
            }
            .foregroundStyle(active ? Ink.primary : (hovered ? Ink.primary.opacity(0.88) : Ink.secondary))
            .padding(.horizontal, 10)
            .frame(height: 33)
            .background {
                if active {
                    RoundedRectangle(cornerRadius: 8)
                        .fill(Ink.selection)
                        .matchedGeometryEffect(id: "sidebarSelection", in: ns)
                } else if hovered {
                    RoundedRectangle(cornerRadius: 8).fill(Ink.hover)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .onHover { h in withAnimation(Motion.hover) { hovered = h } }
    }
}

private struct SidebarSpaceButton: View {
    let space: SpaceEntry
    let active: Bool
    let ns: Namespace.ID
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                Image(systemName: space.icon)
                    .font(.system(size: 11.5, weight: .light))
                    .foregroundStyle(Color(hexString: space.color, fallback: Ink.secondary))
                    .frame(width: 22, height: 22)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Ink.elevated))
                Text(space.name).body(13, weight: .regular)
                    .foregroundStyle(active ? Ink.primary : (hovered ? Ink.primary.opacity(0.88) : Ink.secondary))
                    .lineLimit(1)
                Spacer()
            }
            .padding(.horizontal, 8)
            .frame(height: 32)
            .background {
                if active {
                    RoundedRectangle(cornerRadius: 8)
                        .fill(Ink.selection)
                        .matchedGeometryEffect(id: "sidebarSelection", in: ns)
                } else if hovered {
                    RoundedRectangle(cornerRadius: 8).fill(Ink.hover)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .onHover { h in withAnimation(Motion.hover) { hovered = h } }
    }
}

// MARK: - Corbeille

private struct TrashView: View {
    @EnvironmentObject var core: CoreModel
    let onOpenNote: (Int64) -> Void
    @State private var confirmEmpty = false

    var body: some View {
        let trashed = core.state.meetings.trashed
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                HStack(alignment: .firstTextBaseline) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(tr("Corbeille", "Trash")).display(32)
                        Text(tr("Restaurez une note supprimée ou videz la corbeille définitivement.",
                                "Restore deleted notes or permanently empty the trash."))
                            .body(13).foregroundStyle(Ink.secondary)
                    }
                    Spacer()
                    if !trashed.isEmpty {
                        Button(tr("Vider la corbeille", "Empty trash")) { confirmEmpty = true }
                            .buttonStyle(QuietButtonStyle(destructive: true))
                    }
                }

                if trashed.isEmpty {
                    Card {
                        Text(tr("La corbeille est vide.", "Trash is empty.")).body(13).foregroundStyle(Ink.secondary)
                    }
                } else {
                    Card(padding: 0) {
                        ForEach(Array(trashed.enumerated()), id: \.element.id) { idx, note in
                            if idx > 0 { Divider().overlay(Ink.hairline) }
                            HStack(spacing: 12) {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(note.title).body(13.5, weight: .medium).foregroundStyle(Ink.primary)
                                    Text(note.date.formatted(date: .abbreviated, time: .shortened))
                                        .body(11.5).foregroundStyle(Ink.muted)
                                }
                                Spacer()
                                Button(tr("Restaurer", "Restore")) {
                                    core.send("meeting_restore", ["id": note.id])
                                    onOpenNote(note.id)
                                }.buttonStyle(QuietButtonStyle())
                                Button {
                                    core.send("meeting_delete", ["id": note.id])
                                } label: { Image(systemName: "trash") }
                                .buttonStyle(QuietButtonStyle(destructive: true))
                            }
                            .padding(.horizontal, 16).padding(.vertical, 12)
                        }
                    }
                }
            }
            .frame(maxWidth: 700, alignment: .leading)
            .padding(.horizontal, 36).padding(.top, 32).padding(.bottom, 48)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .background(Ink.paper)
        .alert(tr("Vider définitivement la corbeille ?", "Permanently empty trash?"), isPresented: $confirmEmpty) {
            Button(tr("Vider", "Empty"), role: .destructive) { core.send("meeting_empty_trash") }
            Button(tr("Annuler", "Cancel"), role: .cancel) {}
        } message: {
            Text(tr("Les notes et leurs enregistrements audio seront supprimés de ce Mac.", "Notes and their audio recordings will be permanently deleted."))
        }
    }
}
