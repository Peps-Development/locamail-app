import { useContext, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { HeaderSlotContext } from "@/components/header-slot-context";

/** Rend `children` dans l'en-tête de l'écran (à droite du titre) quand `AppShell` le fournit, sinon sur place. */
export function HeaderActions({ children }: { children: ReactNode }) {
  const slot = useContext(HeaderSlotContext);
  return slot ? createPortal(children, slot) : <>{children}</>;
}
