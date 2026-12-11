import { useEffect, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { springs } from "../lib/motion";

interface FloatingModalProps {
  open: boolean;
  onClose: () => void;
  widthClass?: string;
  children: ReactNode;
}

export function FloatingModal({
  open,
  onClose,
  widthClass = "w-[540px]",
  children,
}: FloatingModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  return (
    <AnimatePresence>
      {open && (
        <div className="fixed inset-0 z-50 flex items-start justify-center pt-[12vh] px-4">
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.16 }}
            onClick={onClose}
            className="fixed inset-0 bg-black/45 backdrop-blur-[2px]"
          />
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: -8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: -4 }}
            transition={springs.modal}
            className={`relative z-10 ${widthClass} max-w-full rounded-2xl bg-[var(--bg-floating)] border border-[var(--border-strong)] overflow-hidden`}
            style={{ boxShadow: "var(--shadow-float)" }}
          >
            {children}
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
