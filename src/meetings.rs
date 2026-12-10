//! Meeting & note workspace: durable personal notes, live provisional
//! transcription, AI-enhanced notes via Recipes, Spaces/Folders, Trash,
//! Chat history, and speaker-labelled or Cohere 2 timestamped transcripts.
//! Never pastes into another application.
use crate::{
    audio,
    engine::{self, Engine, SAMPLE_RATE},
    i18n::tr,
    prefs::{self, Prefs},
    speakers::{Diarizer, Turn},
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

pub const DEFAULT_SPACE_ID: &str = "my-notes";

#[derive(Clone, Debug, Serialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub sort_order: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub prompt: String,
    pub is_builtin: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChatMessage {
    pub id: i64,
    pub meeting_id: Option<i64>,
    pub role: String,
    pub content: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Meeting {
    pub id: i64,
    pub at: i64,
    pub title: String,
    pub notes: String,
    pub enhanced_notes: String,
    pub recipe_id: String,
    pub space_id: String,
    pub status: String,
    pub seconds: f32,
    pub turns: Vec<Turn>,
    pub names: BTreeMap<String, String>,
    pub participants: Vec<String>,
    pub calendar_uid: String,
    pub deleted_at: i64,
    pub error: String,
    pub audio: String,
    pub language: String,
    pub model: String,
    pub speaker_count: usize,
    pub detail_loaded: bool,
    pub source: String,
    pub search_blob: String,
}

struct Store(Connection, PathBuf);
impl Store {
    fn open() -> Result<Self> {
        std::fs::create_dir_all(prefs::data_dir())?;
        Self::init(
            Connection::open(prefs::data_dir().join("meetings.sqlite"))?,
            prefs::data_dir().join("meetings"),
        )
    }

    fn init(db: Connection, root: PathBuf) -> Result<Self> {
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS meeting (
                id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
                title TEXT NOT NULL, notes TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'draft', seconds REAL NOT NULL DEFAULT 0,
                turns TEXT NOT NULL DEFAULT '[]', names TEXT NOT NULL DEFAULT '{}',
                error TEXT NOT NULL DEFAULT '', audio TEXT NOT NULL DEFAULT '',
                language TEXT NOT NULL DEFAULT '', model TEXT NOT NULL DEFAULT '',
                speaker_count INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS space (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'folder',
                color TEXT NOT NULL DEFAULT '#6E7BF2',
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS recipe (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT 'sparkles',
                prompt TEXT NOT NULL,
                is_builtin INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS chat_message (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                meeting_id INTEGER,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );",
        )?;

        // Backwards-compatible column migrations for existing meetings.sqlite.
        let existing_cols: Vec<String> = {
            let mut st = db.prepare("PRAGMA table_info(meeting)")?;
            st.query_map([], |r| r.get::<_, String>(1))?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        let migrations = [
            ("source", "ALTER TABLE meeting ADD COLUMN source TEXT NOT NULL DEFAULT 'microphone_system'"),
            ("space_id", "ALTER TABLE meeting ADD COLUMN space_id TEXT NOT NULL DEFAULT 'my-notes'"),
            ("enhanced_notes", "ALTER TABLE meeting ADD COLUMN enhanced_notes TEXT NOT NULL DEFAULT ''"),
            ("recipe_id", "ALTER TABLE meeting ADD COLUMN recipe_id TEXT NOT NULL DEFAULT 'auto'"),
            ("deleted_at", "ALTER TABLE meeting ADD COLUMN deleted_at INTEGER NOT NULL DEFAULT 0"),
            ("calendar_uid", "ALTER TABLE meeting ADD COLUMN calendar_uid TEXT NOT NULL DEFAULT ''"),
            ("participants", "ALTER TABLE meeting ADD COLUMN participants TEXT NOT NULL DEFAULT '[]'"),
        ];
        for (col, sql) in migrations {
            if !existing_cols.iter().any(|c| c == col) {
                db.execute(sql, [])?;
            }
        }

        // Seed default personal space.
        db.execute(
            "INSERT OR IGNORE INTO space (id, name, icon, color, sort_order) VALUES (?1, ?2, 'lock', '#8E8E93', 0)",
            params![DEFAULT_SPACE_ID, tr("Mes notes", "My notes")],
        )?;

        // Seed built-in recipes and normalize legacy recipe label.
        for (id, name_fr, name_en, icon, prompt_fr, prompt_en) in BUILTIN_RECIPES {
            db.execute(
                "INSERT OR IGNORE INTO recipe (id, name, icon, prompt, is_builtin) VALUES (?1, ?2, ?3, ?4, 1)",
                params![id, tr(name_fr, name_en), icon, tr(prompt_fr, prompt_en)],
            )?;
        }
        db.execute("UPDATE recipe SET name = 'Auto' WHERE id = 'auto' AND name LIKE 'Auto (%'", [])?;

        // Notes and already-transcribed passages survive an interrupted session.
        db.execute(
            "UPDATE meeting SET status = 'interrupted', error = ?1
            WHERE status IN ('recording','processing')",
            [tr(
                "Session interrompue. Les notes et les passages sauvegardés sont conservés.",
                "Session interrupted. Notes and saved passages were kept.",
            )],
        )?;
        Ok(Self(db, root))
    }

    fn create_with(&self, v: &Value) -> Result<i64> {
        let calendar_uid = v["calendar_uid"].as_str().unwrap_or("").trim();
        if !calendar_uid.is_empty()
            && let Ok(existing) = self.0.query_row(
                "SELECT id FROM meeting WHERE calendar_uid = ?1 AND deleted_at = 0 ORDER BY id DESC LIMIT 1",
                [calendar_uid],
                |r| r.get::<_, i64>(0),
            )
        {
            return Ok(existing);
        }
        let default_title = format!(
            "{} {}",
            tr("Note du", "Note"),
            chrono::Local::now().format("%d/%m/%Y %H:%M")
        );
        let title = v["title"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_title);
        let space_id = v["space_id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_SPACE_ID);
        let source = v["source"].as_str().unwrap_or("microphone_system");
        let participants: Vec<String> = v
            .get("participants")
            .and_then(|p| serde_json::from_value(p.clone()).ok())
            .unwrap_or_default();
        self.0.execute(
            "INSERT INTO meeting (at, title, space_id, calendar_uid, participants, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                chrono::Local::now().timestamp(),
                title,
                space_id,
                calendar_uid,
                serde_json::to_string(&participants)?,
                source,
            ],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    #[cfg(test)]
    fn create(&self) -> Result<i64> {
        self.create_with(&json!({}))
    }

    #[cfg(test)]
    fn list(&self) -> Result<Vec<Meeting>> {
        self.list_selected(None, None, false)
    }

    fn list_selected(&self, selected: Option<i64>, active: Option<i64>, trashed: bool) -> Result<Vec<Meeting>> {
        let deleted_clause = if trashed { "deleted_at > 0" } else { "deleted_at = 0" };
        let sql = format!(
            "WITH records AS (
                SELECT *, (id=COALESCE(?1,(SELECT MAX(id) FROM meeting WHERE {deleted_clause})) OR id=COALESCE(?2,-1)) AS loaded
                FROM meeting WHERE {deleted_clause}
            )
            SELECT id, at, title,
                CASE WHEN loaded THEN notes ELSE '' END,
                CASE WHEN loaded THEN enhanced_notes ELSE '' END,
                recipe_id, space_id, status, seconds,
                CASE WHEN loaded THEN turns ELSE '[]' END,
                CASE WHEN loaded THEN names ELSE '{{}}' END,
                participants, calendar_uid, deleted_at,
                error, audio, language, model, speaker_count, loaded, source,
                SUBSTR(notes || ' ' || enhanced_notes, 1, 280)
            FROM records ORDER BY at DESC, id DESC"
        );
        let mut st = self.0.prepare(&sql)?;
        Ok(st
            .query_map(params![selected, active], |r| {
                Ok(Meeting {
                    id: r.get(0)?,
                    at: r.get(1)?,
                    title: r.get(2)?,
                    notes: r.get(3)?,
                    enhanced_notes: r.get(4)?,
                    recipe_id: r.get(5)?,
                    space_id: r.get(6)?,
                    status: r.get(7)?,
                    seconds: r.get(8)?,
                    turns: serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default(),
                    names: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
                    participants: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
                    calendar_uid: r.get(12)?,
                    deleted_at: r.get(13)?,
                    error: r.get(14)?,
                    audio: r.get(15)?,
                    language: r.get(16)?,
                    model: r.get(17)?,
                    speaker_count: r.get::<_, u32>(18)? as usize,
                    detail_loaded: r.get(19)?,
                    source: r.get(20)?,
                    search_blob: r.get(21)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn spaces(&self) -> Result<Vec<Space>> {
        let mut st = self.0.prepare("SELECT id, name, icon, color, sort_order FROM space ORDER BY sort_order ASC, name ASC")?;
        Ok(st
            .query_map([], |r| {
                Ok(Space {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    icon: r.get(2)?,
                    color: r.get(3)?,
                    sort_order: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn recipes(&self) -> Result<Vec<Recipe>> {
        let mut st = self.0.prepare("SELECT id, name, icon, prompt, is_builtin FROM recipe ORDER BY is_builtin DESC, rowid ASC")?;
        Ok(st
            .query_map([], |r| {
                Ok(Recipe {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    icon: r.get(2)?,
                    prompt: r.get(3)?,
                    is_builtin: r.get::<_, i64>(4)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn chat_messages(&self, meeting_id: Option<i64>) -> Result<Vec<ChatMessage>> {
        let mut st = self.0.prepare(
            "SELECT id, meeting_id, role, content, created_at FROM chat_message
             WHERE meeting_id IS NULL OR meeting_id = ?1
             ORDER BY id ASC LIMIT 200",
        )?;
        Ok(st
            .query_map([meeting_id], |r| {
                Ok(ChatMessage {
                    id: r.get(0)?,
                    meeting_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    fn edit(&self, id: i64, v: &Value) -> Result<()> {
        for key in ["title", "notes", "enhanced_notes", "recipe_id", "space_id"] {
            if let Some(value) = v[key].as_str() {
                ensure!(value.len() <= 1_000_000, "meeting text too long");
                self.0.execute(
                    &format!("UPDATE meeting SET {key} = ?2 WHERE id = ?1"),
                    params![id, value],
                )?;
            }
        }
        if let Some(names) = v.get("names") {
            let names: BTreeMap<String, String> = serde_json::from_value(names.clone())?;
            ensure!(
                names.len() <= 20 && names.values().all(|s| s.len() <= 200),
                "invalid speaker names"
            );
            self.0.execute(
                "UPDATE meeting SET names = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&names)?],
            )?;
        }
        if let Some(participants) = v.get("participants") {
            let participants: Vec<String> = serde_json::from_value(participants.clone())?;
            ensure!(participants.len() <= 50, "too many participants");
            self.0.execute(
                "UPDATE meeting SET participants = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&participants)?],
            )?;
        }
        Ok(())
    }

    fn start(&self, id: i64, prefs: &Prefs, count: usize, audio: &str) -> Result<()> {
        ensure!(count <= 20, "invalid speaker count");
        ensure!(
            self.0.execute(
                "UPDATE meeting SET status='recording', language=?2, model=?3, speaker_count=?4, audio=?5, error=''
                 WHERE id=?1 AND deleted_at = 0 AND status IN ('draft','interrupted','failed','ready')",
                params![id, prefs.language, prefs.model, count as u32, audio],
            )? == 1,
            "meeting cannot start recording"
        );
        Ok(())
    }

    fn status(&self, id: i64, status: &str, error: &str) -> Result<()> {
        self.0.execute(
            "UPDATE meeting SET status=?2, error=?3 WHERE id=?1",
            params![id, status, error],
        )?;
        Ok(())
    }

    fn transcript(&self, id: i64, turns: &[Turn], seconds: f32, final_result: bool) -> Result<()> {
        self.0.execute(
            "UPDATE meeting SET turns=?2, seconds=?3, status=CASE WHEN ?4 THEN 'ready' ELSE status END
             WHERE id=?1 AND (status='recording' OR (?4 AND status='processing'))",
            params![id, serde_json::to_string(turns)?, seconds, final_result],
        )?;
        Ok(())
    }

    fn trash(&self, id: i64) -> Result<()> {
        self.0.execute(
            "UPDATE meeting SET deleted_at = ?2 WHERE id = ?1",
            params![id, chrono::Local::now().timestamp()],
        )?;
        Ok(())
    }

    fn restore(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE meeting SET deleted_at = 0 WHERE id = ?1", [id])?;
        Ok(())
    }

    fn delete(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM chat_message WHERE meeting_id = ?1", [id])?;
        self.0.execute("DELETE FROM meeting WHERE id = ?1", [id])?;
        let path = self.1.join(id.to_string());
        if path.exists() {
            std::fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    fn empty_trash(&self) -> Result<()> {
        let ids: Vec<i64> = {
            let mut st = self.0.prepare("SELECT id FROM meeting WHERE deleted_at > 0")?;
            st.query_map([], |r| r.get(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        for id in ids {
            self.delete(id)?;
        }
        Ok(())
    }

    fn space_create(&self, name: &str, icon: &str, color: &str) -> Result<String> {
        let name = name.trim();
        ensure!(!name.is_empty() && name.len() <= 80, "invalid space name");
        let id = format!("space-{}", chrono::Local::now().timestamp_millis());
        let order: i64 = self.0.query_row("SELECT COALESCE(MAX(sort_order), 0) + 1 FROM space", [], |r| r.get(0)).unwrap_or(1);
        self.0.execute(
            "INSERT INTO space (id, name, icon, color, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, name, icon, color, order],
        )?;
        Ok(id)
    }

    fn space_rename(&self, id: &str, name: &str, icon: Option<&str>, color: Option<&str>) -> Result<()> {
        let name = name.trim();
        ensure!(!name.is_empty() && name.len() <= 80, "invalid space name");
        self.0.execute("UPDATE space SET name = ?2 WHERE id = ?1", params![id, name])?;
        if let Some(icon) = icon {
            self.0.execute("UPDATE space SET icon = ?2 WHERE id = ?1", params![id, icon])?;
        }
        if let Some(color) = color {
            self.0.execute("UPDATE space SET color = ?2 WHERE id = ?1", params![id, color])?;
        }
        Ok(())
    }

    fn space_delete(&self, id: &str) -> Result<()> {
        ensure!(id != DEFAULT_SPACE_ID, "cannot delete default space");
        self.0.execute(
            "UPDATE meeting SET space_id = ?2 WHERE space_id = ?1",
            params![id, DEFAULT_SPACE_ID],
        )?;
        self.0.execute("DELETE FROM space WHERE id = ?1", [id])?;
        Ok(())
    }

    fn recipe_save(&self, id: Option<&str>, name: &str, icon: &str, prompt: &str) -> Result<()> {
        let name = name.trim();
        let prompt = prompt.trim();
        ensure!(!name.is_empty() && !prompt.is_empty(), "recipe name and prompt required");
        let rid = id
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("recipe-{}", chrono::Local::now().timestamp_millis()));
        self.0.execute(
            "INSERT INTO recipe (id, name, icon, prompt, is_builtin) VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, icon = excluded.icon, prompt = excluded.prompt",
            params![rid, name, icon, prompt],
        )?;
        Ok(())
    }

    fn recipe_delete(&self, id: &str) -> Result<()> {
        self.0.execute("DELETE FROM recipe WHERE id = ?1 AND is_builtin = 0", [id])?;
        Ok(())
    }

    fn chat_add(&self, meeting_id: Option<i64>, role: &str, content: &str) -> Result<()> {
        ensure!(matches!(role, "user" | "assistant"), "invalid chat role");
        ensure!(!content.trim().is_empty() && content.len() <= 500_000, "invalid chat content");
        self.0.execute(
            "INSERT INTO chat_message (meeting_id, role, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![meeting_id, role, content, chrono::Local::now().timestamp()],
        )?;
        Ok(())
    }

    fn chat_clear(&self, meeting_id: Option<i64>) -> Result<()> {
        match meeting_id {
            Some(mid) => {
                self.0.execute("DELETE FROM chat_message WHERE meeting_id = ?1", [mid])?;
            }
            None => {
                self.0.execute("DELETE FROM chat_message WHERE meeting_id IS NULL", [])?;
            }
        }
        Ok(())
    }
}

const BUILTIN_RECIPES: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "auto",
        "Auto",
        "Auto",
        "sparkles",
        "Fusionne les notes brutes de l'utilisateur avec la transcription. Garde prioritairement les sujets notés par l'utilisateur, enrichis-les avec les faits précis, chiffres et citations horodatées [MM:SS] issus de la transcription. Structure en sections Markdown claires avec puces concises, décisions et prochaines étapes.",
        "Merge the user's rough notes with the transcript. Prioritize topics the user jotted down, enriching them with accurate facts, numbers, and [MM:SS] citations from the transcript. Output clean Markdown headings, crisp bullets, decisions, and next steps.",
    ),
    (
        "client-call",
        "Point client & Découverte",
        "Client & Discovery",
        "briefcase",
        "Organise le compte-rendu pour un appel client : Contexte & objectifs, Besoins & points de friction, Budget / échéances / décideurs, Engagements pris et Prochaines étapes (avec responsable). Ajoute les références [MM:SS].",
        "Structure as a client call summary: Context & Goals, Needs & Pain Points, Budget / Timeline / Stakeholders, Commitments, and Next Steps (with owners). Include [MM:SS] citations.",
    ),
    (
        "one-on-one",
        "1-on-1",
        "1-on-1",
        "person.2",
        "Structure cet échange 1-on-1 : Sujets clés abordés, Blocages & support nécessaire, Retours / feedback, Actions à mener avant le prochain point. Conserve fidèlement les notes personnelles.",
        "Structure this 1-on-1: Key Topics Discussed, Blockers & Support Needed, Feedback, and Action Items before next check-in. Preserve the user's personal notes faithfully.",
    ),
    (
        "standup",
        "Stand-up / Point d'équipe",
        "Team Stand-up",
        "checklist",
        "Résume ce point d'équipe de façon très concise : Avancements, Priorités en cours, Blocages / Risques, Décisions prises.",
        "Summarize this team sync concisely: Progress, Current Priorities, Blockers / Risks, Decisions Made.",
    ),
    (
        "actions",
        "Actions & Décisions",
        "Action Items & Decisions",
        "checkmark.circle",
        "Extrais uniquement une liste actionnable et exhaustive : 1) Décisions validées, 2) Tâches à faire au format `- [ ] Action — Responsable (échéance si mentionnée) [MM:SS]`, 3) Questions restées ouvertes.",
        "Extract an exhaustive actionable list: 1) Confirmed Decisions, 2) Action items as `- [ ] Task — Owner (due date if mentioned) [MM:SS]`, 3) Open Questions.",
    ),
    (
        "follow-up-email",
        "Email de suivi",
        "Follow-up Email",
        "envelope",
        "Rédige un email de suivi professionnel, naturel et prêt à envoyer suite à cette réunion : objet clair, résumé bref des points validés, prochaines étapes datées, formule de politesse sobre.",
        "Draft a polished, natural, ready-to-send follow-up email after this meeting: clear subject line, brief recap of agreed points, dated next steps, warm concise sign-off.",
    ),
];

enum Event {
    Preview {
        id: i64,
        end: usize,
        result: Result<String>,
    },
    Finished {
        id: i64,
        seconds: f32,
        result: Result<Vec<Turn>>,
    },
}

struct Recording {
    external: bool,
    id: i64,
    started: Instant,
    offset: usize,
    preview_busy: bool,
    engine: Arc<Engine>,
    prefs: Prefs,
    count: usize,
}

pub struct Controller {
    store: Option<Store>,
    items: Vec<Meeting>,
    trashed: Vec<Meeting>,
    spaces: Vec<Space>,
    recipes: Vec<Recipe>,
    chat: Vec<ChatMessage>,
    recording: Option<Recording>,
    processing: Option<i64>,
    selected: Option<i64>,
    error: Option<String>,
    elapsed: u64,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    diarizer: Arc<Mutex<Option<Diarizer>>>,
}

impl Default for Controller {
    fn default() -> Self {
        Self::new()
    }
}

impl Controller {
    pub fn new() -> Self {
        Self::with_store(Store::open())
    }

    fn with_store(store: Result<Store>) -> Self {
        let error = store.as_ref().err().map(ToString::to_string);
        let (tx, rx) = mpsc::channel();
        let mut c = Self {
            store: store.ok(),
            items: Vec::new(),
            trashed: Vec::new(),
            spaces: Vec::new(),
            recipes: Vec::new(),
            chat: Vec::new(),
            recording: None,
            processing: None,
            selected: None,
            error,
            elapsed: 0,
            tx,
            rx,
            diarizer: Arc::new(Mutex::new(None)),
        };
        c.refresh();
        c
    }

    fn refresh(&mut self) {
        if let Some(store) = &self.store {
            let active = self.recording.as_ref().map(|r| r.id).or(self.processing);
            match store.list_selected(self.selected, active, false) {
                Ok(items) => self.items = items,
                Err(e) => self.error = Some(e.to_string()),
            }
            if let Ok(trashed) = store.list_selected(None, None, true) {
                self.trashed = trashed;
            }
            if let Ok(spaces) = store.spaces() {
                self.spaces = spaces;
            }
            if let Ok(recipes) = store.recipes() {
                self.recipes = recipes;
            }
            if let Ok(chat) = store.chat_messages(self.selected) {
                self.chat = chat;
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.recording.is_some() || self.processing.is_some()
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn state(&self) -> Value {
        json!({
            "items": self.items,
            "trashed": self.trashed,
            "spaces": self.spaces,
            "recipes": self.recipes,
            "chat": self.chat,
            "recording_id": self.recording.as_ref().map(|r| r.id),
            "processing_id": self.processing,
            "selected_id": self.selected,
            "elapsed": self.elapsed,
            "error": self.error,
        })
    }

    pub fn command(
        &mut self,
        v: &Value,
        engine: Option<Arc<Engine>>,
        prefs: &Prefs,
        available: bool,
    ) -> bool {
        let cmd = v["cmd"].as_str().unwrap_or("");
        if !cmd.starts_with("meeting_") {
            return false;
        }
        let result = self.handle(cmd, v, engine, prefs, available);
        if let Err(e) = result {
            self.error = Some(e.to_string());
        }
        self.refresh();
        true
    }

    fn handle(
        &mut self,
        cmd: &str,
        v: &Value,
        engine: Option<Arc<Engine>>,
        prefs: &Prefs,
        available: bool,
    ) -> Result<()> {
        let id = v["id"].as_i64().unwrap_or(0);
        let store = self.store.as_ref().context("meeting storage unavailable")?;
        match cmd {
            "meeting_create" => {
                self.selected = Some(store.create_with(v)?);
                self.error = None;
            }
            "meeting_select" => {
                if self.items.iter().any(|m| m.id == id) {
                    self.selected = Some(id);
                }
            }
            "meeting_edit" => {
                store.edit(id, v)?;
                self.error = None;
            }
            "meeting_trash" => {
                ensure!(
                    self.recording.as_ref().map(|r| r.id) != Some(id)
                        && self.processing != Some(id),
                    "meeting is active"
                );
                store.trash(id)?;
                if self.selected == Some(id) {
                    self.selected = None;
                }
            }
            "meeting_restore" => {
                store.restore(id)?;
                self.selected = Some(id);
            }
            "meeting_delete" => {
                ensure!(
                    self.recording.as_ref().map(|r| r.id) != Some(id)
                        && self.processing != Some(id),
                    "meeting is active"
                );
                store.delete(id)?;
                if self.selected == Some(id) {
                    self.selected = None;
                }
            }
            "meeting_empty_trash" => {
                store.empty_trash()?;
            }
            "meeting_space_create" => {
                let name = v["name"].as_str().unwrap_or("");
                let icon = v["icon"].as_str().unwrap_or("folder");
                let color = v["color"].as_str().unwrap_or("#6E7BF2");
                store.space_create(name, icon, color)?;
                self.error = None;
            }
            "meeting_space_rename" => {
                let space_id = v["space_id"].as_str().unwrap_or("");
                let name = v["name"].as_str().unwrap_or("");
                store.space_rename(space_id, name, v["icon"].as_str(), v["color"].as_str())?;
                self.error = None;
            }
            "meeting_space_delete" => {
                let space_id = v["space_id"].as_str().unwrap_or("");
                store.space_delete(space_id)?;
                self.error = None;
            }
            "meeting_recipe_save" => {
                store.recipe_save(
                    v["recipe_id"].as_str(),
                    v["name"].as_str().unwrap_or(""),
                    v["icon"].as_str().unwrap_or("sparkles"),
                    v["prompt"].as_str().unwrap_or(""),
                )?;
                self.error = None;
            }
            "meeting_recipe_delete" => {
                store.recipe_delete(v["recipe_id"].as_str().unwrap_or(""))?;
                self.error = None;
            }
            "meeting_chat_add" => {
                let mid = v["meeting_id"].as_i64().filter(|&n| n > 0);
                store.chat_add(
                    mid,
                    v["role"].as_str().unwrap_or("user"),
                    v["content"].as_str().unwrap_or(""),
                )?;
                self.error = None;
            }
            "meeting_chat_clear" => {
                let mid = v["meeting_id"].as_i64().filter(|&n| n > 0);
                store.chat_clear(mid)?;
                self.error = None;
            }
            "meeting_start" => {
                ensure!(
                    available && !self.busy(),
                    "{}",
                    tr(
                        "Un autre enregistrement ou traitement est en cours.",
                        "Another recording or task is active."
                    )
                );
                let engine = engine.context(tr(
                    "Le modèle Cohere Transcribe 2 n’est pas prêt.",
                    "The Cohere Transcribe 2 model is not ready.",
                ))?;
                let count = v["speakers"].as_u64().unwrap_or(0) as usize;
                let dir = store.1.join(id.to_string());
                std::fs::create_dir_all(&dir)?;
                store.start(id, prefs, count, &dir.join("audio.wav").to_string_lossy())?;
                let external = v["source"].as_str() == Some("microphone_system");
                store.0.execute(
                    "UPDATE meeting SET source=?2 WHERE id=?1",
                    params![
                        id,
                        if external {
                            "microphone_system"
                        } else {
                            "microphone"
                        }
                    ],
                )?;
                if external {
                    crate::meeting_audio::begin(id);
                } else {
                    audio::init();
                    audio::start_fresh();
                }
                self.recording = Some(Recording {
                    external,
                    id,
                    started: Instant::now(),
                    offset: 0,
                    preview_busy: false,
                    engine,
                    prefs: prefs.clone(),
                    count,
                });
                self.selected = Some(id);
                self.elapsed = 0;
                self.error = None;
            }
            "meeting_capture_failed" => {
                if self
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.id == id && r.external)
                {
                    self.stop(v["error"].as_str().unwrap_or("Audio capture failed"))?;
                }
            }
            "meeting_stop" => {
                if self.recording.as_ref().map(|r| r.id) == Some(id) {
                    self.stop("")?;
                }
            }
            "meeting_retry" => {
                ensure!(available && !self.busy(), "another task is active");
                let meeting = self
                    .items
                    .iter()
                    .find(|m| m.id == id)
                    .context("meeting not found")?
                    .clone();
                ensure!(
                    matches!(meeting.status.as_str(), "failed" | "interrupted" | "ready"),
                    "meeting cannot be processed"
                );
                let engine = engine.context("transcription model not ready")?;
                let mut prefs = prefs.clone();
                if !meeting.language.is_empty() {
                    prefs.language = meeting.language;
                }
                let count = match v.get("speakers") {
                    None => meeting.speaker_count,
                    Some(value) => value
                        .as_u64()
                        .filter(|n| *n <= 20)
                        .context("speaker count must be between 0 and 20")?
                        as usize,
                };
                store.0.execute(
                    "UPDATE meeting SET speaker_count=?2, status='processing', error='' WHERE id=?1",
                    params![id, count as i64],
                )?;
                self.processing = Some(id);
                self.error = None;
                self.spawn_final(id, None, engine, prefs, count);
            }
            _ => anyhow::bail!("unknown meeting command"),
        }
        Ok(())
    }

    fn stop(&mut self, warning: &str) -> Result<()> {
        let Some(r) = self.recording.take() else {
            return Ok(());
        };
        let mut samples = if r.external {
            crate::meeting_audio::finish(r.id)
        } else {
            audio::finish(Duration::ZERO)
        };
        samples.truncate(SAMPLE_RATE as usize * 3600);
        self.processing = Some(r.id);
        let status = self
            .store
            .as_ref()
            .context("meeting storage unavailable")?
            .status(r.id, "processing", warning);
        self.spawn_final(r.id, Some(samples), r.engine, r.prefs, r.count);
        status
    }

    fn spawn_final(
        &self,
        id: i64,
        samples: Option<Vec<f32>>,
        engine: Arc<Engine>,
        prefs: Prefs,
        count: usize,
    ) {
        let tx = self.tx.clone();
        let diarizer = self.diarizer.clone();
        let dir = self.store.as_ref().unwrap().1.join(id.to_string());
        std::thread::spawn(move || {
            let mut seconds = 0.;
            let result = (|| {
                let path = dir.join("audio.wav");
                let samples = match samples {
                    Some(samples) => {
                        let temp = path.with_extension("tmp.wav");
                        audio::save_wav(&temp, &samples)?;
                        std::fs::rename(temp, &path)?;
                        samples
                    }
                    None if path.is_file() => audio::load_wav(&path)?,
                    None => {
                        let samples = recover_chunks(&dir)?;
                        let temp = path.with_extension("tmp.wav");
                        audio::save_wav(&temp, &samples)?;
                        std::fs::rename(temp, &path)?;
                        samples
                    }
                };
                seconds = samples.len() as f32 / SAMPLE_RATE as f32;
                if samples.len() < SAMPLE_RATE as usize / 2 {
                    return Ok(Vec::new());
                }
                // Si les modèles de diarisation (Pyannote + TitaNet) sont installés,
                // on sépare les intervenants puis on décode tous les tours en lots GPU.
                // Sinon, Cohere Transcribe 2 MLX génère directement les segments horodatés !
                if speakers_installed() {
                    let mut slot = diarizer
                        .lock()
                        .map_err(|_| anyhow::anyhow!("speaker engine unavailable"))?;
                    if slot.is_none() {
                        *slot = Some(Diarizer::load(&engine::install_dir())?);
                    }
                    slot.as_ref()
                        .unwrap()
                        .analyze(&samples, &engine, &prefs, count)
                } else {
                    let out = engine.transcribe_meeting(&samples, &prefs.language)?;
                    Ok(out
                        .segments
                        .into_iter()
                        .map(|s| Turn {
                            start: s.start as f32,
                            end: s.end as f32,
                            speaker: 0,
                            text: s.text,
                            overlap: false,
                        })
                        .collect())
                }
            })();
            let _ = tx.send(Event::Finished {
                id,
                seconds,
                result,
            });
            crate::core::wake();
        });
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        while let Ok(event) = self.rx.try_recv() {
            changed = true;
            let result = (|| -> Result<()> {
                let store = self.store.as_ref().context("meeting storage unavailable")?;
                match event {
                    Event::Preview { id, end, result } => {
                        if let Some(r) = self.recording.as_mut().filter(|r| r.id == id) {
                            r.preview_busy = false;
                            let start = r.offset;
                            r.offset = end;
                            match result {
                                Ok(text) => {
                                    let mut turns = self
                                        .items
                                        .iter()
                                        .find(|m| m.id == id)
                                        .map(|m| m.turns.clone())
                                        .unwrap_or_default();
                                    if !text.is_empty() {
                                        turns.push(Turn {
                                            start: start as f32 / SAMPLE_RATE as f32,
                                            end: end as f32 / SAMPLE_RATE as f32,
                                            speaker: 0,
                                            text,
                                            overlap: false,
                                        });
                                    }
                                    store.transcript(
                                        id,
                                        &turns,
                                        end as f32 / SAMPLE_RATE as f32,
                                        false,
                                    )?;
                                }
                                Err(e) => {
                                    self.error = Some(format!(
                                        "{} : {e}",
                                        tr(
                                            "Aperçu indisponible ; la transcription sera reprise à la fin",
                                            "Preview unavailable; transcription will run again at the end"
                                        )
                                    ))
                                }
                            }
                        }
                    }
                    Event::Finished {
                        id,
                        seconds,
                        result,
                    } => {
                        if self.processing == Some(id) {
                            self.processing = None;
                        }
                        match result {
                            Ok(turns) => store.transcript(id, &turns, seconds, true)?,
                            Err(e) => {
                                let previous = self
                                    .items
                                    .iter()
                                    .find(|m| m.id == id)
                                    .map(|m| m.error.as_str())
                                    .unwrap_or("");
                                let message = if previous.is_empty() {
                                    e.to_string()
                                } else {
                                    format!("{previous} — {e}")
                                };
                                store.status(id, "failed", &message)?;
                            }
                        }
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                self.error = Some(e.to_string());
            }
            self.refresh();
        }
        if let Some(r) = self.recording.as_mut() {
            let elapsed = r.started.elapsed().as_secs();
            if self.elapsed != elapsed {
                self.elapsed = elapsed;
                changed = true;
            }
            let error = if r.external {
                None
            } else {
                audio::take_error()
            };
            if error.is_some() || elapsed >= 3600 {
                if let Err(e) = self.stop(error.as_deref().unwrap_or("")) {
                    self.error = Some(e.to_string());
                }
                self.refresh();
                return true;
            }
            if !r.preview_busy {
                let size = SAMPLE_RATE as usize * 5;
                if let Some(samples) = if r.external {
                    crate::meeting_audio::chunk(r.id, r.offset, size)
                } else {
                    audio::recording_chunk(r.offset, size)
                } {
                    r.preview_busy = true;
                    let id = r.id;
                    let start = r.offset;
                    let end = start + samples.len();
                    let engine = r.engine.clone();
                    let prefs = r.prefs.clone();
                    let tx = self.tx.clone();
                    let dir = self.store.as_ref().unwrap().1.join(id.to_string());
                    std::thread::spawn(move || {
                        let result = (|| {
                            let path = dir.join(format!("chunk-{start:010}.wav"));
                            let temp = path.with_extension("tmp");
                            audio::save_wav(&temp, &samples)?;
                            std::fs::rename(temp, path)?;
                            Ok(engine.transcribe(&samples, &prefs.language)?.text)
                        })();
                        let _ = tx.send(Event::Preview { id, end, result });
                        crate::core::wake();
                    });
                }
            }
        }
        changed
    }
}

fn speakers_installed() -> bool {
    crate::speakers::installed()
}

fn recover_chunks(dir: &std::path::Path) -> Result<Vec<f32>> {
    let mut paths = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|e| e == "wav")
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("chunk-"))
        })
        .collect::<Vec<_>>();
    paths.sort();
    let mut samples = Vec::new();
    for path in paths {
        let offset = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_prefix("chunk-"))
            .and_then(|s| s.parse::<usize>().ok())
            .context("invalid audio checkpoint")?;
        ensure!(
            offset == samples.len(),
            "missing audio checkpoint; refusing to shift timestamps"
        );
        samples.extend(audio::load_wav(&path)?);
        ensure!(
            samples.len() <= SAMPLE_RATE as usize * 3600,
            "audio checkpoint exceeds one hour"
        );
    }
    ensure!(
        !samples.is_empty(),
        "{}",
        tr(
            "Aucun audio sauvegardé à reprendre.",
            "No saved audio to recover."
        )
    );
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_and_names_survive_worker_updates() {
        let store = Store::init(
            Connection::open_in_memory().unwrap(),
            PathBuf::from("/nonexistent/diktation-test"),
        )
        .unwrap();
        let id = store.create().unwrap();
        store
            .start(id, &Prefs::default(), 2, "fixture.wav")
            .unwrap();
        store
            .edit(
                id,
                &json!({"notes":"Décision à vérifier", "enhanced_notes":"## Synthèse\n- Point clé", "title":"Équipe", "names":{"1":"Marie"}}),
            )
            .unwrap();
        let turn = Turn {
            start: 0.,
            end: 2.,
            speaker: 1,
            text: "Bonjour".into(),
            overlap: false,
        };
        store.status(id, "processing", "").unwrap();
        store.transcript(id, &[turn], 2., true).unwrap();
        store.transcript(id, &[], 15., false).unwrap();
        let m = &store.list().unwrap()[0];
        assert_eq!(m.notes, "Décision à vérifier");
        assert_eq!(m.enhanced_notes, "## Synthèse\n- Point clé");
        assert_eq!(m.names["1"], "Marie");
        assert_eq!(m.turns.len(), 1);
        assert_eq!(m.status, "ready");
    }

    #[test]
    fn spaces_recipes_trash_and_chat_work_cleanly() {
        let store = Store::init(
            Connection::open_in_memory().unwrap(),
            PathBuf::from("/nonexistent/diktation-test"),
        )
        .unwrap();
        assert!(!store.spaces().unwrap().is_empty());
        assert!(store.recipes().unwrap().len() >= 5);

        let sid = store.space_create("Clients", "briefcase", "#34C77B").unwrap();
        let id = store
            .create_with(&json!({"title":"Appel Acme","space_id":sid,"calendar_uid":"cal-42","participants":["Alice"]}))
            .unwrap();
        // Same calendar_uid reuses the note instead of duplicating.
        let same = store
            .create_with(&json!({"title":"Appel Acme","calendar_uid":"cal-42"}))
            .unwrap();
        assert_eq!(id, same);

        store.chat_add(Some(id), "user", "Quelles sont les actions ?").unwrap();
        store.chat_add(Some(id), "assistant", "Envoyer le devis.").unwrap();
        assert_eq!(store.chat_messages(Some(id)).unwrap().len(), 2);

        // Soft delete + restore.
        store.trash(id).unwrap();
        assert!(store.list().unwrap().is_empty());
        assert_eq!(store.list_selected(None, None, true).unwrap().len(), 1);
        store.restore(id).unwrap();
        assert_eq!(store.list().unwrap().len(), 1);

        // Deleting a custom space moves its notes back to default space.
        store.space_delete(&sid).unwrap();
        assert_eq!(store.list().unwrap()[0].space_id, DEFAULT_SPACE_ID);
    }

    #[test]
    fn interrupted_sessions_recover_and_ids_are_never_reused() {
        let store = Store::init(
            Connection::open_in_memory().unwrap(),
            PathBuf::from("/nonexistent/diktation-test"),
        )
        .unwrap();
        let id = store.create().unwrap();
        store.start(id, &Prefs::default(), 0, "test.wav").unwrap();
        store.edit(id, &json!({"notes":"saved"})).unwrap();
        let reopened = Store::init(store.0, store.1).unwrap();
        assert_eq!(reopened.list().unwrap()[0].status, "interrupted");
        assert_eq!(reopened.list().unwrap()[0].notes, "saved");
        reopened
            .0
            .execute("DELETE FROM meeting WHERE id=?1", [id])
            .unwrap();
        let next = reopened.create().unwrap();
        assert!(next > id);
        reopened.transcript(id, &[], 2., true).unwrap();
        assert_eq!(reopened.list().unwrap()[0].status, "draft");
    }

    #[test]
    fn recovery_preserves_checkpoint_timing() {
        let dir =
            std::env::temp_dir().join(format!("diktation-checkpoints-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        audio::save_wav(&dir.join("chunk-0000000000.wav"), &vec![0.1; 16000]).unwrap();
        audio::save_wav(&dir.join("chunk-0000016000.wav"), &vec![0.2; 16000]).unwrap();
        let samples = recover_chunks(&dir).unwrap();
        assert_eq!(samples.len(), 32000);
        assert!((samples[16000] - 0.2).abs() < 0.001);
        std::fs::rename(
            dir.join("chunk-0000016000.wav"),
            dir.join("chunk-0000032000.wav"),
        )
        .unwrap();
        assert!(recover_chunks(&dir).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn selecting_an_archive_loads_its_notes_without_losing_active_preview() {
        let store = Store::init(
            Connection::open_in_memory().unwrap(),
            PathBuf::from("/nonexistent/test"),
        )
        .unwrap();
        let first = store.create().unwrap();
        store
            .edit(first, &json!({"notes":"archived notes"}))
            .unwrap();
        let second = store.create().unwrap();
        let initial = store.list_selected(None, None, false).unwrap();
        assert!(!initial[1].detail_loaded);
        assert!(initial[1].notes.is_empty());
        let selected = store.list_selected(Some(first), Some(second), false).unwrap();
        assert!(selected.iter().all(|m| m.detail_loaded));
        assert_eq!(selected[1].notes, "archived notes");
    }
}
