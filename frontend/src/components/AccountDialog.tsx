import { KeyRound, ShieldCheck } from "lucide-react";
import { useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { ShellDialog } from "@/components/shared/ObsidianPrimitives";
import { changePassword } from "@/lib/api";
import type { VillageUser } from "@/types/membadu";

export function AccountDialog({
  open,
  onClose,
  isDark,
  user,
  onSuccessMessage,
}: {
  open: boolean;
  onClose: () => void;
  isDark: boolean;
  user: VillageUser;
  onSuccessMessage: (msg: string) => void;
}) {
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (newPassword.length < 8) {
      setError("New password must be at least 8 characters.");
      return;
    }
    if (newPassword !== confirmPassword) {
      setError("New password and confirmation do not match.");
      return;
    }

    setSaving(true);
    try {
      const res = await changePassword(currentPassword, newPassword);
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
      onSuccessMessage(res.message);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update password");
    } finally {
      setSaving(false);
    }
  };

  return (
    <ShellDialog
      open={open}
      onClose={onClose}
      isDark={isDark}
      maxWidth="max-w-md"
      title="Village Society Account"
      subtitle={`${user.village_name} (${user.society_code})`}
    >
      <div className="flex flex-col gap-5 p-5">
        <div className="flex items-center gap-3 rounded-lg border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 p-3">
          <div className="flex size-12 shrink-0 items-center justify-center">
            <img src="/branding/aavin-membadu-logo.png" alt="Aavin Membadu Madurai" className="size-full object-contain" />
          </div>
          <div className="min-w-0">
            <div className="text-xs font-medium">{user.village_name} ({user.village_name_tamil})</div>
            <div className="mt-0.5 font-mono text-[11px] text-(--obsidian-dashboard-shell-text-muted)">
              Login ID: {user.username} · {user.society_code}
            </div>
            <div className="mt-1 inline-flex items-center gap-1 text-[11px] text-(--obsidian-dashboard-shell-success)">
              <ShieldCheck className="size-3" />
              Isolated MongoDB Collection: records_{user.village_id}
            </div>
          </div>
        </div>

        <form onSubmit={handleSubmit} className="flex flex-col gap-3">
          <div className="flex items-center gap-1.5 text-xs font-medium">
            <KeyRound className="size-3.5 text-(--obsidian-dashboard-shell-accent)" />
            Change Village Password
          </div>

          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">Current Password</span>
            <input
              type="password"
              required
              value={currentPassword}
              onChange={(e) => setCurrentPassword(e.target.value)}
              className="h-8 rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
            />
          </label>

          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">New Password (min 8 chars)</span>
            <input
              type="password"
              required
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              className="h-8 rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
            />
          </label>

          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">Confirm New Password</span>
            <input
              type="password"
              required
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.target.value)}
              className="h-8 rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
            />
          </label>

          {error && (
            <div className="rounded-md border border-(--obsidian-dashboard-shell-danger) px-2.5 py-1.5 text-xs text-(--obsidian-dashboard-shell-danger)">
              {error}
            </div>
          )}

          <div className="mt-2 flex justify-end gap-2">
            <DashboardButton type="button" variant="secondary" size="sm" onClick={onClose}>
              Close
            </DashboardButton>
            <DashboardButton type="submit" variant="primary" size="sm" disabled={saving}>
              {saving ? "Updating..." : "Update Password"}
            </DashboardButton>
          </div>
        </form>
      </div>
    </ShellDialog>
  );
}
