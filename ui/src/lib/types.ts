import type { ShortcutsConfig } from "./shortcuts";

export interface Snippet {
  trigger: string;
  text: string;
}

export interface Replacement {
  from: string;
  to: string;
}

export interface Prefs {
  chord: { keys: string[] };
  language: string;
  model: string;
  dictionary: string[];
  replacements: Replacement[];
  snippets: Snippet[];
  remove_fillers: boolean;
  voice_commands: boolean;
  sounds: boolean;
  keep_audio: boolean;
  auto_delete: boolean;
  restore_clipboard: boolean;
  hands_free_max_minutes: number;
  rewrite: boolean;
  tones: Record<string, string>;
  command: boolean;
  command_chord: { keys: string[] };
  microphone: string;
  theme: "dark" | "light" | "system";
  ai_provider: string;
  ai_model: string;
  ai_endpoint: string;
  apple_calendar_enabled: boolean;
  google_calendar_ics: string;
  show_nub: boolean;
  shortcuts?: ShortcutsConfig;
}

export interface Turn {
  speaker: string;
  start: number;
  end: number;
  text: string;
}

export interface HistoryEntry {
  id: number;
  at: number | string;
  text: string;
  app: string;
  seconds: number;
  millis: number;
  turns: Turn[];
  has_audio: boolean;
}

export interface MeetingEntry {
  id: number;
  at: number;
  title: string;
  notes: string;
  enhanced_notes: string;
  recipe_id: string;
  space_id: string;
  status: string;
  seconds: number;
  turns: Turn[];
  names: Record<string, string>;
  participants: string[];
  calendar_uid: string;
  deleted_at: number;
  error: string;
  audio: string;
  language: string;
  model: string;
  speaker_count: number;
  detail_loaded: boolean;
  source: string;
  search_blob: string;
}

export interface SpaceEntry {
  id: string;
  name: string;
  icon: string;
  color: string;
}

export interface RecipeEntry {
  id: string;
  name: string;
  icon: string;
  prompt: string;
  builtin: boolean;
}

export interface ChatMessageEntry {
  id: number;
  meeting_id: number | null;
  role: "user" | "assistant";
  content: string;
  at: number;
}

export interface MeetingsState {
  items: MeetingEntry[];
  trashed: MeetingEntry[];
  spaces: SpaceEntry[];
  recipes: RecipeEntry[];
  chat: ChatMessageEntry[];
  recording_id: number | null;
  processing_id: number | null;
  selected_id: number | null;
  elapsed: number;
  error: string | null;
}

export interface CatalogModel {
  file: string;
  title: string;
  subtitle: string;
  label: string;
  bytes: number;
  engine: string;
  supports_language: boolean;
  recommended: boolean;
  installed: boolean;
}

export interface AppState {
  platform: "macos" | "windows" | "linux";
  asr_backend: "mlx" | "onnx";
  prefs: Prefs;
  meetings: MeetingsState;
  chord_label: string;
  command_chord_label: string;
  history: HistoryEntry[];
  stats: { count: number; words: number; seconds: number };
  engine: { ready: boolean; failed: boolean; status: string };
  accessibility: boolean;
  hotkey_active: boolean;
  fn_conflict: boolean;
  llm: { ready: boolean; status: string };
  recording_chord: boolean;
  recording_command: boolean;
  last_error: string | null;
  busy: boolean;
  models: string[];
  catalog: CatalogModel[];
  speakers_ready: boolean;
  audio_started: boolean;
  microphones: string[];
  default_microphone: string | null;
  data_dir: string;
  languages: { code: string; label: string }[];
  categories: { id: string; label: string; examples: string; tone: string }[];
  tones: { id: string; label: string }[];
}

export interface PillState {
  visible: boolean;
  mode: "listening" | "transcribing" | "message";
  hands_free: boolean;
  command: boolean;
  secs: number;
  message: string;
  levels: number[];
  bundle_id: string;
}

export interface ProviderStatus {
  id: string;
  label: string;
  subtitle: string;
  available: boolean;
  detail: string;
  needs_api_key: boolean;
  has_api_key: boolean;
}

export interface CalendarEvent {
  uid: string;
  title: string;
  start_iso: string;
  end_iso: string;
  start_epoch: number;
  end_epoch: number;
  calendar_name: string;
  source: string;
  attendees: string[];
  meeting_url: string | null;
  location: string | null;
}

export interface CalendarSnapshot {
  events: CalendarEvent[];
  apple_status: string;
  ics_count: number;
  error: string | null;
}

export interface DownloadProgress {
  active: boolean;
  model_id: string;
  stage: string;
  downloaded_bytes: number;
  total_bytes: number;
  progress: number;
  error: string | null;
}

export interface ChatTurn {
  role: "user" | "assistant";
  content: string;
}
