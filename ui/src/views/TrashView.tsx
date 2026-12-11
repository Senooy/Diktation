import { motion } from "motion/react";
import { RotateCcw, Trash2 } from "lucide-react";
import type { AppState } from "../lib/types";
import { epochToDate, sendCommand } from "../lib/bridge";
import { springs } from "../lib/motion";

interface TrashViewProps {
  state: AppState;
}

export function TrashView({ state }: TrashViewProps) {
  const items = state.meetings.trashed;

  return (
    <div className="h-full overflow-y-auto px-10 pt-9 pb-16">
      <div className="max-w-[740px] mx-auto space-y-6">
        <div className="flex items-end justify-between">
          <div>
            <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)]">
              Corbeille
            </h1>
            <p className="text-[13px] text-[var(--ink-tertiary)] mt-1">
              {items.length} note{items.length > 1 ? "s" : ""} supprimée
              {items.length > 1 ? "s" : ""}
            </p>
          </div>
          {items.length > 0 && (
            <motion.button
              whileTap={{ scale: 0.95 }}
              transition={springs.tactile}
              onClick={() => void sendCommand({ cmd: "meeting_empty_trash" })}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-full bg-[var(--accent-danger)]/15 text-[var(--accent-danger)] text-[13px] font-medium hover:bg-[var(--accent-danger)]/22 transition cursor-pointer"
            >
              <Trash2 className="w-3.5 h-3.5" />
              <span>Vider la corbeille</span>
            </motion.button>
          )}
        </div>

        {items.length === 0 ? (
          <p className="py-16 text-center text-[13.5px] text-[var(--ink-tertiary)]">
            La corbeille est vide.
          </p>
        ) : (
          <div className="space-y-2">
            {items.map((n) => (
              <div
                key={n.id}
                className="p-4 rounded-2xl bg-[var(--bg-card)]/70 border border-[var(--border)] flex items-center justify-between gap-4"
              >
                <div className="min-w-0">
                  <div className="text-[14px] font-medium text-[var(--ink)] truncate">
                    {n.title || "Note sans titre"}
                  </div>
                  <div className="text-[12px] text-[var(--ink-tertiary)]">
                    {epochToDate(n.at).toLocaleString("fr-FR")}
                  </div>
                </div>
                <motion.button
                  whileTap={{ scale: 0.94 }}
                  onClick={() =>
                    void sendCommand({ cmd: "meeting_restore", id: n.id })
                  }
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-full bg-[var(--bg-active)] text-[12.5px] text-[var(--ink)] hover:brightness-110 transition cursor-pointer shrink-0"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  <span>Restaurer</span>
                </motion.button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
