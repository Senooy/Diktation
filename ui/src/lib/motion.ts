import type { Transition } from "motion/react";

/** Courbes physiques calibrées — réactives et sans latence entre écrans. */
export const springs = {
  /** Micro-glissement d'entrée instantané pour les changements d'écran / onglet. */
  page: { duration: 0.09, ease: [0.22, 1, 0.36, 1] } as Transition,
  snappy: { type: "spring", stiffness: 580, damping: 38, mass: 0.65 } as Transition,
  gentle: { type: "spring", stiffness: 460, damping: 34, mass: 0.75 } as Transition,
  tactile: { type: "spring", stiffness: 620, damping: 34, mass: 0.6 } as Transition,
  modal: { type: "spring", stiffness: 500, damping: 34, mass: 0.75 } as Transition,
  hover: { duration: 0.11, ease: [0.22, 1, 0.36, 1] } as Transition,
};
