import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { Check, Copy, KeyRound, RefreshCw, RotateCcw } from "lucide-react";
import type { AppState, ProviderStatus } from "../lib/types";
import {
  listAiProviders,
  saveApiKey,
  sendCommand,
  updateGlobalShortcut,
  updatePrefs,
} from "../lib/bridge";
import {
  DEFAULT_SHORTCUTS,
  type ShortcutsConfig,
  toHyprlandBind,
} from "../lib/shortcuts";
import { ShortcutRecorder } from "../components/ShortcutRecorder";
import { springs } from "../lib/motion";

interface SettingsViewProps {
  state: AppState;
  initialTab?: string;
  onRefreshCalendar: () => void;
}

type SettingsTab = "general" | "audio" | "ai" | "calendar" | "shortcuts";

export function SettingsView({
  state,
  initialTab,
  onRefreshCalendar,
}: SettingsViewProps) {
  const [tab, setTab] = useState<SettingsTab>(
    (initialTab as SettingsTab) || "general"
  );
  const [providers, setProviders] = useState<ProviderStatus[]>([]);
  const [anthropicKey, setAnthropicKey] = useState("");
  const [openaiKey, setOpenaiKey] = useState("");
  const [keySaved, setKeySaved] = useState<string | null>(null);
  const [icsDraft, setIcsDraft] = useState(state.prefs.google_calendar_ics);
  const [endpointDraft, setEndpointDraft] = useState(state.prefs.ai_endpoint);
  const [modelDraft, setModelDraft] = useState(state.prefs.ai_model);
  const [shortcutErr, setShortcutErr] = useState<string | null>(null);
  const [hyprCopied, setHyprCopied] = useState(false);

  const isMac = state.platform === "macos";
  const shortcuts: ShortcutsConfig = {
    ...DEFAULT_SHORTCUTS,
    ...(state.prefs.shortcuts ?? {}),
  };

  const setShortcut = async (key: keyof ShortcutsConfig, next: string) => {
    setShortcutErr(null);
    const updated: ShortcutsConfig = { ...shortcuts, [key]: next };
    if (key === "dictate_global") {
      try {
        await updateGlobalShortcut(next);
      } catch (e) {
        setShortcutErr(String(e));
      }
    }
    await updatePrefs(state.prefs, { shortcuts: updated });
  };

  const resetShortcuts = async () => {
    setShortcutErr(null);
    if (!isMac) {
      try {
        await updateGlobalShortcut(DEFAULT_SHORTCUTS.dictate_global);
      } catch (e) {
        setShortcutErr(String(e));
      }
    }
    await updatePrefs(state.prefs, { shortcuts: { ...DEFAULT_SHORTCUTS } });
  };

  const loadProviders = async () => {
    try {
      setProviders(await listAiProviders());
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    if (initialTab) setTab(initialTab as SettingsTab);
  }, [initialTab]);

  useEffect(() => {
    void loadProviders();
  }, [state.prefs.ai_provider, state.prefs.ai_endpoint]);

  // Rafraîchit automatiquement la liste des microphones à l'ouverture des Réglages / onglet Audio
  useEffect(() => {
    if (tab === "audio") {
      void sendCommand({ cmd: "list_mics" });
    }
  }, [tab]);

  useEffect(() => {
    void sendCommand({ cmd: "list_mics" });
  }, []);

  const setPref = (key: keyof AppState["prefs"], value: unknown) => {
    void updatePrefs(state.prefs, { [key]: value } as Partial<AppState["prefs"]>);
  };

  const handleSaveKey = async (provider: string, value: string) => {
    await saveApiKey(provider, value);
    setKeySaved(provider);
    if (provider === "anthropic_api") setAnthropicKey("");
    if (provider === "openai_api") setOpenaiKey("");
    await loadProviders();
    window.setTimeout(() => setKeySaved(null), 1800);
  };

  const tabs: { id: SettingsTab; label: string }[] = [
    { id: "general", label: "Général" },
    { id: "audio", label: "Audio" },
    { id: "ai", label: "Moteur IA" },
    { id: "calendar", label: "Calendrier" },
    { id: "shortcuts", label: "Raccourcis" },
  ];

  return (
    <div className="h-full overflow-y-auto px-10 pt-9 pb-16">
      <div className="max-w-[740px] mx-auto space-y-6">
        <div>
          <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)]">
            Réglages
          </h1>
          <p className="text-[13px] text-[var(--ink-tertiary)] mt-1">
            Plateforme :{" "}
            <span className="capitalize text-[var(--ink-secondary)]">
              {state.platform}
            </span>{" "}
            · Backend ASR :{" "}
            <span className="uppercase text-[var(--ink-secondary)]">
              {state.asr_backend}
            </span>
          </p>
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
                  active
                    ? "text-[var(--ink)]"
                    : "text-[var(--ink-tertiary)] hover:text-[var(--ink-secondary)]"
                }`}
              >
                {active && (
                  <motion.span
                    layoutId="settings-tab-pill"
                    transition={springs.snappy}
                    className="absolute inset-0 rounded-lg bg-[var(--bg-card)] border border-[var(--border)]"
                  />
                )}
                <span className="relative z-10">{t.label}</span>
              </button>
            );
          })}
        </div>

        {tab === "general" && (
          <motion.div
            key="set-general"
            initial={{ opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            transition={springs.page}
            className="space-y-4"
          >
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-4">
                <Row
                  title="Apparence"
                  desc="Palette sombre chaude par défaut ou mode clair"
                >
                  <select
                    value={state.prefs.theme}
                    onChange={(e) => setPref("theme", e.target.value)}
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none cursor-pointer"
                  >
                    <option value="dark">Sombre</option>
                    <option value="light">Clair</option>
                    <option value="system">Système</option>
                  </select>
                </Row>

                <Row
                  title="Langue de transcription"
                  desc="Cohere Transcribe 2 prend en charge 14 langues et la détection auto"
                >
                  <select
                    value={state.prefs.language}
                    onChange={(e) => setPref("language", e.target.value)}
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none cursor-pointer"
                  >
                    {state.languages.map((l) => (
                      <option key={l.code} value={l.code}>
                        {l.label}
                      </option>
                    ))}
                  </select>
                </Row>

                <ToggleRow
                  title="Supprimer les hésitations"
                  desc="Retire automatiquement « euh », « heu », « hum »"
                  checked={state.prefs.remove_fillers}
                  onChange={(v) => setPref("remove_fillers", v)}
                />

                <ToggleRow
                  title="Commandes vocales de ponctuation"
                  desc="« à la ligne », « nouveau paragraphe »"
                  checked={state.prefs.voice_commands}
                  onChange={(v) => setPref("voice_commands", v)}
                />

                <ToggleRow
                  title="Restaurer le presse-papiers après collage"
                  desc="Préserve votre texte copié avant la dictée"
                  checked={state.prefs.restore_clipboard}
                  onChange={(v) => setPref("restore_clipboard", v)}
                />

                <ToggleRow
                  title="Pastille discrète pendant une réunion"
                  desc="Affiche un petit indicateur flottant pendant l'enregistrement"
                  checked={state.prefs.show_nub}
                  onChange={(v) => setPref("show_nub", v)}
                />
              </div>
            </motion.div>
          )}

          {tab === "audio" && (
            <motion.div
              key="set-audio"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-4"
            >
              <Row
                title="Microphone"
                desc={`Défaut système : ${state.default_microphone || "Automatique"}`}
              >
                <div className="flex items-center gap-2">
                  <select
                    value={state.prefs.microphone}
                    onChange={(e) => setPref("microphone", e.target.value)}
                    className="px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none max-w-[220px]"
                  >
                    <option value="">Micro par défaut du système</option>
                    {state.microphones.map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                  <button
                    onClick={() => void sendCommand({ cmd: "list_mics" })}
                    className="p-2 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[var(--ink-secondary)] hover:text-[var(--ink)] cursor-pointer"
                    title="Rafraîchir les micros"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                  </button>
                </div>
              </Row>

              <ToggleRow
                title="Sons système"
                desc="Signal sonore discret au début et à la fin d'une dictée"
                checked={state.prefs.sounds}
                onChange={(v) => setPref("sounds", v)}
              />

              <ToggleRow
                title="Conserver l'audio des dictées"
                desc="Permet de re-transcrire plus tard avec un autre modèle"
                checked={state.prefs.keep_audio}
                onChange={(v) => setPref("keep_audio", v)}
              />
            </motion.div>
          )}

          {tab === "ai" && (
            <motion.div
              key="set-ai"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="space-y-4"
            >
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-3">
                <div className="flex items-center justify-between">
                  <div className="text-[14px] font-medium text-[var(--ink)]">
                    Fournisseur IA (Synthèse & Chat)
                  </div>
                  <button
                    onClick={() => void loadProviders()}
                    className="p-1.5 rounded-lg text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    title="Re-détecter les moteurs locaux"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                  </button>
                </div>

                <div className="space-y-1.5">
                  {providers.map((p) => {
                    const selected = state.prefs.ai_provider === p.id;
                    return (
                      <button
                        key={p.id}
                        onClick={() => setPref("ai_provider", p.id)}
                        className={`w-full flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-xl border text-left transition cursor-pointer ${
                          selected
                            ? "bg-[var(--bg-active)] border-[var(--border-strong)]"
                            : "bg-[var(--bg-canvas)]/40 border-[var(--border)] hover:border-[var(--border-strong)]"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span
                              className={`w-2 h-2 rounded-full ${
                                p.available
                                  ? "bg-[var(--accent-green)]"
                                  : "bg-[var(--ink-tertiary)]/50"
                              }`}
                            />
                            <span className="text-[13.5px] font-medium text-[var(--ink)]">
                              {p.label}
                            </span>
                          </div>
                          <div className="text-[12px] text-[var(--ink-tertiary)] mt-0.5 truncate">
                            {p.detail}
                          </div>
                        </div>
                        {selected && (
                          <Check className="w-4 h-4 text-[var(--accent-green)] shrink-0" />
                        )}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Optional model + Ollama endpoint */}
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-3">
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                  <div className="space-y-1">
                    <label className="text-[12px] text-[var(--ink-secondary)]">
                      Modèle personnalisé (optionnel)
                    </label>
                    <input
                      value={modelDraft}
                      onChange={(e) => setModelDraft(e.target.value)}
                      onBlur={() => setPref("ai_model", modelDraft)}
                      placeholder="ex. claude-sonnet-4-5, llama3.2"
                      className="w-full px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                    />
                  </div>
                  <div className="space-y-1">
                    <label className="text-[12px] text-[var(--ink-secondary)]">
                      Adresse Ollama
                    </label>
                    <input
                      value={endpointDraft}
                      onChange={(e) => setEndpointDraft(e.target.value)}
                      onBlur={() => setPref("ai_endpoint", endpointDraft)}
                      placeholder="http://127.0.0.1:11434"
                      className="w-full px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                    />
                  </div>
                </div>

                {/* Native OS Keyring API Keys */}
                <div className="pt-2 border-t border-[var(--border)] space-y-2.5">
                  <div className="flex items-center gap-1.5 text-[12.5px] text-[var(--ink-secondary)]">
                    <KeyRound className="w-3.5 h-3.5" />
                    <span>
                      Clés API (stockées dans le trousseau chiffré de votre OS)
                    </span>
                  </div>
                  <div className="flex gap-2">
                    <input
                      type="password"
                      value={anthropicKey}
                      onChange={(e) => setAnthropicKey(e.target.value)}
                      placeholder="Clé Anthropic API (sk-ant-…)"
                      className="flex-1 px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                    />
                    <button
                      onClick={() =>
                        void handleSaveKey("anthropic_api", anthropicKey)
                      }
                      className="px-3 py-1.5 rounded-lg bg-[var(--bg-active)] text-[12.5px] text-[var(--ink)] cursor-pointer"
                    >
                      {keySaved === "anthropic_api" ? "Enregistrée" : "Sauver"}
                    </button>
                  </div>
                  <div className="flex gap-2">
                    <input
                      type="password"
                      value={openaiKey}
                      onChange={(e) => setOpenaiKey(e.target.value)}
                      placeholder="Clé OpenAI API (sk-…)"
                      className="flex-1 px-3 py-1.5 rounded-lg bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
                    />
                    <button
                      onClick={() => void handleSaveKey("openai_api", openaiKey)}
                      className="px-3 py-1.5 rounded-lg bg-[var(--bg-active)] text-[12.5px] text-[var(--ink)] cursor-pointer"
                    >
                      {keySaved === "openai_api" ? "Enregistrée" : "Sauver"}
                    </button>
                  </div>
                </div>
              </div>
            </motion.div>
          )}

          {tab === "calendar" && (
            <motion.div
              key="set-calendar"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-4"
            >
              {state.platform === "macos" && (
                <ToggleRow
                  title="Apple Calendar (EventKit)"
                  desc="Synchronise localement vos calendriers macOS dans À venir"
                  checked={state.prefs.apple_calendar_enabled}
                  onChange={(v) => {
                    setPref("apple_calendar_enabled", v);
                    window.setTimeout(onRefreshCalendar, 250);
                  }}
                />
              )}

              <div className="space-y-2">
                <div className="text-[13.5px] font-medium text-[var(--ink)]">
                  Flux iCal secrets (.ics — Google Agenda, Outlook, Proton, Nextcloud)
                </div>
                <p className="text-[12px] text-[var(--ink-tertiary)]">
                  Collez une ou plusieurs adresses privées au format iCal (une URL par ligne). Fonctionne sur macOS, Windows et Linux sans compte tiers.
                </p>
                <textarea
                  value={icsDraft}
                  onChange={(e) => setIcsDraft(e.target.value)}
                  rows={3}
                  placeholder="https://calendar.google.com/calendar/ical/…/basic.ics"
                  className="w-full px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border)] text-[12.5px] font-mono-num text-[var(--ink)] outline-none resize-none"
                />
                <motion.button
                  whileTap={{ scale: 0.96 }}
                  onClick={() => {
                    setPref("google_calendar_ics", icsDraft);
                    window.setTimeout(onRefreshCalendar, 250);
                  }}
                  className="px-4 py-1.5 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[12.5px] font-medium cursor-pointer"
                >
                  Enregistrer et synchroniser
                </motion.button>
              </div>
            </motion.div>
          )}

          {tab === "shortcuts" && (
            <motion.div
              key="set-shortcuts"
              initial={{ opacity: 0, y: 3 }}
              animate={{ opacity: 1, y: 0 }}
              transition={springs.page}
              className="space-y-4"
            >
              {/* Global dictation shortcuts */}
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-4">
                <div className="text-[13px] font-medium text-[var(--ink-secondary)]">
                  Dictée globale (dans n'importe quelle application)
                </div>

                {isMac ? (
                  <>
                    <Row
                      title="Maintenir pour dicter / double appui mains libres"
                      desc="Cliquez puis maintenez la combinaison de modificateurs souhaitée (ex. fn, ⌥ droite)"
                    >
                      <motion.button
                        whileTap={{ scale: 0.96 }}
                        transition={springs.tactile}
                        onClick={() =>
                          void sendCommand({
                            cmd: "record_chord",
                            on: !state.recording_chord,
                          })
                        }
                        className={`px-3 py-1.5 rounded-lg font-mono-num text-[12.5px] border transition cursor-pointer ${
                          state.recording_chord
                            ? "bg-[var(--accent-cal)]/15 border-[var(--accent-cal)] text-[var(--accent-cal)]"
                            : "bg-[var(--bg-canvas)] border-[var(--border)] text-[var(--ink)] hover:border-[var(--border-strong)]"
                        }`}
                      >
                        {state.recording_chord
                          ? "Appuyez sur vos touches…"
                          : state.chord_label}
                      </motion.button>
                    </Row>

                    <Row
                      title="Mode commande (sur le texte sélectionné)"
                      desc="Maintenez puis dictez une instruction (ex. « traduis en anglais »)"
                    >
                      <motion.button
                        whileTap={{ scale: 0.96 }}
                        transition={springs.tactile}
                        onClick={() =>
                          void sendCommand({
                            cmd: "record_command",
                            on: !state.recording_command,
                          })
                        }
                        className={`px-3 py-1.5 rounded-lg font-mono-num text-[12.5px] border transition cursor-pointer ${
                          state.recording_command
                            ? "bg-[var(--accent-cal)]/15 border-[var(--accent-cal)] text-[var(--accent-cal)]"
                            : "bg-[var(--bg-canvas)] border-[var(--border)] text-[var(--ink)] hover:border-[var(--border-strong)]"
                        }`}
                      >
                        {state.recording_command
                          ? "Appuyez sur vos touches…"
                          : state.command_chord_label}
                      </motion.button>
                    </Row>
                  </>
                ) : (
                  <Row
                    title="Démarrer / arrêter la dictée globale"
                    desc="Cliquez pour enregistrer la combinaison système souhaitée"
                  >
                    <ShortcutRecorder
                      value={shortcuts.dictate_global}
                      isMac={false}
                      allowClear
                      onChange={(next) => void setShortcut("dictate_global", next)}
                    />
                  </Row>
                )}

                {shortcutErr && (
                  <div className="px-3 py-2 rounded-xl bg-[var(--accent-danger)]/12 border border-[var(--accent-danger)]/25 text-[12px] text-[var(--accent-danger)]">
                    {shortcutErr}
                  </div>
                )}

                {state.platform === "linux" && (
                  <div className="pt-3 border-t border-[var(--border)] space-y-2">
                    <div className="text-[12px] text-[var(--ink-secondary)]">
                      Wayland / Hyprland : enregistré automatiquement tant que Diktation tourne (ou copiez cette ligne dans <code className="font-mono-num">~/.config/hypr/bindings.lua</code>) :
                    </div>
                    <div className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border)]">
                      <code className="font-mono-num text-[12px] text-[var(--ink)] truncate select-text">
                        {toHyprlandBind(shortcuts.dictate_global)}
                      </code>
                      <button
                        type="button"
                        onClick={async () => {
                          await navigator.clipboard.writeText(
                            toHyprlandBind(shortcuts.dictate_global)
                          );
                          setHyprCopied(true);
                          window.setTimeout(() => setHyprCopied(false), 1600);
                        }}
                        className="flex items-center gap-1 px-2.5 py-1 rounded-lg bg-[var(--bg-active)] text-[11.5px] text-[var(--ink)] hover:brightness-110 transition cursor-pointer shrink-0"
                      >
                        {hyprCopied ? (
                          <Check className="w-3 h-3 text-[var(--accent-green)]" />
                        ) : (
                          <Copy className="w-3 h-3" />
                        )}
                        <span>{hyprCopied ? "Copié" : "Copier"}</span>
                      </button>
                    </div>
                  </div>
                )}
              </div>

              {/* Application shortcuts */}
              <div className="p-5 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] space-y-4">
                <div className="flex items-center justify-between">
                  <span className="text-[13px] font-medium text-[var(--ink-secondary)]">
                    Raccourcis de l'application
                  </span>
                  <button
                    type="button"
                    onClick={() => void resetShortcuts()}
                    className="flex items-center gap-1.5 text-[12px] text-[var(--ink-tertiary)] hover:text-[var(--ink)] transition cursor-pointer"
                  >
                    <RotateCcw className="w-3 h-3" />
                    <span>Réinitialiser</span>
                  </button>
                </div>

                <Row
                  title="Recherche rapide"
                  desc="Ouvrir n'importe quelle note ou espace"
                >
                  <ShortcutRecorder
                    value={shortcuts.quick_search}
                    isMac={isMac}
                    onChange={(next) => void setShortcut("quick_search", next)}
                  />
                </Row>

                <Row
                  title="Nouvelle note"
                  desc="Créer immédiatement une nouvelle page"
                >
                  <ShortcutRecorder
                    value={shortcuts.new_note}
                    isMac={isMac}
                    onChange={(next) => void setShortcut("new_note", next)}
                  />
                </Row>

                <Row
                  title="Démarrer / arrêter l'écoute de la note"
                  desc="Lance ou stoppe la transcription dans la note ouverte"
                >
                  <ShortcutRecorder
                    value={shortcuts.toggle_recording}
                    isMac={isMac}
                    onChange={(next) => void setShortcut("toggle_recording", next)}
                  />
                </Row>

                <Row
                  title="Afficher / masquer la barre latérale"
                  desc="Basculer en mode écriture sans distraction"
                >
                  <ShortcutRecorder
                    value={shortcuts.toggle_sidebar}
                    isMac={isMac}
                    onChange={(next) => void setShortcut("toggle_sidebar", next)}
                  />
                </Row>

                <Row title="Réglages" desc="Ouvrir les préférences">
                  <ShortcutRecorder
                    value={shortcuts.settings}
                    isMac={isMac}
                    onChange={(next) => void setShortcut("settings", next)}
                  />
                </Row>
              </div>
            </motion.div>
          )}
      </div>
    </div>
  );
}

function Row({
  title,
  desc,
  children,
}: {
  title: string;
  desc: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-4 py-1">
      <div className="min-w-0">
        <div className="text-[13.5px] font-medium text-[var(--ink)]">{title}</div>
        <div className="text-[12px] text-[var(--ink-tertiary)]">{desc}</div>
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

function ToggleRow({
  title,
  desc,
  checked,
  onChange,
}: {
  title: string;
  desc: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <Row title={title} desc={desc}>
      <button
        type="button"
        onClick={() => onChange(!checked)}
        className={`w-10 h-6 rounded-full p-0.5 transition-colors cursor-pointer ${
          checked ? "bg-[var(--accent-green)]" : "bg-[var(--bg-canvas)] border border-[var(--border-strong)]"
        }`}
      >
        <motion.span
          layout
          transition={springs.tactile}
          className={`block w-5 h-5 rounded-full bg-white shadow ${
            checked ? "ml-4" : "ml-0"
          }`}
        />
      </button>
    </Row>
  );
}
