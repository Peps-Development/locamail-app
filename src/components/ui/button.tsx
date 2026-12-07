import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";

import { cn } from "@/lib/utils";

/**
 * Action (primitive 1, `outputs/5-design/design-system.md` § Components) :
 * 44 px, 12 px de rayon, libellé 16 px semi-gras. Une seule action `default`
 * (`--action` : terre cuite en Clair/Sombre, orange de la charte en Peps) par vue ; le focus clavier est l'anneau global de `index.css`.
 * Rayons, contour et survol passent par des jetons de rôle (`--radius-button`,
 * `--line`, `--hover`, LOT-29) : identiques à avant en Clair et Sombre, pilule à
 * contour prune de 2 px en Peps.
 */
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-[var(--radius-button)] border border-transparent text-base font-semibold leading-tight transition-colors duration-150 disabled:cursor-not-allowed disabled:opacity-60 [&_svg]:pointer-events-none [&_svg]:size-5 [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default: "bg-action text-action-foreground shadow-xs enabled:hover:bg-action-hover",
        outline:
          "border-[length:var(--control-border-width)] border-line bg-card text-foreground shadow-xs enabled:hover:bg-hover",
        ghost: "bg-transparent text-foreground enabled:hover:bg-hover",
        link: "min-h-0 rounded-none p-0 text-primary-ink underline underline-offset-4 hover:text-foreground",
        "destructive-outline":
          "border-[length:var(--control-border-width)] border-line bg-card text-destructive shadow-xs enabled:hover:bg-hover",
        destructive: "bg-danger text-danger-foreground shadow-xs enabled:hover:brightness-90",
      },
      size: {
        default: "min-h-11 px-5",
        sm: "min-h-9 rounded-[var(--radius-button-sm)] px-3 text-sm [&_svg]:size-4",
        lg: "min-h-14 px-7 text-lg",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  },
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>, VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, ...props }, ref) => {
    const Comp = asChild ? Slot : "button";
    return (
      <Comp className={cn(buttonVariants({ variant, size, className }))} ref={ref} {...props} />
    );
  },
);
Button.displayName = "Button";

export { Button, buttonVariants };
