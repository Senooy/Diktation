import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { Loader2 } from "lucide-react";
import type { PillState } from "../lib/types";
import { formatDuration, onPillEvent } from "../lib/bridge";
import { springs } from "../lib/motion";

export function FloatingPill() {
  const [pill, setPill] = useState<PillState>({
    visible: true,
    mode: "listening",
    hands_free: false,
    command: false,
    secs: 0,
    message: "",
    levels: Array(14).fill(0.15),
    bundle_id: "",
  });

  useEffect(() => {
    document.documentElement.classList.add("transparent-window");
    document.body.classList.add("transparent-window");
    let unlisten: (() => void) | undefined;
    void onPillEvent((p) => setPill(p)).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  return (
    <div className="w-full h-full flex items-center justify-center bg-transparent">
      <motion.div
        initial={{ opacity: 0, scale: 0.92 }}
        animate={{ opacity: 1, scale: 1 }}
        transition={springs.snappy}
        className="h-[42px] px-4 rounded-full bg-[#242423]/96 border border-white/14 flex items-center gap-3"
        style={{ boxShadow: "0 6px 18px rgba(0, 0, 0, 0.45)" }}
      >
        {pill.mode === "listening" && (
          <>
            <span
              className={`w-2.5 h-2.5 rounded-full ${
                pill.command ? "bg-[#9bc0e3]" : "bg-[#6ec487]"
              } animate-pulse`}
            />
            <div className="flex items-center gap-[2.5px] h-5">
              {(pill.levels.slice(0, 12) || []).map((lvl, idx) => (
                <span
                  key={idx}
                  className="w-[2.5px] rounded-full bg-[#ecece9]/90 transition-all duration-75"
                  style={{
                    height: `${Math.max(4, Math.min(20, 4 + lvl * 18))}px`,
                  }}
                />
              ))}
            </div>
            <span className="font-mono-num text-[12px] text-[#a7a7a3]">
              {formatDuration(pill.secs)}
            </span>
          </>
        )}

        {pill.mode === "transcribing" && (
          <>
            <Loader2 className="w-4 h-4 text-[#ecece9] animate-spin" />
            <span className="text-[12.5px] font-medium text-[#ecece9]">
              Transcription…
            </span>
          </>
        )}

        {pill.mode === "message" && (
          <span className="text-[12.5px] text-[#ecece9] truncate max-w-[220px]">
            {pill.message}
          </span>
        )}
      </motion.div>
    </div>
  );
}
