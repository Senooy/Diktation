import { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  Check,
  Copy,
  Download,
  Mic,
  Plus,
  RotateCcw,
  Trash2,
  X,
} from "lucide-react";
import type { AppState, DownloadProgress } from "../lib/types";
import {
  cancelModelDownload,
  formatBytes,
  formatDuration,
  getDownloadProgress,
  sendCommand,
  startModelDownload,
  triggerDictationToggle,
  updatePrefs,
} from "../lib/bridge";
import { DEFAULT_SHORTCUTS, formatShortcut } from "../lib/shortcuts";
import { springs } from "../lib/motion";

interface DictationHubViewProps {
  state: AppState;
}

type DictTab = "history" | "vocabulary" | "styles" | "models";

export function DictationHubView({ state }: DictationHubViewProps) {
  const [tab, setTab] = useState<DictTab>("history");
  const [search, setSearch] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [newWord, setNewWord] = useState("");
  const [newTrigger, setNewTrigger] = useState("");
  const [newExpansion, setNewExpansion] = useState("");
  const [dl, setDl] = useState<DownloadProgress | null>(null);

  useEffect(() => {
    const id = window.setInterval(async () => {
      try {
        const p = await getDownloadProgress();
        setDl(p.active || p.error ? p : null);
      } catch {
        // ignore
      }
    }, 300);
    return () => window.clearInterval(id);
  }, []);

  const filteredHistory = state.history.filter(
    (h) =>
      !search.trim() ||
      h.text.toLowerCase().includes(search.toLowerCase()) ||
      h.app.toLowerCase().includes(search.toLowerCase())
  );

  const tabs: { id: DictTab; label: string }[] = [
    { id: "history", label: "Historique" },
    { id: "vocabulary", label: "Dictionnaire & Extraits" },
    { id: "styles", label: "Styles" },
    { id: "models", label: "Modèles Cohere 2" },
  ];

  const handleCopy = async (id: number, text: string) => {
    await navigator.clipboard.writeText(text);
    setCopiedId(id);
    window.setTimeout(() => setCopiedId(null), 1400);
  };

  return (
    <div className="h-full overflow-y-auto px-10 pt-9 pb-16">
      <div className="max-w-[780px] mx-auto space-y-6">
        {/* Header + instant dictate button */}
        <div className="flex items-end justify-between gap-4">
          <div>
            <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)]">
              Dictée vocale
            </h1>
            <p className="text-[13px] text-[var(--ink-tertiary)] mt-1">
              {state.stats.count} dictées · {state.stats.words.toLocaleString("fr-FR")} mots ·{" "}
              {formatDuration(state.stats.seconds)} · Raccourci{" "}
              <span className="font-mono-num text-[var(--ink-secondary)]">
                {state.platform === "macos"
                  ? state.chord_label
                  : formatShortcut(
                      state.prefs.shortcuts?.dictate_global ??
                        DEFAULT_SHORTCUTS.dictate_global,
                      false
                    )}
              </span>
            </p>
          </div>
          <motion.button
            whileTap={{ scale: 0.96 }}
            transition={springs.tactile}
            onClick={() => void triggerDictationToggle()}
            className="flex items-center gap-2 px-4 py-2 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[13px] font-medium hover:opacity-90 transition cursor-pointer"
          >
            <Mic className="w-3.5 h-3.5" />
            <span>Dicter maintenant</span>
          </motion.button>
        </div>

        {/* Gliding segment tabs */}
        <div className="inline-flex items-center p-1 rounded-xl bg-[var(--bg-sidebar)] border border-[var(--border)]">
          {tabs.map((t) => {
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                onClick={() => setTab(t.id)}
                className={`relative px-3.5 py-1.5 rounded-lg text-[13px] font-medium transition-colors cursor-pointer ${
                  active ? "text-[var(--ink)]" : "text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="dictation-tab-pill"
                    transition={springs.snappy}
                    className="absolute inset-0 rounded-lg bg-[var(--bg-card)] border border-[var(--border)]"
                  />
                )}
                <span className="relative z-10">{t.label}</span>
              </button>
            );
          })}
        </div>

        {tab === "history" && (
          <motion.div
            key="dict-history"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="space-y-3"
          >
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Filtrer vos dictées…"
                className="w-full px-3.5 py-2 rounded-xl bg-[var(--bg-card)] border border-[var(--border)] text-[13.5px] text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none focus:border-[var(--border-strong)]"
              />
              {filteredHistory.length === 0 ? (
                <p className="py-12 text-center text-[13.5px] text-[var(--ink-tertiary)]">
                  Aucune dictée enregistrée pour l'instant.
                </p>
              ) : (
                <div className="space-y-2">
                  {filteredHistory.map((h) => (
                    <div
                      key={h.id}
                      className="p-4 rounded-2xl bg-[var(--bg-card)]/75 border border-[var(--border)] space-y-2 group"
                    >
                      <p className="text-[14px] leading-relaxed text-[var(--ink)] select-text">
                        {h.text}
                      </p>
                      <div className="flex items-center justify-between text-[11.5px] text-[var(--ink-tertiary)]">
                        <div className="flex items-center gap-2 font-mono-num">
                          <span>{h.app || "Système"}</span>
                          <span>·</span>
                          <span>{h.seconds.toFixed(1)} s</span>
                          <span>·</span>
                          <span>{h.millis} ms</span>
                        </div>
                        <div className="flex items-center gap-1 opacity-70 group-hover:opacity-100 transition-opacity">
                          <button
                            onClick={() => void handleCopy(h.id, h.text)}
                            className="p-1.5 rounded-lg hover:bg-[var(--bg-active)] text-[var(--ink-secondary)] hover:text-[var(--ink)] cursor-pointer"
                            title="Copier"
                          >
                            {copiedId === h.id ? (
                              <Check className="w-3.5 h-3.5 text-[var(--accent-green)]" />
                            ) : (
                              <Copy className="w-3.5 h-3.5" />
                            )}
                          </button>
                          {h.has_audio && (
                            <button
                              onClick={() =>
                                void sendCommand({ cmd: "retranscribe", id: h.id })
                              }
                              className="p-1.5 rounded-lg hover:bg-[var(--bg-active)] text-[var(--ink-secondary)] hover:text-[var(--ink)] cursor-pointer"
                              title="Re-transcrire"
                            >
                              <RotateCcw className="w-3.5 h-3.5" />
                            </button>
                          )}
                          <button
                            onClick={() =>
                              void sendCommand({ cmd: "delete", id: h.id })
                            }
                            className="p-1.5 rounded-lg hover:bg-[var(--bg-active)] text-[var(--ink-secondary)] hover:text-[var(--accent-danger)] cursor-pointer"
                            title="Supprimer"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </motion.div>
          )}

          {tab === "vocabulary" && (
            <motion.div
              key="dict-vocab"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="space-y-6"
            >
              {/* Dictionary */}
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-3">
                <div className="text-[14px] font-medium text-[var(--ink)]">
                  Dictionnaire personnel
                </div>
                <div className="flex gap-2">
                  <input
                    value={newWord}
                    onChange={(e) => setNewWord(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && newWord.trim()) {
                        void updatePrefs(state.prefs, {
                          dictionary: [...state.prefs.dictionary, newWord.trim()],
                        });
                        setNewWord("");
                      }
                    }}
                    placeholder="Nom propre, terme technique…"
                    className="flex-1 px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                  />
                  <button
                    onClick={() => {
                      if (!newWord.trim()) return;
                      void updatePrefs(state.prefs, {
                        dictionary: [...state.prefs.dictionary, newWord.trim()],
                      });
                      setNewWord("");
                    }}
                    className="px-3 py-1.5 rounded-lg bg-[var(--ink)] text-[var(--bg-canvas)] text-[12.5px] font-medium cursor-pointer"
                  >
                    Ajouter
                  </button>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {state.prefs.dictionary.map((w, idx) => (
                    <span
                      key={`${w}-${idx}`}
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-[var(--bg-active)] text-[12.5px] text-[var(--ink)]"
                    >
                      {w}
                      <button
                        onClick={() =>
                          void updatePrefs(state.prefs, {
                            dictionary: state.prefs.dictionary.filter((_, i) => i !== idx),
                          })
                        }
                        className="text-[var(--ink-tertiary)] hover:text-[var(--ink)] cursor-pointer"
                      >
                        <X className="w-3 h-3" />
                      </button>
                    </span>
                  ))}
                </div>
              </div>

              {/* Snippets */}
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-3">
                <div className="text-[14px] font-medium text-[var(--ink)]">
                  Extraits vocaux
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-[180px_1fr_auto] gap-2">
                  <input
                    value={newTrigger}
                    onChange={(e) => setNewTrigger(e.target.value)}
                    placeholder="Déclencheur (ex. mon email)"
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                  />
                  <input
                    value={newExpansion}
                    onChange={(e) => setNewExpansion(e.target.value)}
                    placeholder="Texte inséré automatiquement"
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                  />
                  <button
                    onClick={() => {
                      if (!newTrigger.trim() || !newExpansion.trim()) return;
                      void updatePrefs(state.prefs, {
                        snippets: [
                          ...state.prefs.snippets,
                          { trigger: newTrigger.trim(), text: newExpansion.trim() },
                        ],
                      });
                      setNewTrigger("");
                      setNewExpansion("");
                    }}
                    className="px-3 py-1.5 rounded-lg bg-[var(--ink)] text-[var(--bg-canvas)] text-[12.5px] font-medium flex items-center gap-1 cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    <span>Ajouter</span>
                  </button>
                </div>
                <div className="divide-y divide-[var(--border)]">
                  {state.prefs.snippets.map((s, idx) => (
                    <div
                      key={idx}
                      className="py-2 flex items-center justify-between gap-3 text-[13px]"
                    >
                      <div className="min-w-0">
                        <span className="font-medium text-[var(--ink)]">
                          {s.trigger}
                        </span>
                        <span className="mx-2 text-[var(--ink-tertiary)]">→</span>
                        <span className="text-[var(--ink-secondary)]">{s.text}</span>
                      </div>
                      <button
                        onClick={() =>
                          void updatePrefs(state.prefs, {
                            snippets: state.prefs.snippets.filter((_, i) => i !== idx),
                          })
                        }
                        className="p-1 text-[var(--ink-tertiary)] hover:text-[var(--accent-danger)] cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            </motion.div>
          )}

          {tab === "styles" && (
            <motion.div
              key="dict-styles"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="space-y-3"
            >
              {state.categories.map((cat) => (
                <div
                  key={cat.id}
                  className="p-4 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] flex items-center justify-between gap-4"
                >
                  <div>
                    <div className="text-[14px] font-medium text-[var(--ink)]">
                      {cat.label}
                    </div>
                    <div className="text-[12px] text-[var(--ink-tertiary)]">
                      {cat.examples}
                    </div>
                  </div>
                  <select
                    value={cat.tone}
                    onChange={(e) =>
                      void updatePrefs(state.prefs, {
                        tones: { ...state.prefs.tones, [cat.id]: e.target.value },
                      })
                    }
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none cursor-pointer"
                  >
                    {state.tones.map((t) => (
                      <option key={t.id} value={t.id}>
                        {t.label}
                      </option>
                    ))}
                  </select>
                </div>
              ))}
            </motion.div>
          )}

          {tab === "models" && (
            <motion.div
              key="dict-models"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="space-y-3"
            >
              <div className="text-[12.5px] text-[var(--ink-secondary)]">
                Moteur actif :{" "}
                <span className="font-medium text-[var(--ink)]">
                  {state.asr_backend === "mlx"
                    ? "Apple MLX FP16 (GPU Apple Silicon)"
                    : "ONNX Runtime (GPU CUDA / DirectML / CPU)"}
                </span>
              </div>

              {state.catalog.map((m) => {
                const isSelected = state.prefs.model === m.file;
                const isDownloading = dl?.active && dl.model_id === m.file;
                return (
                  <div
                    key={m.file}
                    className={`p-4 rounded-2xl border transition-colors ${
                      isSelected
                        ? "bg-[var(--bg-card)] border-[var(--border-strong)]"
                        : "bg-[var(--bg-card)]/60 border-[var(--border)]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-4">
                      <div>
                        <div className="flex items-center gap-2">
                          <span className="text-[14.5px] font-medium text-[var(--ink)]">
                            {m.title}
                          </span>
                          {m.recommended && (
                            <span className="text-[11px] px-2 py-0.5 rounded-full bg-[var(--accent-green)]/15 text-[var(--accent-green)]">
                              Recommandé
                            </span>
                          )}
                        </div>
                        <div className="text-[12.5px] text-[var(--ink-tertiary)] mt-0.5">
                          {m.subtitle} · {formatBytes(m.bytes)}
                        </div>
                      </div>

                      {m.installed ? (
                        <button
                          onClick={() =>
                            void updatePrefs(state.prefs, { model: m.file })
                          }
                          className={`px-3.5 py-1.5 rounded-full text-[12.5px] font-medium cursor-pointer ${
                            isSelected
                              ? "bg-[var(--accent-green)]/15 text-[var(--accent-green)]"
                              : "bg-[var(--bg-active)] text-[var(--ink)] hover:brightness-110"
                          }`}
                        >
                          {isSelected ? "Actif" : "Utiliser"}
                        </button>
                      ) : isDownloading ? (
                        <button
                          onClick={() => void cancelModelDownload()}
                          className="px-3 py-1.5 rounded-full text-[12px] bg-[var(--bg-active)] text-[var(--ink-secondary)] hover:text-[var(--ink)] cursor-pointer"
                        >
                          Annuler
                        </button>
                      ) : (
                        <motion.button
                          whileTap={{ scale: 0.95 }}
                          onClick={() => void startModelDownload(m.file)}
                          className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[12.5px] font-medium cursor-pointer"
                        >
                          <Download className="w-3.5 h-3.5" />
                          <span>Télécharger</span>
                        </motion.button>
                      )}
                    </div>

                    {isDownloading && dl && (
                      <div className="mt-3 space-y-1.5">
                        <div className="flex justify-between text-[11.5px] text-[var(--ink-secondary)]">
                          <span>{dl.stage}</span>
                          <span className="font-mono-num">
                            {Math.round(dl.progress * 100)} %
                          </span>
                        </div>
                        <div className="h-1.5 rounded-full bg-[var(--bg-canvas)] overflow-hidden">
                          <div
                            className="h-full bg-[var(--accent-green)] transition-all duration-150"
                            style={{ width: `${Math.round(dl.progress * 100)}%` }}
                          />
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}

              {dl?.error && (
                <div className="px-3.5 py-2.5 rounded-xl bg-[var(--accent-danger)]/12 border border-[var(--accent-danger)]/25 text-[12.5px] text-[var(--accent-danger)]">
                  {dl.error}
                </div>
              )}
            </motion.div>
          )}
      </div>
    </div>
  );
}
