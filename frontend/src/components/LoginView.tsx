import { ArrowLeft, ArrowRight, CheckCircle2, Eye, EyeOff, KeyRound, Lock, MapPin, Moon, ShieldCheck, Sun, User } from "lucide-react";
import { motion } from "motion/react";
import { useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import "@/components/block/dashboard-shell.css";
import { loginVillage } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { VillageInfo, VillageUser } from "@/types/membadu";

const DEFAULT_PASSWORDS: Record<string, string> = {
  thirumanagalam: "Aavin@Thm2026",
  melur: "Aavin@Mlr2026",
  usilampatti: "Aavin@Usl2026",
  chelampatti: "Aavin@Clp2026",
  vadipati: "Aavin@Vdp2026",
};

export function LoginView({
  villages,
  initialVillageId,
  isDark,
  onToggleDark,
  onBackToHome,
  onSuccess,
}: {
  villages: VillageInfo[];
  initialVillageId?: string;
  isDark: boolean;
  onToggleDark: () => void;
  onBackToHome?: () => void;
  onSuccess: (token: string, user: VillageUser) => void;
}) {
  const [username, setUsername] = useState(initialVillageId || "thirumanagalam");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showHelper, setShowHelper] = useState(false);

  const selectedVillage = villages.find((v) => v.default_username === username.trim().toLowerCase());

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      const res = await loginVillage(username.trim(), password);
      onSuccess(res.token, res.user);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Authentication failed");
    } finally {
      setLoading(false);
    }
  };

  const handleSelectVillage = (village: VillageInfo, fillPassword = false) => {
    setUsername(village.default_username);
    if (fillPassword) {
      setPassword(DEFAULT_PASSWORDS[village.id] ?? "");
    }
    setError(null);
  };

  return (
    <div
      className={cn(
        "obsidian-dashboard-shell flex min-h-dvh flex-col bg-(--obsidian-dashboard-shell-background) text-(--obsidian-dashboard-shell-foreground)",
        isDark && "dark",
      )}
    >
      {/* Top hairline bar matching ObsidianUI header cadence */}
      <header className="flex h-14 shrink-0 items-center justify-between border-b border-(--obsidian-dashboard-shell-border) px-4 sm:px-6">
        <div className="flex items-center gap-3">
          {onBackToHome && (
            <DashboardButton variant="secondary" size="sm" onClick={onBackToHome} aria-label="Back to overview">
              <ArrowLeft aria-hidden />
              <span className="hidden sm:inline">Overview</span>
            </DashboardButton>
          )}
          <div className="flex size-9 shrink-0 items-center justify-center">
            <img src="/branding/aavin-membadu-logo.png" alt="Aavin Membadu Logo" className="size-full object-contain" />
          </div>
          <div className="flex flex-col">
            <span className="text-sm font-medium leading-none tracking-[-0.01em]">Aavin Membadu</span>
            <span className="mt-1 text-[11px] leading-none text-(--obsidian-dashboard-shell-text-subtle)">
              Aavin Madurai · Village Database Maintainer
            </span>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <span className="hidden items-center gap-1.5 rounded-md border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-2 py-1 text-[11px] text-(--obsidian-dashboard-shell-text-muted) sm:inline-flex">
            <ShieldCheck className="size-3 text-(--obsidian-dashboard-shell-success)" />
            5 Isolated Village Societies
          </span>
          <DashboardButton variant="secondary" size="icon" aria-label="Toggle theme" onClick={onToggleDark}>
            {isDark ? <Sun aria-hidden /> : <Moon aria-hidden />}
          </DashboardButton>
        </div>
      </header>

      <main className="flex flex-1 items-center justify-center p-4 sm:p-8">
        <motion.div
          initial={{ opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.24, ease: [0.25, 1, 0.5, 1] }}
          className="grid w-full max-w-5xl overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-border) gap-px shadow-(--obsidian-dashboard-shell-menu-shadow) md:grid-cols-12"
        >
          {/* Left branding & village switcher pane */}
          <div className="flex flex-col justify-between bg-(--obsidian-dashboard-shell-background) p-6 sm:p-7 md:col-span-6">
            <div>
              <div className="relative flex flex-col items-center rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/35 px-5 py-6 text-center overflow-hidden">
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-0 bg-[radial-gradient(circle_at_50%_38%,rgba(39,142,205,0.16),rgba(129,191,65,0.08)_48%,transparent_72%)]"
                />
                <div className="relative flex size-44 items-center justify-center sm:size-52 md:size-56">
                  <img
                    src="/branding/aavin-membadu-logo.png"
                    alt="Aavin Membadu Madurai Logo"
                    className="size-full object-contain drop-shadow-[0_12px_28px_rgba(39,142,205,0.22)]"
                  />
                </div>
                <div className="relative mt-4 flex flex-col items-center">
                  <span className="inline-flex items-center gap-1 rounded-md border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-background) px-2.5 py-0.5 text-[11px] font-medium text-(--obsidian-dashboard-shell-text-muted)">
                    மதுரை ஆவின் மேம்பாடு
                  </span>
                  <h1 className="mt-2 text-lg font-semibold tracking-[-0.015em]">Aavin Membadu · Madurai</h1>
                  <p className="mt-1 max-w-sm text-xs leading-relaxed text-(--obsidian-dashboard-shell-text-subtle)">
                    Unified 30-parameter member &amp; dairy services database for Madurai Milk Producers Union.
                  </p>
                </div>
              </div>

              <div className="mt-6">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[11px] font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
                    Select Village Society
                  </span>
                  <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Dedicated Login Required</span>
                </div>
                <div className="grid grid-cols-1 gap-1.5">
                  {villages.map((v) => {
                    const active = username.trim().toLowerCase() === v.default_username;
                    return (
                      <button
                        key={v.id}
                        type="button"
                        onClick={() => handleSelectVillage(v, false)}
                        className={cn(
                          "flex cursor-pointer items-center justify-between rounded-lg border px-3 py-2 text-left transition-colors duration-150 outline-none focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)",
                          active
                            ? "border-(--obsidian-dashboard-shell-accent) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-accent)_8%,transparent)] text-(--obsidian-dashboard-shell-foreground)"
                            : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-control) text-(--obsidian-dashboard-shell-text-muted) hover:bg-(--obsidian-dashboard-shell-hover) hover:text-(--obsidian-dashboard-shell-foreground)",
                        )}
                      >
                        <span className="flex items-center gap-2.5">
                          <MapPin
                            className={cn(
                              "size-3.5 shrink-0",
                              active ? "text-(--obsidian-dashboard-shell-accent)" : "text-(--obsidian-dashboard-shell-text-subtle)",
                            )}
                          />
                          <span className="text-xs font-medium">{v.name}</span>
                          <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{v.tamil_name}</span>
                        </span>
                        <span className="font-mono text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{v.society_code}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            <div className="mt-6 border-t border-(--obsidian-dashboard-shell-border) pt-4 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Each village accesses only its own segregated MongoDB member register (Columns 1–30), analytics &amp; Excel consolidation tools.
            </div>
          </div>

          {/* Right login form pane */}
          <div className="flex flex-col justify-between bg-(--obsidian-dashboard-shell-background) p-6 md:col-span-6">
            <div>
              <div className="mb-5">
                <h2 className="text-base font-medium">Village Sign In</h2>
                <p className="mt-1 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
                  {selectedVillage
                    ? `Sign in to ${selectedVillage.name} (${selectedVillage.society_code}) records`
                    : "Enter your dedicated village Login ID and password"}
                </p>
              </div>

              <form onSubmit={handleSubmit} className="flex flex-col gap-4">
                <div className="flex flex-col gap-1.5">
                  <label htmlFor="village-login-id" className="text-xs font-medium text-(--obsidian-dashboard-shell-text-muted)">
                    Village Login ID
                  </label>
                  <div className="relative">
                    <User className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)" />
                    <input
                      id="village-login-id"
                      type="text"
                      autoComplete="username"
                      value={username}
                      onChange={(e) => setUsername(e.target.value)}
                      placeholder="e.g. thirumanagalam"
                      required
                      className="h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-3 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                    />
                  </div>
                </div>

                <div className="flex flex-col gap-1.5">
                  <label htmlFor="village-password" className="text-xs font-medium text-(--obsidian-dashboard-shell-text-muted)">
                    Password
                  </label>
                  <div className="relative">
                    <Lock className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)" />
                    <input
                      id="village-password"
                      type={showPassword ? "text" : "password"}
                      autoComplete="current-password"
                      value={password}
                      onChange={(e) => setPassword(e.target.value)}
                      placeholder="Enter village password"
                      required
                      className="h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-9 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                    />
                    <button
                      type="button"
                      onClick={() => setShowPassword((v) => !v)}
                      aria-label={showPassword ? "Hide password" : "Show password"}
                      className="absolute right-2 top-1/2 -translate-y-1/2 cursor-pointer rounded p-1 text-(--obsidian-dashboard-shell-text-subtle) hover:text-(--obsidian-dashboard-shell-foreground)"
                    >
                      {showPassword ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />}
                    </button>
                  </div>
                </div>

                {error && (
                  <div
                    role="alert"
                    className="rounded-md border border-(--obsidian-dashboard-shell-danger) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-danger)_10%,transparent)] px-3 py-2 text-xs text-(--obsidian-dashboard-shell-danger)"
                  >
                    {error}
                  </div>
                )}

                <DashboardButton type="submit" variant="primary" size="md" disabled={loading} className="mt-1 w-full">
                  {loading ? "Signing in..." : "Access Village Database"}
                  <ArrowRight aria-hidden className="size-3.5" />
                </DashboardButton>
              </form>
            </div>

            <div className="mt-6 rounded-lg border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/50 p-3">
              <button
                type="button"
                onClick={() => setShowHelper((s) => !s)}
                className="flex w-full cursor-pointer items-center justify-between text-xs font-medium text-(--obsidian-dashboard-shell-text-muted)"
              >
                <span className="flex items-center gap-1.5">
                  <KeyRound className="size-3.5 text-(--obsidian-dashboard-shell-accent)" />
                  Seeded Village Credentials Reference
                </span>
                <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{showHelper ? "Hide" : "Show"}</span>
              </button>
              {showHelper && (
                <div className="mt-2.5 flex flex-col gap-1 border-t border-(--obsidian-dashboard-shell-border) pt-2.5">
                  {villages.map((v) => {
                    const pwd = DEFAULT_PASSWORDS[v.id] ?? "";
                    const isFilled = username === v.default_username && password === pwd;
                    return (
                      <div key={v.id} className="flex items-center justify-between gap-2 text-[11px]">
                        <div className="min-w-0 truncate">
                          <span className="font-medium text-(--obsidian-dashboard-shell-foreground)">{v.name}: </span>
                          <code className="font-mono text-(--obsidian-dashboard-shell-text-muted)">{v.default_username}</code>
                          <span className="text-(--obsidian-dashboard-shell-text-subtle)"> / </span>
                          <code className="font-mono text-(--obsidian-dashboard-shell-text-muted)">{pwd}</code>
                        </div>
                        <button
                          type="button"
                          onClick={() => handleSelectVillage(v, true)}
                          className="inline-flex shrink-0 cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium text-(--obsidian-dashboard-shell-accent) hover:bg-(--obsidian-dashboard-shell-hover)"
                        >
                          {isFilled ? (
                            <>
                              <CheckCircle2 className="size-3" /> Filled
                            </>
                          ) : (
                            "Auto-fill"
                          )}
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        </motion.div>
      </main>
    </div>
  );
}
