import { useEffect, useMemo, useRef, useState } from "react";
import { FileText, Folder, Plus, Search } from "lucide-react";
import { epochToDate } from "../lib/bridge";
import type { MeetingEntry, SpaceEntry } from "../lib/types";
import { FloatingModal } from "./FloatingModal";

interface QuickSearchModalProps {
  open: boolean;
  onClose: () => void;
  notes: MeetingEntry[];
  spaces: SpaceEntry[];
  onSelectNote: (id: number) => void;
  onSelectSpace: (id: string) => void;
  onCreateNote: (title?: string) => void;
}

export function QuickSearchModal({
  open,
  onClose,
  notes,
  spaces,
  onSelectNote,
  onSelectSpace,
  onCreateNote,
}: QuickSearchModalProps) {
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setCursor(0);
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  const items = useMemo(() => {
    const q = query.trim().toLowerCase();
    const matchedNotes = notes
      .filter((n) => {
        if (!q) return true;
        return (
          n.title.toLowerCase().includes(q) ||
          n.notes.toLowerCase().includes(q) ||
          n.enhanced_notes.toLowerCase().includes(q) ||
          n.turns.some((t) => t.text.toLowerCase().includes(q))
        );
      })
      .slice(0, 8)
      .map((n) => ({ kind: "note" as const, note: n }));

    const matchedSpaces = spaces
      .filter((s) => !q || s.name.toLowerCase().includes(q))
      .slice(0, 3)
      .map((s) => ({ kind: "space" as const, space: s }));

    return [
      ...matchedNotes,
      ...matchedSpaces,
      { kind: "create" as const, title: query.trim() },
    ];
  }, [notes, spaces, query]);

  const activate = (idx: number) => {
    const item = items[idx];
    if (!item) return;
    if (item.kind === "note") {
      onSelectNote(item.note.id);
    } else if (item.kind === "space") {
      onSelectSpace(item.space.id);
    } else {
      onCreateNote(item.title || undefined);
    }
    onClose();
  };

  return (
    <FloatingModal open={open} onClose={onClose} widthClass="w-[560px]">
      <div className="flex items-center gap-3 px-4 py-3.5 border-b border-[var(--border)]">
        <Search className="w-4 h-4 text-[var(--ink-tertiary)] shrink-0" />
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setCursor(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setCursor((c) => (c + 1) % Math.max(1, items.length));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setCursor((c) => (c - 1 + items.length) % Math.max(1, items.length));
            } else if (e.key === "Enter") {
              e.preventDefault();
              activate(cursor);
            }
          }}
          placeholder="Rechercher une note, une transcription ou un espace…"
          className="w-full bg-transparent text-[14.5px] text-[var(--ink)] placeholder:text-[var(--ink-tertiary)] outline-none"
        />
        <kbd className="text-[11px] font-mono-num text-[var(--ink-tertiary)] px-1.5 py-0.5 rounded border border-[var(--border)]">
          Esc
        </kbd>
      </div>
      <div className="max-h-[340px] overflow-y-auto p-2 space-y-0.5">
        {items.map((item, idx) => {
          const active = idx === cursor;
          if (item.kind === "note") {
            return (
              <button
                key={`n-${item.note.id}`}
                onMouseEnter={() => setCursor(idx)}
                onClick={() => activate(idx)}
                className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-xl text-left transition-colors cursor-pointer ${
                  active ? "bg-[var(--bg-active)]" : "hover:bg-[var(--bg-hover)]"
                }`}
              >
                <FileText className="w-4 h-4 text-[var(--ink-secondary)] shrink-0" />
                <div className="min-w-0 flex-1">
                  <div className="text-[13.5px] font-medium text-[var(--ink)] truncate">
                    {item.note.title || "Note sans titre"}
                  </div>
                  <div className="text-[12px] text-[var(--ink-tertiary)] truncate">
                    {item.note.notes ||
                      item.note.enhanced_notes ||
                      epochToDate(item.note.at).toLocaleDateString("fr-FR")}
                  </div>
                </div>
              </button>
            );
          }
          if (item.kind === "space") {
            return (
              <button
                key={`s-${item.space.id}`}
                onMouseEnter={() => setCursor(idx)}
                onClick={() => activate(idx)}
                className={`w-full flex items-center gap-3 px-3 py-2 rounded-xl text-left transition-colors cursor-pointer ${
                  active ? "bg-[var(--bg-active)]" : "hover:bg-[var(--bg-hover)]"
                }`}
              >
                <Folder className="w-4 h-4 text-[var(--ink-secondary)] shrink-0" />
                <span className="text-[13.5px] text-[var(--ink)]">
                  Espace · {item.space.name}
                </span>
              </button>
            );
          }
          return (
            <button
              key="create"
              onMouseEnter={() => setCursor(idx)}
              onClick={() => activate(idx)}
              className={`w-full flex items-center gap-3 px-3 py-2.5 rounded-xl text-left transition-colors cursor-pointer ${
                active ? "bg-[var(--bg-active)]" : "hover:bg-[var(--bg-hover)]"
              }`}
            >
              <Plus className="w-4 h-4 text-[var(--accent-green)] shrink-0" />
              <span className="text-[13.5px] text-[var(--ink)]">
                {item.title
                  ? `Créer la note « ${item.title} »`
                  : "Créer une nouvelle note"}
              </span>
            </button>
          );
        })}
      </div>
    </FloatingModal>
  );
}
