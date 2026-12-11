import { ShieldCheck, Trash2, UserPlus } from "lucide-react";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { createUser, deleteUser, fetchUsers, updateUserStatus } from "@/lib/api";
import type { MilkSocietyInfo, UserRole, VillageInfo, VillageUser } from "@/types/membadu";

export function UsersManagerView({
  currentUser,
  villages,
  societies,
  onToast,
}: {
  currentUser: VillageUser;
  villages: VillageInfo[];
  societies: MilkSocietyInfo[];
  onToast: (msg: string) => void;
}) {
  const [users, setUsers] = useState<VillageUser[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [role, setRole] = useState<UserRole>("village_user");
  const [villageId, setVillageId] = useState(villages[0]?.id ?? "thirumanagalam");
  const [societyId, setSocietyId] = useState("");
  const [saving, setSaving] = useState(false);

  const villageSocieties = societies.filter((s) => s.village_id === villageId);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setUsers(await fetchUsers());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load users");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const run = async () => {
      try {
        const data = await fetchUsers();
        if (!cancelled) {
          setUsers(data);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load users");
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    };
    void run();
    return () => {
      cancelled = true;
    };
  }, []);

  const handleCreate = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setSaving(true);
    try {
      const created = await createUser({
        username: username.trim(),
        password,
        role,
        village_id: role === "admin" ? undefined : villageId,
        society_id: role === "society_user" ? societyId || villageSocieties[0]?.society_id : undefined,
      });
      setUsername("");
      setPassword("");
      onToast(`Created ${created.role} account '${created.username}'`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create user");
    } finally {
      setSaving(false);
    }
  };

  const toggleStatus = async (u: VillageUser) => {
    setError(null);
    try {
      await updateUserStatus(u.id, !u.active);
      onToast(`${u.username} ${!u.active ? "activated" : "deactivated"}`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update user");
    }
  };

  const handleDelete = async (u: VillageUser) => {
    setError(null);
    try {
      await deleteUser(u.id);
      onToast(`Deleted user '${u.username}'`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete user");
    }
  };

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-5 p-4 sm:p-6">
      {error && (
        <div
          role="alert"
          className="rounded-lg border border-(--obsidian-dashboard-shell-danger) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-danger)_10%,transparent)] px-3.5 py-2.5 text-xs text-(--obsidian-dashboard-shell-danger)"
        >
          {error}
        </div>
      )}

      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
          <div>
            <h2 className="text-xs font-medium">Create Cooperative User Account</h2>
            <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Provision Union Administrators, Village Coordinators, or single Milk Society Operators.
            </p>
          </div>
          <ShieldCheck className="size-4 text-(--obsidian-dashboard-shell-success)" />
        </div>

        <form onSubmit={handleCreate} className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2 lg:grid-cols-6">
          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">Username</span>
            <input required value={username} onChange={(e) => setUsername(e.target.value)} placeholder="e.g. thm_soc1" className={ctrlClass} />
          </label>
          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">Password (min 8)</span>
            <input type="password" required minLength={8} value={password} onChange={(e) => setPassword(e.target.value)} placeholder="Strong password" className={ctrlClass} />
          </label>
          <label className="flex flex-col gap-1 text-xs">
            <span className="text-(--obsidian-dashboard-shell-text-muted)">Role</span>
            <select value={role} onChange={(e) => setRole(e.target.value as UserRole)} className={ctrlClass}>
              <option value="village_user">Village Coordinator</option>
              <option value="society_user">Milk Society Operator</option>
              <option value="admin">Union Administrator</option>
            </select>
          </label>
          {role !== "admin" && (
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Village</span>
              <select
                value={villageId}
                onChange={(e) => {
                  const vid = e.target.value;
                  setVillageId(vid);
                  const firstSoc = societies.find((s) => s.village_id === vid);
                  setSocietyId(firstSoc?.society_id ?? "");
                }}
                className={ctrlClass}
              >
                {villages.map((v) => (
                  <option key={v.id} value={v.id}>{v.name} ({v.society_code})</option>
                ))}
              </select>
            </label>
          )}
          {role === "society_user" && (
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Milk Society</span>
              <select
                value={societyId || villageSocieties[0]?.society_id || ""}
                onChange={(e) => setSocietyId(e.target.value)}
                className={ctrlClass}
              >
                {villageSocieties.map((s) => (
                  <option key={s.society_id} value={s.society_id}>
                    {s.code} · {s.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          <div className="flex items-end">
            <DashboardButton type="submit" variant="primary" size="sm" disabled={saving} className="w-full">
              <UserPlus aria-hidden />
              {saving ? "Creating..." : "Create User"}
            </DashboardButton>
          </div>
        </form>
      </section>

      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3 text-xs font-medium">
          Registered Accounts ({users.length})
        </div>
        <div className="overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-(--obsidian-dashboard-shell-border) text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                <th className="px-4 py-2.5 font-normal">Username</th>
                <th className="px-4 py-2.5 font-normal">Role</th>
                <th className="px-4 py-2.5 font-normal">Village / Scope</th>
                <th className="px-4 py-2.5 font-normal">Society Scope</th>
                <th className="px-4 py-2.5 font-normal">Status</th>
                <th className="px-4 py-2.5 text-right font-normal">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-(--obsidian-dashboard-shell-border)">
              {loading && users.length === 0 ? (
                <tr>
                  <td colSpan={6} className="px-4 py-6 text-center text-(--obsidian-dashboard-shell-text-subtle)">
                    Loading users...
                  </td>
                </tr>
              ) : (
                users.map((u) => {
                  const isSelf = u.username === currentUser.username;
                  return (
                    <tr key={u.id} className="hover:bg-(--obsidian-dashboard-shell-hover)">
                      <td className="px-4 py-2.5 font-mono font-medium">{u.username}</td>
                      <td className="px-4 py-2.5">{u.role}</td>
                      <td className="px-4 py-2.5">{u.village_name}</td>
                      <td className="px-4 py-2.5 text-(--obsidian-dashboard-shell-text-muted)">
                        {u.society_name ? `${u.society_name} (${u.society_code})` : u.society_code}
                      </td>
                      <td className="px-4 py-2.5">
                        <span
                          className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                            u.active
                              ? "bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-success)_14%,transparent)] text-(--obsidian-dashboard-shell-success)"
                              : "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-text-subtle)"
                          }`}
                        >
                          {u.active ? "Active" : "Deactivated"}
                        </span>
                      </td>
                      <td className="px-4 py-2.5 text-right">
                        {isSelf ? (
                          <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Current session</span>
                        ) : (
                          <div className="inline-flex items-center gap-1.5">
                            <DashboardButton variant="secondary" size="sm" onClick={() => void toggleStatus(u)}>
                              {u.active ? "Deactivate" : "Activate"}
                            </DashboardButton>
                            <DashboardButton
                              variant="ghost"
                              size="icon"
                              aria-label={`Delete ${u.username}`}
                              className="text-(--obsidian-dashboard-shell-danger)"
                              onClick={() => void handleDelete(u)}
                            >
                              <Trash2 className="size-3.5" />
                            </DashboardButton>
                          </div>
                        )}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}

const ctrlClass =
  "h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)";
