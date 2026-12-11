import { useState } from "react";
import { motion } from "motion/react";
import { Plus, Trash2 } from "lucide-react";
import type { AppState } from "../lib/types";
import { sendCommand } from "../lib/bridge";
import { springs } from "../lib/motion";

interface RecipesViewProps {
  state: AppState;
}

export function RecipesView({ state }: RecipesViewProps) {
  const [name, setName] = useState("");
  const [prompt, setPrompt] = useState("");

  const handleSave = () => {
    if (!name.trim() || !prompt.trim()) return;
    void sendCommand({
      cmd: "meeting_recipe_save",
      name: name.trim(),
      icon: "doc.text",
      prompt: prompt.trim(),
    });
    setName("");
    setPrompt("");
  };

  return (
    <div className="h-full overflow-y-auto px-10 pt-9 pb-16">
      <div className="max-w-[740px] mx-auto space-y-6">
        <div>
          <h1 className="font-editorial text-[28px] font-medium text-[var(--ink)]">
            Recettes de synthèse
          </h1>
          <p className="text-[13px] text-[var(--ink-tertiary)] mt-1">
            Formats de compte-rendu appliqués à vos notes et transcriptions.
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {state.meetings.recipes.map((r) => (
            <div
              key={r.id}
              className="p-4 rounded-2xl bg-[var(--bg-card)] border border-[var(--border)] flex flex-col justify-between gap-2"
            >
              <div>
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[14.5px] font-medium text-[var(--ink)]">
                    {r.name}
                  </span>
                  {!r.builtin && (
                    <button
                      onClick={() =>
                        void sendCommand({
                          cmd: "meeting_recipe_delete",
                          recipe_id: r.id,
                        })
                      }
                      className="p-1 text-[var(--ink-tertiary)] hover:text-[var(--accent-danger)] cursor-pointer"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  )}
                </div>
              </div>
              <p className="text-[12px] text-[var(--ink-tertiary)] line-clamp-3">
                {r.prompt}
              </p>
            </div>
          ))}
        </div>

        {/* Create custom recipe */}
        <div className="p-5 rounded-2xl bg-[var(--bg-card)]/70 border border-[var(--border)] space-y-3">
          <div className="text-[14px] font-medium text-[var(--ink)]">
            Nouvelle recette personnalisée
          </div>
          <input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Nom (ex. Revue d'architecture)"
            className="w-full px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none"
          />
          <textarea
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            rows={3}
            placeholder="Instructions Markdown pour la synthèse…"
            className="w-full px-3 py-2 rounded-xl bg-[var(--bg-canvas)] border border-[var(--border)] text-[13px] text-[var(--ink)] outline-none resize-none"
          />
          <motion.button
            whileTap={{ scale: 0.96 }}
            transition={springs.tactile}
            onClick={handleSave}
            disabled={!name.trim() || !prompt.trim()}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-full bg-[var(--ink)] text-[var(--bg-canvas)] text-[13px] font-medium disabled:opacity-35 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>Enregistrer la recette</span>
          </motion.button>
        </div>
      </div>
    </div>
  );
}
