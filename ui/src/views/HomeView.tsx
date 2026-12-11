import { useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  ArrowUp,
  Calendar,
  FileText,
  Mic,
  Plus,
  RefreshCw,
  Video,
} from "lucide-react";
import type {
  AppState,
  CalendarEvent,
  CalendarSnapshot,
  MeetingEntry,
} from "../lib/types";
import { epochToDate, formatDuration, openExternalUrl } from "../lib/bridge";
import { springs } from "../lib/motion";

interface HomeViewProps {
  state: AppState;
  spaceFilter: string | null;
  calendar: CalendarSnapshot;
  calendarLoading: boolean;
  onRefreshCalendar: () => void;
  onOpenNote: (id: number) => void;
  onCreateNote: (opts?: {
    title?: string;
    calendarUid?: string;
    participants?: string[];
    startNow?: boolean;
  }) => void;
  onAskQuestion: (question: string) => void;
  onOpenSettings: (tab?: string) => void;
}

function groupNotesByDate(notes: MeetingEntry[]) {
  const now = new Date();
  const today = now.toDateString();
  const yesterday = new Date(now.getTime() - 86400000).toDateString();
  const weekAgo = now.getTime() - 7 * 86400000;

  const groups: { label: string; items: MeetingEntry[] }[] = [
    { label: "Aujourd'hui", items: [] },
    { label: "Hier", items: [] },
    { label: "Cette semaine", items: [] },
    { label: "Plus ancien", items: [] },
  ];

  for (const n of notes) {
    const d = epochToDate(n.at);
    if (Number.isNaN(d.getTime())) {
      groups[3].items.push(n);
      continue;
    }
    const ds = d.toDateString();
    if (ds === today) groups[0].items.push(n);
    else if (ds === yesterday) groups[1].items.push(n);
    else if (d.getTime() >= weekAgo) groups[2].items.push(n);
    else groups[3].items.push(n);
  }
  return groups.filter((g) => g.items.length > 0);
}

function formatTimeShort(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
}

function formatDayBadge(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  if (d.toDateString() === now.toDateString()) return "Aujourd'hui";
  const tomorrow = new Date(now.getTime() + 86400000);
  if (d.toDateString() === tomorrow.toDateString()) return "Demain";
  return d.toLocaleDateString("fr-FR", { weekday: "short", day: "numeric", month: "short" });
}

export function HomeView({
  state,
  spaceFilter,
  calendar,
  calendarLoading,
  onRefreshCalendar,
  onOpenNote,
  onCreateNote,
  onAskQuestion,
  onOpenSettings,
}: HomeViewProps) {
  const [omnibar, setOmnibar] = useState("");
  const [focused, setFocused] = useState(false);

  const activeSpace = useMemo(
    () => state.meetings.spaces.find((s) => s.id === spaceFilter) ?? null,
    [state.meetings.spaces, spaceFilter]
  );

  const filteredNotes = useMemo(() => {
    return state.meetings.items.filter(
      (n) => !spaceFilter || n.space_id === spaceFilter
    );
  }, [state.meetings.items, spaceFilter]);

  const groups = useMemo(() => groupNotesByDate(filteredNotes), [filteredNotes]);

  const upcomingEvents = useMemo(
    () => calendar.events.slice(0, 4),
    [calendar.events]
  );

  const handleCalendarClick = (ev: CalendarEvent) => {
    onCreateNote({
      title: ev.title,
      calendarUid: ev.uid,
      participants: ev.attendees,
      startNow: false,
    });
  };

  const submitOmnibar = () => {
    const q = omnibar.trim();
    if (!q) return;
    setOmnibar("");
    onAskQuestion(q);
  };

  return (
    <div className="relative h-full flex flex-col">
      {/* Main scrollable content */}
      <div className="flex-1 overflow-y-auto px-10 pt-10 pb-32">
        <div className="max-w-[740px] mx-auto space-y-8">
          {/* Header */}
          <div className="flex items-end justify-between gap-4">
            <div>
              <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)] leading-tight">
                {activeSpace ? activeSpace.name : "Accueil"}
              </h1>
              <p className="text-[13px] text-[var(--ink-tertiary)] mt-1">
                {filteredNotes.length === 0
                  ? "Vos notes et réunions locales apparaîtront ici"
                  : `${filteredNotes.length} note${filteredNotes.length > 1 ? "s" : ""} · Cohere Transcribe 2 local`}
              </p>
            </div>
            <div className="flex items-center gap-2">
              <motion.button
                whileTap={{ scale: 0.96 }}
                transition={springs.tactile}
                onClick={() => onCreateNote({ startNow: true })}
                className="flex items-center gap-2 px-3.5 py-2 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[13px] font-medium hover:opacity-90 transition cursor-pointer"
              >
                <Mic className="w-3.5 h-3.5" />
                <span>Nouvelle écoute</span>
              </motion.button>
              <motion.button
                whileTap={{ scale: 0.96 }}
                transition={springs.tactile}
                onClick={() => onCreateNote({})}
                className="flex items-center gap-1.5 px-3 py-2 rounded-full bg-[var(--bg-card)] text-[var(--ink)] text-[13px] border border-[var(--border)] hover:border-[var(--border-strong)] transition cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>Note</span>
              </motion.button>
            </div>
          </div>

          {/* À venir (Calendar card — Home only) */}
          {!activeSpace && (
            <section className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium tracking-wide uppercase text-[var(--ink-tertiary)]">
                  À venir
                </span>
                <div className="flex items-center gap-2">
                  <motion.button
                    whileTap={{ scale: 0.92 }}
                    onClick={onRefreshCalendar}
                    className="p-1.5 rounded-lg text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
                    title="Actualiser le calendrier"
                  >
                    <RefreshCw
                      className={`w-3.5 h-3.5 ${calendarLoading ? "animate-spin" : ""}`}
                    />
                  </motion.button>
                </div>
              </div>

              {upcomingEvents.length > 0 ? (
                <div
                  className="rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] divide-y divide-[var(--border)] overflow-hidden"
                  style={{ boxShadow: "var(--shadow-card)" }}
                >
                  {upcomingEvents.map((ev) => (
                    <motion.div
                      key={ev.uid}
                      whileHover={{ backgroundColor: "var(--bg-hover)" }}
                      transition={springs.hover}
                      onClick={() => handleCalendarClick(ev)}
                      className="flex items-center gap-3.5 px-4 py-3 cursor-pointer"
                    >
                      <span
                        className="w-[3px] h-9 rounded-full shrink-0"
                        style={{ backgroundColor: "var(--accent-cal)" }}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="text-[14px] font-medium text-[var(--ink)] truncate">
                          {ev.title}
                        </div>
                        <div className="text-[12px] text-[var(--ink-secondary)] mt-0.5 flex items-center gap-2">
                          <span>{formatDayBadge(ev.start_iso)}</span>
                          <span className="text-[var(--ink-tertiary)]">·</span>
                          <span className="font-mono-num">
                            {formatTimeShort(ev.start_iso)} – {formatTimeShort(ev.end_iso)}
                          </span>
                          {ev.calendar_name && (
                            <>
                              <span className="text-[var(--ink-tertiary)]">·</span>
                              <span className="text-[var(--ink-tertiary)] truncate">
                                {ev.calendar_name}
                              </span>
                            </>
                          )}
                        </div>
                      </div>
                      {ev.meeting_url && (
                        <motion.button
                          whileTap={{ scale: 0.93 }}
                          onClick={(e) => {
                            e.stopPropagation();
                            void openExternalUrl(ev.meeting_url!);
                          }}
                          className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-[var(--bg-active)] text-[12px] text-[var(--ink-secondary)] hover:text-[var(--ink)] border border-[var(--border)] transition cursor-pointer"
                        >
                          <Video className="w-3.5 h-3.5" />
                          <span>Rejoindre</span>
                        </motion.button>
                      )}
                    </motion.div>
                  ))}
                </div>
              ) : (
                <div className="rounded-2xl bg-[var(--bg-card)]/60 border border-[var(--border)] px-4 py-3.5 flex items-center justify-between gap-4">
                  <div className="flex items-center gap-3">
                    <Calendar className="w-4 h-4 text-[var(--ink-tertiary)] shrink-0" />
                    <div className="text-[13px] text-[var(--ink-secondary)]">
                      {calendar.ics_count > 0 || calendar.apple_status === "authorized"
                        ? "Aucune réunion prévue dans les 7 prochains jours."
                        : "Connectez Google Agenda (iCal) ou votre calendrier pour préparer vos notes en un clic."}
                    </div>
                  </div>
                  <button
                    onClick={() => onOpenSettings("calendar")}
                    className="text-[12.5px] font-medium text-[var(--accent-cal)] hover:underline shrink-0 cursor-pointer"
                  >
                    Configurer
                  </button>
                </div>
              )}
            </section>
          )}

          {/* Chronological Notes Feed */}
          {groups.length > 0 ? (
            <div className="space-y-6">
              {groups.map((group) => (
                <section key={group.label} className="space-y-2">
                  <div className="text-[12px] font-medium tracking-wide uppercase text-[var(--ink-tertiary)] px-1">
                    {group.label}
                  </div>
                  <div className="space-y-1">
                    {group.items.map((note) => {
                      const isRec = state.meetings.recording_id === note.id;
                      const preview =
                        note.enhanced_notes ||
                        note.notes ||
                        note.turns[0]?.text ||
                        "";
                      return (
                        <motion.button
                          key={note.id}
                          whileHover={{ x: 2 }}
                          whileTap={{ scale: 0.992 }}
                          transition={springs.hover}
                          onClick={() => onOpenNote(note.id)}
                          className="w-full flex items-center gap-3.5 px-3.5 py-3 rounded-xl text-left hover:bg-[var(--bg-card)]/70 transition-colors cursor-pointer group"
                        >
                          <div className="w-8 h-8 rounded-lg bg-[var(--bg-card)] border border-[var(--border)] flex items-center justify-center shrink-0">
                            {isRec ? (
                              <span className="w-2.5 h-2.5 rounded-full bg-[var(--accent-danger)] animate-pulse" />
                            ) : (
                              <FileText className="w-4 h-4 text-[var(--ink-secondary)]" />
                            )}
                          </div>
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <span className="text-[14px] font-medium text-[var(--ink)] truncate">
                                {note.title || "Note sans titre"}
                              </span>
                              {isRec && (
                                <span className="text-[11px] font-medium px-1.5 py-0.5 rounded-full bg-[var(--accent-danger)]/15 text-[var(--accent-danger)]">
                                  En direct
                                </span>
                              )}
                            </div>
                            {preview && (
                              <div className="text-[12.5px] text-[var(--ink-tertiary)] truncate mt-0.5">
                                {preview.replace(/[#*_`>]/g, "")}
                              </div>
                            )}
                          </div>
                          <div className="text-right shrink-0 text-[12px] text-[var(--ink-tertiary)] font-mono-num">
                            <div>
                              {epochToDate(note.at).toLocaleTimeString("fr-FR", {
                                hour: "2-digit",
                                minute: "2-digit",
                              })}
                            </div>
                            {note.seconds > 0 && (
                              <div className="text-[11px] opacity-80">
                                {formatDuration(note.seconds)}
                              </div>
                            )}
                          </div>
                        </motion.button>
                      );
                    })}
                  </div>
                </section>
              ))}
            </div>
          ) : (
            <div className="py-16 text-center space-y-3">
              <div className="font-editorial text-[20px] text-[var(--ink-secondary)]">
                Un espace calme pour vos réunions et idées
              </div>
              <p className="text-[13px] text-[var(--ink-tertiary)] max-w-sm mx-auto">
                Lancez une écoute locale avec Cohere Transcribe 2 ou commencez à écrire une note en Markdown.
              </p>
            </div>
          )}
        </div>
      </div>

      {/* Translucent floating bottom omnibar with focus elevation */}
      <div className="pointer-events-none absolute inset-x-0 bottom-0 pb-6 px-8 flex justify-center bg-gradient-to-t from-[var(--bg-canvas)] via-[var(--bg-canvas)]/85 to-transparent pt-8">
        <motion.div
          animate={{
            y: focused ? -2 : 0,
            scale: focused ? 1.008 : 1,
          }}
          transition={springs.snappy}
          className={`pointer-events-auto w-full max-w-[600px] h-[50px] rounded-full bg-[var(--bg-floating)]/95 backdrop-blur-md border flex items-center gap-2.5 pl-5 pr-2 transition-colors ${
            focused ? "border-[var(--border-strong)]" : "border-[var(--border)]"
          }`}
          style={{ boxShadow: "var(--shadow-float)" }}
        >
          <input
            value={omnibar}
            onFocus={() => setFocused(true)}
            onBlur={() => setFocused(false)}
            onChange={(e) => setOmnibar(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitOmnibar();
            }}
            placeholder="Poser une question sur toutes vos notes…"
            className="flex-1 bg-transparent text-[13.5px] text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none"
          />
          <motion.button
            whileTap={{ scale: 0.92 }}
            transition={springs.tactile}
            onClick={submitOmnibar}
            disabled={!omnibar.trim()}
            className="w-8 h-8 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] flex items-center justify-center disabled:opacity-25 hover:opacity-90 transition cursor-pointer shrink-0"
            title="Envoyer"
          >
            <ArrowUp className="w-4 h-4" />
          </motion.button>
        </motion.div>
      </div>
    </div>
  );
}
