import { AppDots } from "@duo-icons/react";
import { X } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useState, type ReactNode, type Ref } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { cn } from "@/lib/utils";

const EASE_OUT = [0.25, 1, 0.5, 1] as const;
const LAYER_SPRING = { type: "spring", stiffness: 560, damping: 28, mass: 0.7 } as const;

export function ShellCheckbox({
  checked,
  onChange,
  label,
  ref,
}: {
  checked: boolean;
  onChange: () => void;
  label: string;
  ref?: Ref<HTMLInputElement>;
}) {
  return (
    <span className="relative grid size-4 place-items-center">
      <input
        ref={ref}
        type="checkbox"
        checked={checked}
        onChange={onChange}
        aria-label={label}
        className="peer col-start-1 row-start-1 size-4 cursor-pointer appearance-none rounded-[5px] bg-(--obsidian-dashboard-shell-control) shadow-[0_0_0_1px_var(--obsidian-dashboard-shell-border-strong),0_1px_2px_rgb(0_0_0/0.06)] outline-none transition-[background-color,box-shadow,scale] duration-200 ease-[cubic-bezier(0.25,1,0.5,1)] [&:not(:checked,:indeterminate):hover]:shadow-[0_0_0_1px_var(--obsidian-dashboard-shell-ring),0_1px_2px_rgb(0_0_0/0.06)] focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring) focus-visible:ring-offset-1 focus-visible:ring-offset-(--obsidian-dashboard-shell-background) active:scale-[0.85] active:duration-75 checked:bg-(--obsidian-dashboard-shell-accent) checked:shadow-[0_0_0_1px_var(--obsidian-dashboard-shell-accent),inset_0_1px_0_rgb(255_255_255/0.2)] indeterminate:bg-(--obsidian-dashboard-shell-accent) indeterminate:shadow-[0_0_0_1px_var(--obsidian-dashboard-shell-accent),inset_0_1px_0_rgb(255_255_255/0.2)] motion-reduce:transition-none"
      />
      <svg
        aria-hidden
        viewBox="0 0 16 16"
        className="pointer-events-none col-start-1 row-start-1 size-4 scale-75 text-(--obsidian-dashboard-shell-accent-foreground) opacity-0 transition-[opacity,scale] duration-200 ease-[cubic-bezier(0.34,1.56,0.64,1)] peer-checked:scale-100 peer-checked:opacity-100 motion-reduce:transition-none [&>path]:[stroke-dasharray:1] [&>path]:[stroke-dashoffset:1] [&>path]:transition-[stroke-dashoffset] [&>path]:duration-200 [&>path]:delay-75 [&>path]:ease-out peer-checked:[&>path]:[stroke-dashoffset:0] motion-reduce:[&>path]:transition-none"
      >
        <path d="M4.5 8.25 7 10.5l4.5-5" pathLength={1} fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" />
      </svg>
      <span
        aria-hidden
        className="pointer-events-none col-start-1 row-start-1 h-[1.75px] w-2 scale-x-0 rounded-full bg-(--obsidian-dashboard-shell-accent-foreground) transition-[scale] duration-200 ease-[cubic-bezier(0.25,1,0.5,1)] peer-indeterminate:scale-x-100 motion-reduce:transition-none"
      />
    </span>
  );
}

export function FloatingBar({ children, className }: { children: ReactNode; className?: string }) {
  const reduceMotion = useReducedMotion();
  return (
    <motion.div
      initial={reduceMotion ? { opacity: 0 } : { opacity: 0, y: 8, scale: 0.97, filter: "blur(4px)" }}
      animate={{ opacity: 1, y: 0, scale: 1, filter: "blur(0px)" }}
      exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: 6, scale: 0.98, filter: "blur(2px)" }}
      transition={{ duration: reduceMotion ? 0 : 0.2, ease: EASE_OUT }}
      className={cn(
        "pointer-events-auto flex max-w-full items-center gap-1 overflow-x-auto rounded-xl bg-(--obsidian-dashboard-shell-menu) p-1 text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-menu-shadow) backdrop-blur-xl backdrop-saturate-150",
        className,
      )}
    >
      {children}
    </motion.div>
  );
}

export function BarDivider() {
  return <span aria-hidden className="mx-0.5 h-4 w-px shrink-0 bg-(--obsidian-dashboard-shell-border-strong)" />;
}

export function RollingCount({ value }: { value: number }) {
  const reduceMotion = useReducedMotion();
  const [shown, setShown] = useState({ value, direction: 1 });
  if (shown.value !== value) {
    setShown({ value, direction: value > shown.value ? 1 : -1 });
  }
  const { direction } = shown;

  if (reduceMotion) return <span className="font-medium">{value}</span>;
  return (
    <span className="relative inline-flex overflow-hidden align-bottom font-medium">
      <AnimatePresence mode="popLayout" initial={false} custom={direction}>
        <motion.span
          key={value}
          custom={direction}
          variants={{
            enter: (dir: number) => ({ y: dir > 0 ? "80%" : "-80%", opacity: 0 }),
            center: { y: 0, opacity: 1 },
            leave: (dir: number) => ({ y: dir > 0 ? "-80%" : "80%", opacity: 0 }),
          }}
          initial="enter"
          animate="center"
          exit="leave"
          transition={{ duration: 0.2, ease: EASE_OUT }}
        >
          {value}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}

export function StatTile({ value, label }: { value: string; label: string }) {
  return (
    <div className="flex flex-row-reverse items-center justify-end gap-2 bg-(--obsidian-dashboard-shell-sidebar) p-3">
      <dt className="text-(--obsidian-dashboard-shell-text-subtle)">{label}</dt>
      <dd className="font-semibold tabular-nums text-(--obsidian-dashboard-shell-accent-text)">{value}</dd>
    </div>
  );
}

export function EmptyState({
  title,
  detail,
  action,
  onAction,
  secondaryAction,
  onSecondaryAction,
}: {
  title: string;
  detail: string;
  action: string;
  onAction: () => void;
  secondaryAction?: string;
  onSecondaryAction?: () => void;
}) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 border-t border-(--obsidian-dashboard-shell-border) px-6 py-16 text-center">
      <span
        aria-hidden
        className="grid size-10 place-items-center rounded-xl bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-icon) shadow-(--obsidian-dashboard-shell-control-shadow)"
      >
        <AppDots size={20} />
      </span>
      <div className="flex flex-col gap-1.5">
        <p className="text-sm font-medium">{title}</p>
        <p className="max-w-md text-xs text-(--obsidian-dashboard-shell-text-subtle)">{detail}</p>
      </div>
      <div className="flex items-center gap-2">
        <DashboardButton variant="secondary" size="sm" onClick={onAction}>
          {action}
        </DashboardButton>
        {secondaryAction && onSecondaryAction && (
          <DashboardButton variant="primary" size="sm" onClick={onSecondaryAction}>
            {secondaryAction}
          </DashboardButton>
        )}
      </div>
    </div>
  );
}

export function ShellDialog({
  open,
  onClose,
  title,
  subtitle,
  isDark,
  maxWidth = "max-w-4xl",
  headerExtra,
  children,
}: {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  subtitle?: ReactNode;
  isDark: boolean;
  maxWidth?: string;
  headerExtra?: ReactNode;
  children: ReactNode;
}) {
  const reduceMotion = useReducedMotion();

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
        <div className={cn("obsidian-dashboard-shell-layer fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-6", isDark && "dark")}>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduceMotion ? 0 : 0.18, ease: EASE_OUT }}
            onClick={onClose}
            className={cn("fixed inset-0 backdrop-blur-[2px]", isDark ? "bg-black/60" : "bg-black/30")}
          />
          <motion.div
            role="dialog"
            aria-modal="true"
            initial={reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 0.96, y: 10, filter: "blur(6px)" }}
            animate={{
              opacity: 1,
              scale: 1,
              y: 0,
              filter: "blur(0px)",
              transition: reduceMotion ? { duration: 0 } : { ...LAYER_SPRING, opacity: { duration: 0.16, ease: EASE_OUT } },
            }}
            exit={reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 0.97, y: 6, filter: "blur(4px)", transition: { duration: 0.14, ease: EASE_OUT } }}
            className={cn(
              "relative z-10 flex max-h-[90dvh] w-full flex-col overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-background) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-menu-shadow)",
              maxWidth,
            )}
          >
            <div className="flex shrink-0 items-center justify-between gap-3 border-b border-(--obsidian-dashboard-shell-border) px-4 py-3 sm:px-5">
              <div className="min-w-0">
                <h2 className="truncate text-sm font-medium leading-tight">{title}</h2>
                {subtitle && <p className="mt-0.5 truncate text-xs text-(--obsidian-dashboard-shell-text-subtle)">{subtitle}</p>}
              </div>
              <div className="flex shrink-0 items-center gap-2">
                {headerExtra}
                <DashboardButton variant="ghost" size="icon" aria-label="Close dialog" onClick={onClose}>
                  <X aria-hidden />
                </DashboardButton>
              </div>
            </div>
            <div className="obsidian-dashboard-shell-scroll min-h-0 flex-1 overflow-y-auto">{children}</div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}

export function WorkspacePaneLoader({
  label = "Loading workspace...",
  fullScreen = false,
  isDark = false,
}: {
  label?: string;
  fullScreen?: boolean;
  isDark?: boolean;
}) {
  return (
    <div
      className={cn(
        "obsidian-dashboard-shell flex items-center justify-center bg-(--obsidian-dashboard-shell-background) text-xs text-(--obsidian-dashboard-shell-text-subtle)",
        fullScreen ? "h-dvh w-full" : "min-h-64 flex-1 p-6",
        isDark && "dark",
      )}
    >
      <div className="flex items-center gap-2.5 rounded-lg border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-sidebar) px-3.5 py-2 shadow-xs">
        <span className="size-2 animate-pulse rounded-full bg-(--obsidian-dashboard-shell-accent)" aria-hidden />
        <span>{label}</span>
      </div>
    </div>
  );
}
