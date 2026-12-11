import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { X } from "lucide-react";
import { captureKeyboardEvent, formatShortcut } from "../lib/shortcuts";
import { springs } from "../lib/motion";

interface ShortcutRecorderProps {
  value: string;
  isMac: boolean;
  onChange: (next: string) => void;
  allowClear?: boolean;
}

export function ShortcutRecorder({
  value,
  isMac,
  onChange,
  allowClear = false,
}: ShortcutRecorderProps) {
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        setRecording(false);
        return;
      }
      if (allowClear && (e.key === "Backspace" || e.key === "Delete") && !e.ctrlKey && !e.metaKey && !e.altKey) {
        onChange("");
        setRecording(false);
        return;
      }
      const captured = captureKeyboardEvent(e, isMac);
      if (captured) {
        onChange(captured);
        setRecording(false);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recording, isMac, onChange, allowClear]);

  return (
    <div className="flex items-center gap-1.5">
      <motion.button
        type="button"
        whileTap={{ scale: 0.96 }}
        transition={springs.tactile}
        onClick={() => setRecording((r) => !r)}
        onBlur={() => setRecording(false)}
        className={`px-3 py-1.5 rounded-lg font-mono-num text-[12.5px] border transition cursor-pointer ${
          recording
            ? "bg-[var(--accent-cal)]/15 border-[var(--accent-cal)] text-[var(--accent-cal)]"
            : "bg-[var(--bg-canvas)] border-[var(--border)] text-[var(--ink)] hover:border-[var(--border-strong)]"
        }`}
        title="Cliquer puis appuyer sur la combinaison souhaitée (Échap pour annuler)"
      >
        {recording ? "Appuyez sur une combinaison…" : formatShortcut(value, isMac)}
      </motion.button>
      {allowClear && value && !recording && (
        <button
          type="button"
          onClick={() => onChange("")}
          className="p-1 rounded-md text-[var(--ink-tertiary)] hover:text-[var(--ink)] hover:bg-[var(--bg-hover)] transition cursor-pointer"
          title="Effacer ce raccourci"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      )}
    </div>
  );
}
