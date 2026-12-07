import * as React from "react";

import { cn } from "@/lib/utils";

/** Champ (primitive 2) : 44 px, 12 px de rayon, contour `--input` (3:1, AC-068). */
const Input = React.forwardRef<HTMLInputElement, React.ComponentProps<"input">>(
  ({ className, type, ...props }, ref) => {
    return (
      <input
        type={type}
        className={cn(
          "flex min-h-11 w-full rounded-xl border border-input bg-card px-3.5 text-base text-foreground placeholder:text-muted-foreground aria-[invalid=true]:border-destructive focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-60",
          className,
        )}
        ref={ref}
        {...props}
      />
    );
  },
);
Input.displayName = "Input";

export { Input };
