import { motion } from "motion/react";
import { Check } from "lucide-react";
import { springs } from "../lib/motion";

interface MarkdownViewProps {
  markdown: string;
  onToggleCheckbox?: (lineIndex: number) => void;
  onJumpTimestamp?: (seconds: number) => void;
}

function parseTimestamp(token: string): number | null {
  const m = /^\[(\d{1,2}):(\d{2})(?::(\d{2}))?\]$/.exec(token);
  if (!m) return null;
  if (m[3] !== undefined) {
    return Number(m[1]) * 3600 + Number(m[2]) * 60 + Number(m[3]);
  }
  return Number(m[1]) * 60 + Number(m[2]);
}

function renderInline(
  text: string,
  onJumpTimestamp?: (seconds: number) => void
) {
  const tokenRe =
    /(\*\*[^*]+\*\*|`[^`]+`|~~[^~]+~~|\*[^*]+\*|\[\d{1,2}:\d{2}(?::\d{2})?\])/g;
  const parts = text.split(tokenRe);
  return parts.map((part, idx) => {
    if (!part) return null;
    if (part.startsWith("**") && part.endsWith("**")) {
      return (
        <strong key={idx} className="font-semibold text-[var(--ink)]">
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith("`") && part.endsWith("`")) {
      return (
        <code
          key={idx}
          className="font-mono-num text-[12.5px] px-1.5 py-0.5 rounded bg-[var(--bg-active)] text-[var(--ink)]"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith("~~") && part.endsWith("~~")) {
      return (
        <del key={idx} className="text-[var(--ink-tertiary)]">
          {part.slice(2, -2)}
        </del>
      );
    }
    if (part.startsWith("*") && part.endsWith("*")) {
      return (
        <em key={idx} className="italic">
          {part.slice(1, -1)}
        </em>
      );
    }
    const secs = parseTimestamp(part);
    if (secs !== null) {
      return (
        <motion.button
          key={idx}
          whileTap={{ scale: 0.94 }}
          transition={springs.tactile}
          onClick={() => onJumpTimestamp?.(secs)}
          className="inline-flex items-center font-mono-num text-[11.5px] px-1.5 py-0.5 mx-0.5 rounded-md bg-[var(--bg-active)] text-[var(--accent-cal)] hover:brightness-110 transition cursor-pointer border border-[var(--border)]"
          title="Aller à ce moment dans la transcription"
        >
          {part.slice(1, -1)}
        </motion.button>
      );
    }
    return <span key={idx}>{part}</span>;
  });
}

export function MarkdownView({
  markdown,
  onToggleCheckbox,
  onJumpTimestamp,
}: MarkdownViewProps) {
  const lines = markdown.split("\n");

  return (
    <div className="space-y-1.5 text-[14.5px] leading-[1.7] text-[var(--ink)] select-text">
      {lines.map((line, i) => {
        const trimmed = line.trim();
        if (!trimmed) {
          return <div key={i} className="h-2" />;
        }
        if (/^---+$/.test(trimmed)) {
          return <hr key={i} className="my-4 border-t border-[var(--border)]" />;
        }
        if (trimmed.startsWith("### ")) {
          return (
            <h3
              key={i}
              className="text-[15px] font-semibold text-[var(--ink)] pt-3 pb-0.5"
            >
              {renderInline(trimmed.slice(4), onJumpTimestamp)}
            </h3>
          );
        }
        if (trimmed.startsWith("## ")) {
          return (
            <h2
              key={i}
              className="font-editorial text-[19px] font-semibold text-[var(--ink)] pt-4 pb-1"
            >
              {renderInline(trimmed.slice(3), onJumpTimestamp)}
            </h2>
          );
        }
        if (trimmed.startsWith("# ")) {
          return (
            <h1
              key={i}
              className="font-editorial text-[23px] font-semibold text-[var(--ink)] pt-4 pb-1"
            >
              {renderInline(trimmed.slice(2), onJumpTimestamp)}
            </h1>
          );
        }
        if (trimmed.startsWith("> ")) {
          return (
            <blockquote
              key={i}
              className="border-l-2 border-[var(--border-strong)] pl-3.5 py-0.5 my-1 text-[var(--ink-secondary)] italic"
            >
              {renderInline(trimmed.slice(2), onJumpTimestamp)}
            </blockquote>
          );
        }
        const task = /^[-*+]\s+\[([ xX])\]\s+(.*)$/.exec(trimmed);
        if (task) {
          const checked = task[1].toLowerCase() === "x";
          return (
            <div key={i} className="flex items-start gap-2.5 py-0.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.84 }}
                transition={springs.tactile}
                onClick={() => onToggleCheckbox?.(i)}
                className={`mt-[4px] w-4 h-4 rounded-[4px] border flex items-center justify-center shrink-0 transition-colors cursor-pointer ${
                  checked
                    ? "bg-[var(--accent-green)] border-[var(--accent-green)] text-[#19211b]"
                    : "border-[var(--border-strong)] bg-transparent hover:border-[var(--ink-secondary)]"
                }`}
              >
                {checked && (
                  <motion.span
                    initial={{ scale: 0.4, opacity: 0 }}
                    animate={{ scale: 1, opacity: 1 }}
                    transition={springs.tactile}
                  >
                    <Check className="w-3 h-3 stroke-[3]" />
                  </motion.span>
                )}
              </motion.button>
              <span
                className={
                  checked
                    ? "line-through text-[var(--ink-tertiary)] transition-colors"
                    : "text-[var(--ink)]"
                }
              >
                {renderInline(task[2], onJumpTimestamp)}
              </span>
            </div>
          );
        }
        const bullet = /^[-*+]\s+(.*)$/.exec(trimmed);
        if (bullet) {
          return (
            <div key={i} className="flex items-start gap-2.5 pl-1">
              <span className="mt-[10px] w-1.5 h-1.5 rounded-full bg-[var(--ink-tertiary)] shrink-0" />
              <span>{renderInline(bullet[1], onJumpTimestamp)}</span>
            </div>
          );
        }
        const ordered = /^(\d+)\.\s+(.*)$/.exec(trimmed);
        if (ordered) {
          return (
            <div key={i} className="flex items-start gap-2 pl-1">
              <span className="font-mono-num text-[12.5px] text-[var(--ink-tertiary)] mt-[2px] min-w-[18px]">
                {ordered[1]}.
              </span>
              <span>{renderInline(ordered[2], onJumpTimestamp)}</span>
            </div>
          );
        }
        return (
          <p key={i} className="text-[var(--ink)]">
            {renderInline(trimmed, onJumpTimestamp)}
          </p>
        );
      })}
    </div>
  );
}
