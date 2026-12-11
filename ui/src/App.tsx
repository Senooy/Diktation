import { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AudioLines,
  BookOpen,
  Folder,
  Home,
  MessageSquare,
  PanelLeft,
  Plus,
  Search,
  Settings,
  Trash2,
} from "lucide-react";
import type { AppState, CalendarSnapshot } from "./lib/types";
import {
  fetchCalendar,
  getState,
  onAppAction,
  onStateChanged,
  sendCommand,
  startMeetingCapture,
  stopMeetingCapture,
} from "./lib/bridge";
import {
  DEFAULT_SHORTCUTS,
  formatShortcut,
  matchesShortcut,
} from "./lib/shortcuts";
import { springs } from "./lib/motion";
import { HomeView } from "./views/HomeView";
import { NoteWorkspaceView } from "./views/NoteWorkspaceView";
import { ChatView } from "./views/ChatView";
import { DictationHubView } from "./views/DictationHubView";
import { RecipesView } from "./views/RecipesView";
import { TrashView } from "./views/TrashView";
import { SettingsView } from "./views/SettingsView";
import { QuickSearchModal } from "./components/QuickSearchModal";
import { FloatingModal } from "./components/FloatingModal";
import { FloatingPill } from "./views/FloatingPill";
import { FloatingNub } from "./views/FloatingNub";

type NavRoute =
  | { kind: "home"; spaceId: string | null }
  | { kind: "note"; noteId: number }
  | { kind: "chat" }
  | { kind: "dictation" }
  | { kind: "recipes" }
  | { kind: "trash" }
  | { kind: "settings"; tab?: string };

export function App() {
  // Route dedicated lightweight overlay windows (`#pill`, `#nub`)
  const hash = typeof window !== "undefined" ? window.location.hash : "";
  if (hash === "#pill") return <FloatingPill />;
  if (hash === "#nub") return <FloatingNub />;
  return <DesktopWorkspace />;
}

function DesktopWorkspace() {
  const [state, setState] = useState<AppState | null>(null);
  const [route, setRoute] = useState<NavRoute>({ kind: "home", spaceId: null });
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [searchOpen, setSearchOpen] = useState(false);
  const [newSpaceOpen, setNewSpaceOpen] = useState(false);
  const [newSpaceName, setNewSpaceName] = useState("");
  const [pendingChatPrompt, setPendingChatPrompt] = useState<string | null>(null);
  const [calendar, setCalendar] = useState<CalendarSnapshot>({
    events: [],
    apple_status: "loading",
    ics_count: 0,
    error: null,
  });
  const [calendarLoading, setCalendarLoading] = useState(false);

  const refreshState = useCallback(async () => {
    const next = await getState();
    if (next) setState(next);
  }, []);

  const refreshCalendar = useCallback(async () => {
    setCalendarLoading(true);
    try {
      setCalendar(await fetchCalendar());
    } finally {
      setCalendarLoading(false);
    }
  }, []);

  useEffect(() => {
    void refreshState();
    void refreshCalendar();
    let unState: (() => void) | undefined;
    let unAction: (() => void) | undefined;

    void onStateChanged(() => void refreshState()).then((fn) => {
      unState = fn;
    });
    void onAppAction((action) => {
      if (action === "new_note") void handleCreateNote({});
    }).then((fn) => {
      unAction = fn;
    });

    const calInterval = window.setInterval(() => void refreshCalendar(), 5 * 60 * 1000);
    return () => {
      unState?.();
      unAction?.();
      window.clearInterval(calInterval);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Poll briefly at startup until the Rust core finishes initializing
  useEffect(() => {
    if (state) return;
    const id = window.setInterval(() => void refreshState(), 120);
    return () => window.clearInterval(id);
  }, [state, refreshState]);

  // Apply adaptive Dark / Light / System theme cleanly across macOS, Windows & Linux
  useEffect(() => {
    const pref = state?.prefs.theme ?? "dark";
    const apply = (mode: "dark" | "light") => {
      document.documentElement.setAttribute("data-theme", mode);
    };
    if (pref === "system") {
      const mq = window.matchMedia("(prefers-color-scheme: dark)");
      apply(mq.matches ? "dark" : "light");
      const listener = (e: MediaQueryListEvent) =>
        apply(e.matches ? "dark" : "light");
      mq.addEventListener("change", listener);
      return () => mq.removeEventListener("change", listener);
    }
    apply(pref);
  }, [state?.prefs.theme]);

  const handleCreateNote = useCallback(
    async (opts?: {
      title?: string;
      calendarUid?: string;
      participants?: string[];
      startNow?: boolean;
    }) => {
      const defaultTitle =
        opts?.title ||
        `Note du ${new Date().toLocaleDateString("fr-FR")} ${new Date().toLocaleTimeString(
          "fr-FR",
          { hour: "2-digit", minute: "2-digit" }
        )}`;
      const spaceId =
        route.kind === "home" && route.spaceId ? route.spaceId : "my-notes";
      await sendCommand({
        cmd: "meeting_create",
        title: defaultTitle,
        space_id: spaceId,
        calendar_uid: opts?.calendarUid ?? "",
        participants: opts?.participants ?? [],
      });
      // Poll briefly for the newly created/deduplicated note id
      for (let i = 0; i < 15; i++) {
        await new Promise((r) => setTimeout(r, 40));
        const fresh = await getState();
        if (fresh) {
          setState(fresh);
          const targetId = fresh.meetings.selected_id ?? fresh.meetings.items[0]?.id;
          if (targetId) {
            setRoute({ kind: "note", noteId: targetId });
            if (opts?.startNow) {
              await startMeetingCapture(targetId, true);
            }
            return;
          }
        }
      }
    },
    [route]
  );

  // Raccourcis clavier dynamiques configurés dans Réglages › Raccourcis
  useEffect(() => {
    const sc = { ...DEFAULT_SHORTCUTS, ...(state?.prefs.shortcuts ?? {}) };
    const mac = (state?.platform ?? "macos") === "macos";

    const onKeyDown = (e: KeyboardEvent) => {
      if (matchesShortcut(e, sc.quick_search, mac)) {
        e.preventDefault();
        setSearchOpen((o) => !o);
      } else if (matchesShortcut(e, sc.new_note, mac)) {
        e.preventDefault();
        void handleCreateNote({});
      } else if (matchesShortcut(e, sc.settings, mac)) {
        e.preventDefault();
        setRoute({ kind: "settings" });
      } else if (matchesShortcut(e, sc.toggle_sidebar, mac)) {
        e.preventDefault();
        setSidebarOpen((o) => !o);
      } else if (matchesShortcut(e, sc.toggle_recording, mac)) {
        e.preventDefault();
        if (state && route.kind === "note") {
          const isRec = state.meetings.recording_id === route.noteId;
          if (isRec) {
            void stopMeetingCapture(route.noteId);
          } else {
            void startMeetingCapture(route.noteId, true);
          }
        } else {
          void handleCreateNote({ startNow: true });
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleCreateNote, state, route]);

  const activeNote = useMemo(() => {
    if (!state || route.kind !== "note") return null;
    return state.meetings.items.find((n) => n.id === route.noteId) ?? null;
  }, [state, route]);

  const activeNavKey = useMemo(() => {
    if (route.kind === "home") return route.spaceId ? `space:${route.spaceId}` : "home";
    return route.kind;
  }, [route]);

  const isMac = (state?.platform ?? "macos") === "macos";

  if (!state) {
    return (
      <div className="h-full flex items-center justify-center bg-[var(--bg-canvas)] text-[var(--ink-tertiary)] text-[13.5px]">
        Démarrage de Diktation…
      </div>
    );
  }

  const activeModelLabel =
    state.catalog.find((m) => m.file === state.prefs.model)?.title ??
    "Cohere 2 Nano";

  return (
    <div className="h-full flex bg-[var(--bg-canvas)] text-[var(--ink)] overflow-hidden">
      {/* Quiet 204px Sidebar with gliding matched selection */}
      <AnimatePresence initial={false}>
        {sidebarOpen && (
          <motion.aside
            initial={{ width: 0, opacity: 0 }}
            animate={{ width: 212, opacity: 1 }}
            exit={{ width: 0, opacity: 0 }}
            transition={springs.gentle}
            className="h-full bg-[var(--bg-sidebar)] border-r border-[var(--border)] flex flex-col shrink-0 overflow-hidden"
          >
            {/* Top drag bar (respects macOS traffic lights when overlay titlebar is active) */}
            <div
              data-tauri-drag-region
              className={`h-11 flex items-center justify-end gap-1 px-2.5 shrink-0 ${
                isMac ? "pl-[76px]" : "pl-3"
              }`}
            >
              <button
                onClick={() => setSidebarOpen(false)}
                className="p-1.5 rounded-lg text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
                title="Masquer la barre latérale"
              >
                <PanelLeft className="w-4 h-4" />
              </button>
              <button
                onClick={() => setSearchOpen(true)}
                className="p-1.5 rounded-lg text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
                title={`Recherche rapide (${formatShortcut(
                  state.prefs.shortcuts?.quick_search ?? DEFAULT_SHORTCUTS.quick_search,
                  isMac
                )})`}
              >
                <Search className="w-4 h-4" />
              </button>
            </div>

            {/* Primary navigation */}
            <nav className="px-2.5 pt-1 space-y-0.5">
              <SidebarItem
                id="home"
                activeId={activeNavKey}
                icon={<Home className="w-4 h-4" />}
                label="Accueil"
                onClick={() => setRoute({ kind: "home", spaceId: null })}
              />
              <SidebarItem
                id="chat"
                activeId={activeNavKey}
                icon={<MessageSquare className="w-4 h-4" />}
                label="Chat"
                onClick={() => setRoute({ kind: "chat" })}
              />
              <SidebarItem
                id="dictation"
                activeId={activeNavKey}
                icon={<AudioLines className="w-4 h-4" />}
                label="Dictée"
                badge={state.stats.count > 0 ? String(state.stats.count) : undefined}
                onClick={() => setRoute({ kind: "dictation" })}
              />
            </nav>

            {/* Spaces section */}
            <div className="mt-6 px-2.5 flex-1 overflow-y-auto space-y-1">
              <div className="flex items-center justify-between px-2.5 pb-1">
                <span className="text-[11.5px] font-medium text-[var(--ink-tertiary)]">
                  Espaces
                </span>
                <button
                  onClick={() => {
                    setNewSpaceName("");
                    setNewSpaceOpen(true);
                  }}
                  className="p-1 rounded-md text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
                  title="Nouvel espace"
                >
                  <Plus className="w-3.5 h-3.5" />
                </button>
              </div>
              {state.meetings.spaces.map((s) => {
                const count = state.meetings.items.filter(
                  (n) => n.space_id === s.id
                ).length;
                return (
                  <SidebarItem
                    key={s.id}
                    id={`space:${s.id}`}
                    activeId={activeNavKey}
                    icon={<Folder className="w-3.5 h-3.5" />}
                    label={s.name}
                    badge={count > 0 ? String(count) : undefined}
                    onClick={() => setRoute({ kind: "home", spaceId: s.id })}
                  />
                );
              })}
            </div>

            {/* Bottom utilities + Local engine status chip */}
            <div className="p-2.5 space-y-2 border-t border-[var(--border)]">
              <div className="flex items-center gap-1 px-1">
                <button
                  onClick={() => setRoute({ kind: "recipes" })}
                  className={`p-2 rounded-lg transition cursor-pointer ${
                    route.kind === "recipes"
                      ? "bg-[var(--bg-active)] text-[var(--ink)]"
                      : "text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)]"
                  }`}
                  title="Recettes de synthèse"
                >
                  <BookOpen className="w-4 h-4" />
                </button>
                <button
                  onClick={() => setRoute({ kind: "settings" })}
                  className={`p-2 rounded-lg transition cursor-pointer ${
                    route.kind === "settings"
                      ? "bg-[var(--bg-active)] text-[var(--ink)]"
                      : "text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)]"
                  }`}
                  title="Réglages"
                >
                  <Settings className="w-4 h-4" />
                </button>
                <button
                  onClick={() => setRoute({ kind: "trash" })}
                  className={`p-2 rounded-lg transition cursor-pointer ${
                    route.kind === "trash"
                      ? "bg-[var(--bg-active)] text-[var(--ink)]"
                      : "text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)]"
                  }`}
                  title="Corbeille"
                >
                  <Trash2 className="w-4 h-4" />
                </button>
              </div>

              <button
                onClick={() => setRoute({ kind: "dictation" })}
                className="w-full px-3 py-2 rounded-xl bg-[var(--bg-canvas)]/70 border border-[var(--border)] text-left hover:border-[var(--border-strong)] transition cursor-pointer"
              >
                <div className="flex items-center gap-2">
                  <span
                    className={`w-2 h-2 rounded-full shrink-0 ${
                      state.engine.ready
                        ? "bg-[var(--accent-green)]"
                        : state.engine.failed
                          ? "bg-[var(--accent-danger)]"
                          : "bg-[var(--accent-amber)] animate-pulse"
                    }`}
                  />
                  <span className="text-[12px] font-medium text-[var(--ink)] truncate">
                    {activeModelLabel}
                  </span>
                </div>
                <div className="text-[11px] text-[var(--ink-tertiary)] mt-0.5 truncate">
                  Local · {state.asr_backend.toUpperCase()}
                </div>
              </button>
            </div>
          </motion.aside>
        )}
      </AnimatePresence>

      {/* Main Content Canvas */}
      <main className="relative flex-1 min-w-0 h-full overflow-hidden">
        {!sidebarOpen && (
          <div className={`absolute top-2.5 z-30 flex items-center gap-1 ${isMac ? "left-[76px]" : "left-3"}`}>
            <button
              onClick={() => setSidebarOpen(true)}
              className="p-1.5 rounded-lg text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              title="Afficher la barre latérale"
            >
              <PanelLeft className="w-4 h-4" />
            </button>
          </div>
        )}

        {route.kind === "home" && (
          <motion.div
            key={`home-${route.spaceId ?? "all"}`}
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <HomeView
              state={state}
              spaceFilter={route.spaceId}
              calendar={calendar}
              calendarLoading={calendarLoading}
              onRefreshCalendar={() => void refreshCalendar()}
              onOpenNote={(id) => {
                void sendCommand({ cmd: "meeting_select", id });
                setRoute({ kind: "note", noteId: id });
              }}
              onCreateNote={(opts) => void handleCreateNote(opts)}
              onAskQuestion={(q) => {
                setPendingChatPrompt(q);
                setRoute({ kind: "chat" });
              }}
              onOpenSettings={(tab) => setRoute({ kind: "settings", tab })}
            />
          </motion.div>
        )}

        {route.kind === "note" && activeNote && (
          <motion.div
            key={`note-${activeNote.id}`}
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <NoteWorkspaceView
              state={state}
              note={activeNote}
              onBack={() => setRoute({ kind: "home", spaceId: null })}
            />
          </motion.div>
        )}

        {route.kind === "chat" && (
          <motion.div
            key="chat"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <ChatView
              state={state}
              initialPrompt={pendingChatPrompt}
              onConsumeInitialPrompt={() => setPendingChatPrompt(null)}
            />
          </motion.div>
        )}

        {route.kind === "dictation" && (
          <motion.div
            key="dictation"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <DictationHubView state={state} />
          </motion.div>
        )}

        {route.kind === "recipes" && (
          <motion.div
            key="recipes"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <RecipesView state={state} />
          </motion.div>
        )}

        {route.kind === "trash" && (
          <motion.div
            key="trash"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <TrashView state={state} />
          </motion.div>
        )}

        {route.kind === "settings" && (
          <motion.div
            key="settings"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="h-full"
          >
            <SettingsView
              state={state}
              initialTab={route.tab}
              onRefreshCalendar={() => void refreshCalendar()}
            />
          </motion.div>
        )}
      </main>

      {/* Organic Floating Bloom Modals */}
      <QuickSearchModal
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        notes={state.meetings.items}
        spaces={state.meetings.spaces}
        onSelectNote={(id) => {
          void sendCommand({ cmd: "meeting_select", id });
          setRoute({ kind: "note", noteId: id });
        }}
        onSelectSpace={(id) => setRoute({ kind: "home", spaceId: id })}
        onCreateNote={(title) => void handleCreateNote({ title })}
      />

      <FloatingModal
        open={newSpaceOpen}
        onClose={() => setNewSpaceOpen(false)}
        widthClass="w-[400px]"
      >
        <div className="p-5 space-y-4">
          <div className="font-editorial text-[20px] text-[var(--ink)]">
            Nouvel espace
          </div>
          <input
            autoFocus
            value={newSpaceName}
            onChange={(e) => setNewSpaceName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && newSpaceName.trim()) {
                void sendCommand({
                  cmd: "meeting_space_create",
                  name: newSpaceName.trim(),
                });
                setNewSpaceOpen(false);
              }
            }}
            placeholder="Nom de l'espace (ex. Clients, Produit…)"
            className="w-full px-3.5 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border)] text-[13.5px] text-[var(--ink)] outline-none focus:border-[var(--border-strong)]"
          />
          <div className="flex justify-end gap-2">
            <button
              onClick={() => setNewSpaceOpen(false)}
              className="px-3.5 py-1.5 rounded-full text-[13px] text-[var(--ink-secondary)] hover:text-[var(--ink)] cursor-pointer"
            >
              Annuler
            </button>
            <motion.button
              whileTap={{ scale: 0.96 }}
              onClick={() => {
                if (!newSpaceName.trim()) return;
                void sendCommand({
                  cmd: "meeting_space_create",
                  name: newSpaceName.trim(),
                });
                setNewSpaceOpen(false);
              }}
              disabled={!newSpaceName.trim()}
              className="px-4 py-1.5 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[13px] font-medium disabled:opacity-35 cursor-pointer"
            >
              Créer
            </motion.button>
          </div>
        </div>
      </FloatingModal>
    </div>
  );
}

function SidebarItem({
  id,
  activeId,
  icon,
  label,
  badge,
  onClick,
}: {
  id: string;
  activeId: string;
  icon: React.ReactNode;
  label: string;
  badge?: string;
  onClick: () => void;
}) {
  const active = id === activeId;
  return (
    <motion.button
      whileTap={{ scale: 0.98 }}
      transition={springs.tactile}
      onClick={onClick}
      className={`relative w-full flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg text-[13px] transition-colors cursor-pointer ${
        active
          ? "text-[var(--ink)] font-medium"
          : "text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)]"
      }`}
    >
      {active && (
        <motion.span
          layoutId="sidebar-pill"
          transition={springs.snappy}
          className="absolute inset-0 rounded-lg bg-[var(--bg-active)]"
        />
      )}
      <span className="relative z-10 flex items-center gap-2.5 min-w-0">
        <span className="opacity-80 shrink-0">{icon}</span>
        <span className="truncate">{label}</span>
      </span>
      {badge && (
        <span className="relative z-10 text-[11px] font-mono-num text-[var(--ink-tertiary)]">
          {badge}
        </span>
      )}
    </motion.button>
  );
}
