import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AppState,
  CalendarSnapshot,
  ChatTurn,
  DownloadProgress,
  PillState,
  ProviderStatus,
} from "./types";

export const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function getState(): Promise<AppState | null> {
  if (!isTauri()) return null;
  const raw = await invoke<string | null>("get_state");
  if (!raw) return null;
  const parsed = JSON.parse(raw) as Partial<AppState>;
  if (!parsed || !parsed.prefs || !parsed.meetings) return null;
  return parsed as AppState;
}

export async function sendCommand(cmd: Record<string, unknown>): Promise<void> {
  if (!isTauri()) return;
  await invoke("send_command", { cmd });
}

export async function updatePrefs(
  current: AppState["prefs"],
  patch: Partial<AppState["prefs"]>
): Promise<void> {
  await sendCommand({ cmd: "set_prefs", prefs: { ...current, ...patch } });
}

export function epochToDate(epochSec: number): Date {
  return new Date(epochSec > 1e12 ? epochSec : epochSec * 1000);
}

export async function triggerDictationToggle(): Promise<void> {
  if (!isTauri()) return;
  await invoke("trigger_dictation_toggle");
}

export async function updateGlobalShortcut(shortcut: string): Promise<void> {
  if (!isTauri()) return;
  await invoke("update_global_shortcut", { shortcut });
}

export async function startMeetingCapture(
  id: number,
  captureSystem: boolean
): Promise<void> {
  if (!isTauri()) return;
  await invoke("start_meeting_capture", { id, captureSystem });
}

export async function stopMeetingCapture(id: number): Promise<void> {
  if (!isTauri()) return;
  await invoke("stop_meeting_capture", { id });
}

export async function getMeetingLevel(): Promise<number> {
  if (!isTauri()) return 0;
  return invoke<number>("get_meeting_level");
}

export async function listAiProviders(): Promise<ProviderStatus[]> {
  if (!isTauri()) return [];
  return invoke<ProviderStatus[]>("list_ai_providers");
}

export async function saveApiKey(provider: string, key: string): Promise<void> {
  if (!isTauri()) return;
  await invoke("save_api_key", { provider, key });
}

export async function enhanceNote(params: {
  noteId: number;
  title: string;
  userNotes: string;
  transcript: string;
  recipeId: string;
  recipePrompt: string;
}): Promise<string> {
  return invoke<string>("enhance_note", params);
}

export async function askNoteChat(params: {
  noteId: number;
  context: string;
  history: ChatTurn[];
  question: string;
}): Promise<string> {
  return invoke<string>("ask_note_chat", params);
}

export async function askGlobalChat(params: {
  context: string;
  history: ChatTurn[];
  question: string;
}): Promise<string> {
  return invoke<string>("ask_global_chat", params);
}

export async function fetchCalendar(): Promise<CalendarSnapshot> {
  if (!isTauri()) {
    return { events: [], apple_status: "unsupported", ics_count: 0, error: null };
  }
  return invoke<CalendarSnapshot>("fetch_calendar");
}

export async function startModelDownload(modelId: string): Promise<void> {
  if (!isTauri()) return;
  await invoke("start_model_download", { modelId });
}

export async function cancelModelDownload(): Promise<void> {
  if (!isTauri()) return;
  await invoke("cancel_model_download");
}

export async function getDownloadProgress(): Promise<DownloadProgress> {
  if (!isTauri()) {
    return {
      active: false,
      model_id: "",
      stage: "",
      downloaded_bytes: 0,
      total_bytes: 0,
      progress: 0,
      error: null,
    };
  }
  return invoke<DownloadProgress>("get_download_progress");
}

export async function showMainWindow(): Promise<void> {
  if (!isTauri()) return;
  await invoke("show_main_window");
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauri()) {
    await openUrl(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export async function onStateChanged(cb: () => void): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen("diktation:changed", () => cb());
}

export async function onPillEvent(
  cb: (pill: PillState) => void
): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen<PillState>("diktation:pill", (ev) => cb(ev.payload));
}

export async function onAppAction(
  cb: (action: string) => void
): Promise<UnlistenFn> {
  if (!isTauri()) return () => {};
  return listen<string>("diktation:action", (ev) => cb(ev.payload));
}

export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
}

export function formatBytes(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(2)} Go`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} Mo`;
  return `${Math.round(bytes / 1e3)} Ko`;
}
