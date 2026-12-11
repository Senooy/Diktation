import { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import { ArrowUp, Loader2, Trash2 } from "lucide-react";
import type { AppState, ChatTurn } from "../lib/types";
import { askGlobalChat, epochToDate } from "../lib/bridge";
import { springs } from "../lib/motion";
import { MarkdownView } from "../components/MarkdownView";

interface ChatViewProps {
  state: AppState;
  initialPrompt?: string | null;
  onConsumeInitialPrompt?: () => void;
}

const SUGGESTIONS = [
  "Quelles sont les dernières actions à mener cette semaine ?",
  "Résume mes 3 dernières réunions en 5 puces",
  "Quelles décisions clés ont été prises récemment ?",
];

export function ChatView({
  state,
  initialPrompt,
  onConsumeInitialPrompt,
}: ChatViewProps) {
  const [messages, setMessages] = useState<ChatTurn[]>([]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const endRef = useRef<HTMLDivElement>(null);

  const buildContext = () => {
    const recent = state.meetings.items.slice(0, 12);
    return recent
      .map((n) => {
        const body = n.enhanced_notes || n.notes || n.turns.map((t) => t.text).join(" ") || "";
        return `### ${n.title || "Note"} (${epochToDate(n.at).toLocaleDateString("fr-FR")})\n${body.slice(0, 1600)}`;
      })
      .join("\n\n---\n\n");
  };

  const send = async (text?: string) => {
    const q = (text ?? input).trim();
    if (!q || busy) return;
    setInput("");
    setError(null);
    const nextHistory: ChatTurn[] = [...messages, { role: "user", content: q }];
    setMessages(nextHistory);
    setBusy(true);
    try {
      const answer = await askGlobalChat({
        context: buildContext() || "Aucune note enregistrée pour l'instant.",
        history: messages,
        question: q,
      });
      setMessages([...nextHistory, { role: "assistant", content: answer }]);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (initialPrompt) {
      void send(initialPrompt);
      onConsumeInitialPrompt?.();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialPrompt]);

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages, busy]);

  return (
    <div className="relative h-full flex flex-col">
      <div className="h-12 px-8 flex items-center justify-between border-b border-[var(--border)] shrink-0">
        <span className="text-[13.5px] font-medium text-[var(--ink)]">
          Discussion sur vos notes
        </span>
        {messages.length > 0 && (
          <button
            onClick={() => setMessages([])}
            className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-[12px] text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
            <span>Effacer</span>
          </button>
        )}
      </div>

      <div className="flex-1 overflow-y-auto px-10 pt-8 pb-32">
        <div className="max-w-[680px] mx-auto space-y-5">
          {messages.length === 0 ? (
            <div className="pt-12 space-y-6">
              <div>
                <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)]">
                  Interrogez toute votre mémoire locale
                </h1>
                <p className="text-[13.5px] text-[var(--ink-secondary)] mt-1.5">
                  Posez une question à travers vos {state.meetings.items.length} notes et transcriptions.
                </p>
              </div>
              <div className="flex flex-wrap gap-2">
                {SUGGESTIONS.map((s) => (
                  <motion.button
                    key={s}
                    whileTap={{ scale: 0.97 }}
                    transition={springs.tactile}
                    onClick={() => void send(s)}
                    className="px-3.5 py-2 rounded-xl bg-[var(--bg-card)] border border-[var(--border)] text-[13px] text-[var(--ink-secondary)] hover:text-[var(--ink)] hover:border-[var(--border-strong)] transition cursor-pointer text-left"
                  >
                    {s}
                  </motion.button>
                ))}
              </div>
            </div>
          ) : (
            messages.map((m, i) => (
              <motion.div
                key={i}
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                transition={springs.gentle}
                className={
                  m.role === "user"
                    ? "ml-auto max-w-[82%] px-4 py-2.5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] text-[14px] text-[var(--ink)]"
                    : "text-[14.5px]"
                }
              >
                {m.role === "assistant" ? (
                  <MarkdownView markdown={m.content} />
                ) : (
                  m.content
                )}
              </motion.div>
            ))
          )}

          {busy && (
            <div className="flex items-center gap-2 text-[13px] text-[var(--ink-tertiary)]">
              <Loader2 className="w-4 h-4 animate-spin" />
              <span>Analyse de vos notes…</span>
            </div>
          )}

          {error && (
            <div className="px-3.5 py-2.5 rounded-xl bg-[var(--accent-danger)]/12 border border-[var(--accent-danger)]/25 text-[12.5px] text-[var(--accent-danger)]">
              {error}
            </div>
          )}
          <div ref={endRef} />
        </div>
      </div>

      <div className="pointer-events-none absolute inset-x-0 bottom-0 pb-6 px-8 flex justify-center bg-gradient-to-t from-[var(--bg-canvas)] via-[var(--bg-canvas)]/85 to-transparent pt-8">
        <div
          className="pointer-events-auto w-full max-w-[620px] h-[50px] rounded-full bg-[var(--bg-floating)]/95 backdrop-blur-md border border-[var(--border)] flex items-center gap-2 pl-5 pr-2"
          style={{ boxShadow: "var(--shadow-float)" }}
        >
          <input
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void send();
            }}
            placeholder="Poser une question sur vos réunions…"
            className="flex-1 bg-transparent text-[13.5px] text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none"
          />
          <motion.button
            whileTap={{ scale: 0.92 }}
            onClick={() => void send()}
            disabled={!input.trim() || busy}
            className="w-8 h-8 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] flex items-center justify-center disabled:opacity-25 cursor-pointer"
          >
            <ArrowUp className="w-4 h-4" />
          </motion.button>
        </div>
      </div>
    </div>
  );
}
