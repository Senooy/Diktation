import { useEffect, useState } from "react";
import { motion } from "motion/react";
import {
  formatDuration,
  getMeetingLevel,
  getState,
  onStateChanged,
  showMainWindow,
} from "../lib/bridge";
import { springs } from "../lib/motion";

export function FloatingNub() {
  const [secs, setSecs] = useState(0);
  const [level, setLevel] = useState(0);

  useEffect(() => {
    document.documentElement.classList.add("transparent-window");
    document.body.classList.add("transparent-window");
    const refresh = async () => {
      const s = await getState();
      if (s) setSecs(s.meetings.elapsed);
    };
    void refresh();
    let unlisten: (() => void) | undefined;
    void onStateChanged(() => void refresh()).then((fn) => {
      unlisten = fn;
    });
    const timer = window.setInterval(async () => {
      try {
        setLevel(await getMeetingLevel());
      } catch {
        // ignore
      }
    }, 100);
    return () => {
      unlisten?.();
      window.clearInterval(timer);
    };
  }, []);

  return (
    <div className="w-full h-full flex items-center justify-center bg-transparent">
      <motion.button
        whileHover={{ scale: 1.02 }}
        whileTap={{ scale: 0.96 }}
        transition={springs.tactile}
        onClick={() => void showMainWindow()}
        className="h-[38px] px-3.5 rounded-full bg-[#242423]/96 border border-white/14 flex items-center gap-2.5 cursor-pointer"
        style={{ boxShadow: "0 6px 18px rgba(0, 0, 0, 0.45)" }}
      >
        <span className="w-2 h-2 rounded-full bg-[#e06c65] animate-pulse" />
        <span className="text-[12px] font-medium text-[#ecece9]">Écoute</span>
        <span className="flex items-end gap-[2px] h-3">
          {[0.6, 1, 0.75, 0.5].map((m, i) => (
            <span
              key={i}
              className="w-[2px] rounded-full bg-[#6ec487] transition-all duration-75"
              style={{ height: `${Math.max(3, Math.min(12, level * 14 * m))}px` }}
            />
          ))}
        </span>
        <span className="font-mono-num text-[11.5px] text-[#a7a7a3]">
          {formatDuration(secs)}
        </span>
      </motion.button>
    </div>
  );
}
