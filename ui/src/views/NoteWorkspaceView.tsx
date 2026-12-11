import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowLeft,
  ArrowUp,
  AudioLines,
  Check,
  ChevronDown,
  Copy,
  Download,
  Folder,
  Loader2,
  Mic,
  PanelRight,
  Square,
  Trash2,
  X,
} from "lucide-react";
import type { AppState, MeetingEntry } from "../lib/types";
import {
  askNoteChat,
  enhanceNote,
  epochToDate,
  formatDuration,
  getMeetingLevel,
  sendCommand,
  startMeetingCapture,
  stopMeetingCapture,
} from "../lib/bridge";
import { springs } from "../lib/motion";
import { MarkdownEditor } from "../components/MarkdownEditor";
import { MarkdownView } from "../components/MarkdownView";

interface NoteWorkspaceViewProps {
  state: AppState;
  note: MeetingEntry;
  onBack: () => void;
}

type NoteTab = "notes" | "enhanced" | "transcript";

export function NoteWorkspaceView({
  state,
  note,
  onBack,
}: NoteWorkspaceViewProps) {
  const [tab, setTab] = useState<NoteTab>(
    note.enhanced_notes ? "enhanced" : "notes"
  );
  const [title, setTitle] = useState(note.title);
  const [draftNotes, setDraftNotes] = useState(note.notes);
  const [captureSystem, setCaptureSystem] = useState(true);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [chatOpen, setChatOpen] = useState(false);
  const [chatInput, setChatInput] = useState("");
  const [chatBusy, setChatBusy] = useState(false);
  const [enhanceBusy, setEnhanceBusy] = useState(false);
  const [enhanceErr, setEnhanceErr] = useState<string | null>(null);
  const [selectedRecipeId, setSelectedRecipeId] = useState(
    note.recipe_id || "auto"
  );
  const [copied, setCopied] = useState(false);
  const [spaceMenuOpen, setSpaceMenuOpen] = useState(false);
  const [recipeMenuOpen, setRecipeMenuOpen] = useState(false);
  const [level, setLevel] = useState(0);
  const [barFocused, setBarFocused] = useState(false);
  const [highlightSec, setHighlightSec] = useState<number | null>(null);

  const saveTimer = useRef<number | null>(null);
  const isRecording = state.meetings.recording_id === note.id;

  // Sync local state when switching to a different note id
  useEffect(() => {
    setTitle(note.title);
    setDraftNotes(note.notes);
    setSelectedRecipeId(note.recipe_id || "auto");
    setTab(note.enhanced_notes ? "enhanced" : "notes");
    setEnhanceErr(null);
  }, [note.id]);

  // Poll live mic level during meeting recording
  useEffect(() => {
    if (!isRecording) {
      setLevel(0);
      return;
    }
    const id = window.setInterval(async () => {
      try {
        setLevel(await getMeetingLevel());
      } catch {
        // ignore
      }
    }, 90);
    return () => window.clearInterval(id);
  }, [isRecording]);

  const scheduleNotesSave = (next: string) => {
    setDraftNotes(next);
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      void sendCommand({ cmd: "meeting_edit", id: note.id, notes: next });
    }, 350);
  };

  const commitTitle = () => {
    const t = title.trim() || "Note sans titre";
    if (t !== note.title) {
      void sendCommand({ cmd: "meeting_edit", id: note.id, title: t });
    }
  };

  const transcriptSegments = useMemo(() => note.turns ?? [], [note.turns]);

  const transcriptPlain = useMemo(() => {
    return transcriptSegments
      .map((t) => {
        const spk = note.names?.[t.speaker] || t.speaker;
        return `[${formatDuration(t.start)}] ${spk ? `${spk} : ` : ""}${t.text}`;
      })
      .join("\n");
  }, [transcriptSegments, note.names]);

  const noteMessages = useMemo(
    () => state.meetings.chat.filter((m) => m.meeting_id === note.id),
    [state.meetings.chat, note.id]
  );

  const currentSpace =
    state.meetings.spaces.find((s) => s.id === note.space_id) ??
    state.meetings.spaces[0];

  const currentRecipe =
    state.meetings.recipes.find((r) => r.id === selectedRecipeId) ??
    state.meetings.recipes[0];

  const handleToggleRecording = async () => {
    if (isRecording) {
      await stopMeetingCapture(note.id);
    } else {
      await startMeetingCapture(note.id, captureSystem);
      setDrawerOpen(true);
    }
  };

  const handleEnhance = async (recipeOverride?: string) => {
    const recId = recipeOverride ?? selectedRecipeId;
    const recipe =
      state.meetings.recipes.find((r) => r.id === recId) ??
      state.meetings.recipes[0];
    if (!draftNotes.trim() && !transcriptPlain.trim()) {
      setEnhanceErr(
        "Ajoutez quelques notes ou enregistrez un échange avant de lancer la synthèse."
      );
      return;
    }
    setEnhanceBusy(true);
    setEnhanceErr(null);
    setSelectedRecipeId(recId);
    try {
      await enhanceNote({
        noteId: note.id,
        title: title || "Note de réunion",
        userNotes: draftNotes,
        transcript: transcriptPlain,
        recipeId: recId,
        recipePrompt:
          recipe?.prompt ||
          "Synthétise les points clés, décisions et prochaines actions en Markdown clair.",
      });
      setTab("enhanced");
    } catch (e) {
      setEnhanceErr(String(e));
    } finally {
      setEnhanceBusy(false);
    }
  };

  const handleToggleEnhancedCheckbox = (lineIndex: number) => {
    const lines = note.enhanced_notes.split("\n");
    const line = lines[lineIndex];
    if (!line) return;
    if (/^\s*[-*+]\s+\[ \]/.test(line)) {
      lines[lineIndex] = line.replace("[ ]", "[x]");
    } else if (/^\s*[-*+]\s+\[[xX]\]/.test(line)) {
      lines[lineIndex] = line.replace(/\[[xX]\]/, "[ ]");
    }
    void sendCommand({
      cmd: "meeting_edit",
      id: note.id,
      enhanced_notes: lines.join("\n"),
      recipe_id: note.recipe_id || selectedRecipeId,
    });
  };

  const handleJumpTimestamp = (secs: number) => {
    setHighlightSec(secs);
    setDrawerOpen(true);
  };

  const handleAskNote = async (preset?: string) => {
    const q = (preset ?? chatInput).trim();
    if (!q || chatBusy) return;
    setChatInput("");
    setChatOpen(true);
    setChatBusy(true);
    try {
      const ctx = [
        `Titre : ${title}`,
        draftNotes ? `Notes :\n${draftNotes}` : "",
        note.enhanced_notes ? `Synthèse :\n${note.enhanced_notes}` : "",
        transcriptPlain ? `Transcription :\n${transcriptPlain}` : "",
      ]
        .filter(Boolean)
        .join("\n\n");
      await askNoteChat({
        noteId: note.id,
        context: ctx,
        history: noteMessages.map((m) => ({ role: m.role, content: m.content })),
        question: q,
      });
    } finally {
      setChatBusy(false);
    }
  };

  const handleCopyMarkdown = async () => {
    const md = [
      `# ${title || "Note sans titre"}`,
      note.enhanced_notes || draftNotes,
      transcriptPlain ? `\n## Transcription\n${transcriptPlain}` : "",
    ]
      .filter(Boolean)
      .join("\n\n");
    await navigator.clipboard.writeText(md);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };

  const handleExportMarkdown = () => {
    const md = [
      `# ${title || "Note sans titre"}`,
      note.enhanced_notes || draftNotes,
      transcriptPlain ? `\n## Transcription\n${transcriptPlain}` : "",
    ]
      .filter(Boolean)
      .join("\n\n");
    const blob = new Blob([md], { type: "text/markdown;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(title || "note").replace(/[^\w\s-]/g, "").trim() || "note"}.md`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const tabs: { id: NoteTab; label: string }[] = [
    { id: "notes", label: "Notes" },
    { id: "enhanced", label: "Synthèse" },
    { id: "transcript", label: "Transcript" },
  ];

  return (
    <div className="relative h-full flex overflow-hidden">
      {/* Main note column */}
      <div className="relative flex-1 flex flex-col min-w-0">
        {/* Quiet borderless top bar */}
        <div
          data-tauri-drag-region
          className="h-12 px-5 flex items-center justify-between gap-3 border-b border-[var(--border)] shrink-0"
        >
          <div className="flex items-center gap-2">
            <motion.button
              whileTap={{ scale: 0.94 }}
              transition={springs.tactile}
              onClick={onBack}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[13px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
            >
              <ArrowLeft className="w-3.5 h-3.5" />
              <span>Accueil</span>
            </motion.button>

            {/* Space picker pill */}
            <div className="relative">
              <button
                onClick={() => setSpaceMenuOpen((o) => !o)}
                className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[12.5px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              >
                <Folder className="w-3.5 h-3.5" />
                <span>{currentSpace?.name ?? "Mes notes"}</span>
                <ChevronDown className="w-3 h-3 opacity-70" />
              </button>
              <AnimatePresence>
                {spaceMenuOpen && (
                  <motion.div
                    initial={{ opacity: 0, y: -4, scale: 0.97 }}
                    animate={{ opacity: 1, y: 0, scale: 1 }}
                    exit={{ opacity: 0, y: -4, scale: 0.97 }}
                    transition={springs.snappy}
                    className="absolute left-0 top-9 z-30 min-w-[180px] rounded-xl bg-[var(--bg-floating)] border border-[var(--border-strong)] p-1"
                    style={{ boxShadow: "var(--shadow-float)" }}
                  >
                    {state.meetings.spaces.map((s) => (
                      <button
                        key={s.id}
                        onClick={() => {
                          setSpaceMenuOpen(false);
                          void sendCommand({
                            cmd: "meeting_edit",
                            id: note.id,
                            space_id: s.id,
                          });
                        }}
                        className="w-full flex items-center justify-between px-2.5 py-1.5 rounded-lg text-[13px] text-[var(--ink)] hover:bg-[var(--bg-active)] transition cursor-pointer"
                      >
                        <span>{s.name}</span>
                        {s.id === note.space_id && (
                          <Check className="w-3.5 h-3.5 text-[var(--accent-green)]" />
                        )}
                      </button>
                    ))}
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            <button
              onClick={() => setCaptureSystem((v) => !v)}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg text-[12px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              title="Source audio de réunion"
            >
              <AudioLines className="w-3.5 h-3.5" />
              <span>{captureSystem ? "Micro + Système" : "Micro seul"}</span>
            </button>

            <motion.button
              whileTap={{ scale: 0.92 }}
              onClick={handleCopyMarkdown}
              className="p-2 rounded-lg text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              title="Copier en Markdown"
            >
              {copied ? (
                <Check className="w-3.5 h-3.5 text-[var(--accent-green)]" />
              ) : (
                <Copy className="w-3.5 h-3.5" />
              )}
            </motion.button>

            <motion.button
              whileTap={{ scale: 0.92 }}
              onClick={handleExportMarkdown}
              className="p-2 rounded-lg text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              title="Exporter .md"
            >
              <Download className="w-3.5 h-3.5" />
            </motion.button>

            <motion.button
              whileTap={{ scale: 0.92 }}
              onClick={() => setDrawerOpen((o) => !o)}
              className={`p-2 rounded-lg transition cursor-pointer ${
                drawerOpen
                  ? "bg-[var(--bg-active)] text-[var(--ink)]"
                  : "text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)]"
              }`}
              title="Tiroir transcription live"
            >
              <PanelRight className="w-3.5 h-3.5" />
            </motion.button>

            <motion.button
              whileTap={{ scale: 0.92 }}
              onClick={() => {
                void sendCommand({ cmd: "meeting_trash", id: note.id });
                onBack();
              }}
              className="p-2 rounded-lg text-[var(--ink-secondary)] hover:text-[var(--accent-danger)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
              title="Déplacer dans la corbeille"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </motion.button>
          </div>
        </div>

        {/* Scrollable editorial canvas */}
        <div className="flex-1 overflow-y-auto px-10 pt-8 pb-36">
          <div className="max-w-[680px] mx-auto">
            {/* Editorial Serif Title */}
            <input
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              onBlur={commitTitle}
              onKeyDown={(e) => {
                if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              }}
              placeholder="Titre de la note"
              className="w-full bg-transparent font-editorial text-[30px] font-medium text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none leading-tight select-text"
            />

            {/* Meta row */}
            <div className="flex items-center gap-3 mt-2 text-[12.5px] text-[var(--ink-tertiary)]">
              <span>
                {epochToDate(note.at).toLocaleDateString("fr-FR", {
                  weekday: "long",
                  day: "numeric",
                  month: "long",
                  hour: "2-digit",
                  minute: "2-digit",
                })}
              </span>
              {note.seconds > 0 && (
                <>
                  <span>·</span>
                  <span className="font-mono-num">{formatDuration(note.seconds)}</span>
                </>
              )}
              {note.participants.length > 0 && (
                <>
                  <span>·</span>
                  <span className="truncate">{note.participants.join(", ")}</span>
                </>
              )}
            </div>

            {/* Quiet gliding tabs + Recipe / Enhance controls */}
            <div className="mt-6 mb-5 flex items-center justify-between border-b border-[var(--border)] pb-2.5">
              <div className="flex items-center gap-5">
                {tabs.map((t) => {
                  const active = tab === t.id;
                  return (
                    <button
                      key={t.id}
                      onClick={() => setTab(t.id)}
                      className={`relative pb-2 text-[13.5px] font-medium transition-colors cursor-pointer ${
                        active
                          ? "text-[var(--ink)]"
                          : "text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                      }`}
                    >
                      {t.label}
                      {active && (
                        <motion.span
                          layoutId="note-tab-underline"
                          transition={springs.snappy}
                          className="absolute inset-x-0 -bottom-[11px] h-[2px] rounded-full bg-[var(--ink)]"
                        />
                      )}
                    </button>
                  );
                })}
              </div>

              {/* Recipe picker + Synthétiser */}
              <div className="flex items-center gap-2">
                <div className="relative">
                  <button
                    onClick={() => setRecipeMenuOpen((o) => !o)}
                    className="flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[12px] text-[var(--ink-secondary)] hover:text-[var(--ink)] bg-[var(--bg-card)] border border-[var(--border)] transition cursor-pointer"
                  >
                    <span>{currentRecipe?.name ?? "Auto"}</span>
                    <ChevronDown className="w-3 h-3 opacity-70" />
                  </button>
                  <AnimatePresence>
                    {recipeMenuOpen && (
                      <motion.div
                        initial={{ opacity: 0, y: -4, scale: 0.97 }}
                        animate={{ opacity: 1, y: 0, scale: 1 }}
                        exit={{ opacity: 0, y: -4, scale: 0.97 }}
                        transition={springs.snappy}
                        className="absolute right-0 top-8 z-30 w-[230px] rounded-xl bg-[var(--bg-floating)] border border-[var(--border-strong)] p-1"
                        style={{ boxShadow: "var(--shadow-float)" }}
                      >
                        {state.meetings.recipes.map((r) => (
                          <button
                            key={r.id}
                            onClick={() => {
                              setRecipeMenuOpen(false);
                              setSelectedRecipeId(r.id);
                            }}
                            className="w-full text-left px-2.5 py-2 rounded-lg hover:bg-[var(--bg-active)] transition cursor-pointer"
                          >
                            <div className="text-[13px] font-medium text-[var(--ink)] flex items-center justify-between">
                              <span>{r.name}</span>
                              {r.id === selectedRecipeId && (
                                <Check className="w-3.5 h-3.5 text-[var(--accent-green)]" />
                              )}
                            </div>
                            <div className="text-[11.5px] text-[var(--ink-tertiary)] truncate">
                              {r.prompt}
                            </div>
                          </button>
                        ))}
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>

                <motion.button
                  whileTap={{ scale: 0.96 }}
                  transition={springs.tactile}
                  onClick={() => void handleEnhance()}
                  disabled={enhanceBusy}
                  className="flex items-center gap-1.5 px-3 py-1 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[12.5px] font-medium hover:opacity-90 disabled:opacity-50 transition cursor-pointer"
                >
                  {enhanceBusy && <Loader2 className="w-3 h-3 animate-spin" />}
                  <span>{note.enhanced_notes ? "Mettre à jour" : "Synthétiser"}</span>
                </motion.button>
              </div>
            </div>

            {enhanceErr && (
              <div className="mb-4 px-3.5 py-2.5 rounded-xl bg-[var(--accent-danger)]/12 border border-[var(--accent-danger)]/25 text-[12.5px] text-[var(--accent-danger)]">
                {enhanceErr}
              </div>
            )}

            {/* Tab content — instant swap with subtle micro-glide */}
            {tab === "notes" && (
              <motion.div
                key="tab-notes"
                initial={{ opacity: 0, y: 3 }}
                animate={{ opacity: 1, y: 0 }}
                transition={springs.page}
              >
                  <MarkdownEditor
                    key={note.id}
                    value={draftNotes}
                    onChange={scheduleNotesSave}
                  />
                </motion.div>
              )}

              {tab === "enhanced" && (
                <motion.div
                  key="tab-enhanced"
                  initial={{ opacity: 0, y: 3 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={springs.page}
                >
                  {note.enhanced_notes ? (
                    <MarkdownView
                      markdown={note.enhanced_notes}
                      onToggleCheckbox={handleToggleEnhancedCheckbox}
                      onJumpTimestamp={handleJumpTimestamp}
                    />
                  ) : (
                    <div className="py-12 text-center space-y-3">
                      <p className="text-[14px] text-[var(--ink-secondary)]">
                        Aucune synthèse générée pour l'instant.
                      </p>
                      <button
                        onClick={() => void handleEnhance()}
                        disabled={enhanceBusy}
                        className="px-4 py-2 rounded-full bg-[var(--bg-card)] border border-[var(--border)] text-[13px] text-[var(--ink)] hover:border-[var(--border-strong)] transition cursor-pointer"
                      >
                        Générer la synthèse avec {currentRecipe?.name ?? "Auto"}
                      </button>
                    </div>
                  )}
                </motion.div>
              )}

              {tab === "transcript" && (
                <motion.div
                  key="tab-transcript"
                  initial={{ opacity: 0, y: 3 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={springs.page}
                  className="space-y-3 select-text"
                >
                  {transcriptSegments.length > 0 ? (
                    transcriptSegments.map((seg, i) => (
                      <div
                        key={i}
                        className="flex gap-3.5 py-2 border-b border-[var(--border)]/60"
                      >
                        <span className="font-mono-num text-[11.5px] text-[var(--ink-tertiary)] pt-0.5 shrink-0 w-12">
                          {formatDuration(seg.start)}
                        </span>
                        <div className="min-w-0 flex-1">
                          {seg.speaker && (
                            <div className="text-[12px] font-medium text-[var(--accent-cal)] mb-0.5">
                              {note.names?.[seg.speaker] || seg.speaker}
                            </div>
                          )}
                          <p className="text-[14px] leading-relaxed text-[var(--ink)]">
                            {seg.text}
                          </p>
                        </div>
                      </div>
                    ))
                  ) : (
                    <p className="py-12 text-center text-[13.5px] text-[var(--ink-tertiary)]">
                      {isRecording
                        ? "Écoute en cours… la transcription s'affiche dès les premières phrases."
                        : "Lancez l'écoute en bas à droite pour transcrire cette réunion en local."}
                    </p>
                  )}
                </motion.div>
              )}
          </div>
        </div>

        {/* Spring-bloom inline Note Chat panel */}
        <AnimatePresence>
          {chatOpen && (
            <motion.div
              initial={{ opacity: 0, y: 18, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 12, scale: 0.98 }}
              transition={springs.modal}
              className="absolute inset-x-0 bottom-[84px] mx-auto w-[92%] max-w-[620px] max-h-[340px] rounded-2xl bg-[var(--bg-floating)] border border-[var(--border-strong)] flex flex-col overflow-hidden z-20"
              style={{ boxShadow: "var(--shadow-float)" }}
            >
              <div className="flex items-center justify-between px-4 py-2.5 border-b border-[var(--border)]">
                <span className="text-[12.5px] font-medium text-[var(--ink-secondary)]">
                  Discussion sur cette note
                </span>
                <button
                  onClick={() => setChatOpen(false)}
                  className="p-1 rounded-md text-[var(--ink-tertiary)] hover:text-[var(--ink)] cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="flex-1 overflow-y-auto p-4 space-y-3">
                {noteMessages.length === 0 && (
                  <p className="text-[12.5px] text-[var(--ink-tertiary)]">
                    Posez une question sur les décisions, actions ou citations de cet échange.
                  </p>
                )}
                {noteMessages.map((msg) => (
                  <div
                    key={msg.id}
                    className={`text-[13.5px] leading-relaxed ${
                      msg.role === "user"
                        ? "ml-auto max-w-[82%] px-3.5 py-2 rounded-2xl bg-[var(--bg-active)] text-[var(--ink)]"
                        : "text-[var(--ink)]"
                    }`}
                  >
                    {msg.role === "assistant" ? (
                      <MarkdownView
                        markdown={msg.content}
                        onJumpTimestamp={handleJumpTimestamp}
                      />
                    ) : (
                      msg.content
                    )}
                  </div>
                ))}
                {chatBusy && (
                  <div className="flex items-center gap-2 text-[12.5px] text-[var(--ink-tertiary)]">
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    <span>Réflexion en cours…</span>
                  </div>
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Tactile 50px Floating Bottom Bar */}
        <div className="pointer-events-none absolute inset-x-0 bottom-0 pb-5 px-8 flex justify-center bg-gradient-to-t from-[var(--bg-canvas)] via-[var(--bg-canvas)]/85 to-transparent pt-8">
          <motion.div
            animate={{ y: barFocused ? -2 : 0, scale: barFocused ? 1.006 : 1 }}
            transition={springs.snappy}
            className={`pointer-events-auto w-full max-w-[640px] h-[50px] rounded-full bg-[var(--bg-floating)]/95 backdrop-blur-md border flex items-center gap-2 pl-4 pr-2 transition-colors ${
              barFocused ? "border-[var(--border-strong)]" : "border-[var(--border)]"
            }`}
            style={{ boxShadow: "var(--shadow-float)" }}
          >
            <input
              value={chatInput}
              onFocus={() => setBarFocused(true)}
              onBlur={() => setBarFocused(false)}
              onChange={(e) => setChatInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleAskNote();
              }}
              placeholder="Demander à cette note…"
              className="flex-1 bg-transparent text-[13.5px] text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none min-w-0"
            />

            {chatInput.trim() ? (
              <motion.button
                whileTap={{ scale: 0.92 }}
                onClick={() => void handleAskNote()}
                className="w-8 h-8 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] flex items-center justify-center cursor-pointer"
              >
                <ArrowUp className="w-4 h-4" />
              </motion.button>
            ) : (
              <button
                onClick={() =>
                  void handleAskNote("Rédige un court email de suivi clair avec les prochaines étapes.")
                }
                className="px-2.5 py-1.5 rounded-full text-[12px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer shrink-0"
              >
                Email de suivi
              </button>
            )}

            {/* Live Record / Stop button */}
            <motion.button
              whileTap={{ scale: 0.95 }}
              transition={springs.tactile}
              onClick={() => void handleToggleRecording()}
              className={`h-9 px-3.5 rounded-full flex items-center gap-2 text-[13px] font-medium transition cursor-pointer shrink-0 ${
                isRecording
                  ? "bg-[var(--accent-danger)] text-white"
                  : "bg-[var(--ink)] text-[var(--bg-canvas)] hover:opacity-90"
              }`}
            >
              {isRecording ? (
                <>
                  <Square className="w-3 h-3 fill-current" />
                  <span className="font-mono-num">
                    {formatDuration(state.meetings.elapsed)}
                  </span>
                  {/* Subtle live audio bar */}
                  <span className="flex items-end gap-[2px] h-3">
                    {[0.55, 1, 0.7].map((mult, idx) => (
                      <span
                        key={idx}
                        className="w-[2px] rounded-full bg-white/90 transition-all duration-75"
                        style={{
                          height: `${Math.max(3, Math.min(12, level * 14 * mult))}px`,
                        }}
                      />
                    ))}
                  </span>
                </>
              ) : (
                <>
                  <span className="w-2 h-2 rounded-full bg-[var(--accent-green)]" />
                  <Mic className="w-3.5 h-3.5" />
                  <span>Écouter</span>
                </>
              )}
            </motion.button>
          </motion.div>
        </div>
      </div>

      {/* Slide-over Live Transcript Drawer */}
      <AnimatePresence>
        {drawerOpen && (
          <motion.aside
            initial={{ width: 0, opacity: 0 }}
            animate={{ width: 320, opacity: 1 }}
            exit={{ width: 0, opacity: 0 }}
            transition={springs.gentle}
            className="h-full border-l border-[var(--border)] bg-[var(--bg-sidebar)] flex flex-col overflow-hidden shrink-0"
          >
            <div className="h-12 px-4 flex items-center justify-between border-b border-[var(--border)] shrink-0">
              <div className="flex items-center gap-2">
                {isRecording && (
                  <span className="w-2 h-2 rounded-full bg-[var(--accent-danger)] animate-pulse" />
                )}
                <span className="text-[13px] font-medium text-[var(--ink)]">
                  Transcription
                </span>
              </div>
              <button
                onClick={() => setDrawerOpen(false)}
                className="p-1 rounded-md text-[var(--ink-tertiary)] hover:text-[var(--ink)] cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-4 space-y-3 select-text">
              {transcriptSegments.length > 0 ? (
                transcriptSegments.map((seg, i) => {
                  const highlighted =
                    highlightSec !== null &&
                    Math.abs(seg.start - highlightSec) < 8;
                  return (
                    <div
                      key={i}
                      className={`p-2.5 rounded-xl transition-colors ${
                        highlighted
                          ? "bg-[var(--accent-cal)]/15 border border-[var(--accent-cal)]/35"
                          : "bg-[var(--bg-card)]/45"
                      }`}
                    >
                      <div className="flex items-center justify-between text-[11px] text-[var(--ink-tertiary)] mb-1">
                        <span className="font-medium text-[var(--accent-cal)]">
                          {note.names?.[seg.speaker] || seg.speaker || "Voix"}
                        </span>
                        <span className="font-mono-num">
                          {formatDuration(seg.start)}
                        </span>
                      </div>
                      <p className="text-[13px] leading-relaxed text-[var(--ink)]">
                        {seg.text}
                      </p>
                    </div>
                  );
                })
              ) : (
                <p className="text-[12.5px] text-[var(--ink-tertiary)] leading-relaxed">
                  {isRecording
                    ? "En attente de parole…"
                    : "La transcription mot-à-mot Cohere Transcribe 2 apparaîtra ici en temps réel."}
                </p>
              )}
            </div>
          </motion.aside>
        )}
      </AnimatePresence>
    </div>
  );
}
