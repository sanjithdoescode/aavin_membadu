import { CheckCircle2, PauseCircle, Plus, Sparkles, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { createScheme, deleteScheme, fetchSchemes, updateScheme } from "@/lib/api";
import { CATEGORY_COLORS, type ColumnMeta, type CustomScheme, type VillageUser } from "@/types/membadu";

const CATEGORIES = [
  "Loans & Financial",
  "Procurement & Quality",
  "Feed & Fodder",
  "Veterinary & Breeding",
  "Infrastructure & Equipment",
  "Insurance & Welfare",
  "Training & Programs",
  "Other / Custom",
];

export function SchemesManagerView({
  user,
  onSchemesChanged,
  onToast,
}: {
  user: VillageUser;
  onSchemesChanged: () => void;
  onToast: (msg: string) => void;
}) {
  const isAdmin = user.role === "admin";
  const [coreServices, setCoreServices] = useState<ColumnMeta[]>([]);
  const [customSchemes, setCustomSchemes] = useState<CustomScheme[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [code, setCode] = useState("");
  const [label, setLabel] = useState("");
  const [tamilLabel, setTamilLabel] = useState("");
  const [category, setCategory] = useState("Other / Custom");
  const [effectiveFrom, setEffectiveFrom] = useState("2026-04-01");
  const [description, setDescription] = useState("");
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetchSchemes();
      setCoreServices(res.core_services);
      setCustomSchemes(res.custom_schemes);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load schemes");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const run = async () => {
      try {
        const res = await fetchSchemes();
        if (!cancelled) {
          setCoreServices(res.core_services);
          setCustomSchemes(res.custom_schemes);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load schemes");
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
      const created = await createScheme({
        code: code.trim(),
        label: label.trim(),
        tamil_label: tamilLabel.trim(),
        category,
        description: description.trim(),
        effective_from: effectiveFrom,
      });
      setCode("");
      setLabel("");
      setTamilLabel("");
      setDescription("");
      onToast(`Added dynamic scheme '${created.label}' (${created.code})`);
      await load();
      onSchemesChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create custom scheme");
    } finally {
      setSaving(false);
    }
  };

  const toggleActive = async (scheme: CustomScheme) => {
    setError(null);
    try {
      await updateScheme(scheme.id, {
        label: scheme.label,
        tamil_label: scheme.tamil_label,
        category: scheme.category,
        description: scheme.description,
        effective_from: scheme.effective_from,
        active: !scheme.active,
      });
      onToast(`${scheme.label} marked ${!scheme.active ? "active" : "paused"}`);
      await load();
      onSchemesChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update scheme");
    }
  };

  const handleDelete = async (scheme: CustomScheme) => {
    setError(null);
    try {
      await deleteScheme(scheme.id);
      onToast(`Deleted custom scheme '${scheme.label}'`);
      await load();
      onSchemesChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete scheme");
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

      {isAdmin && (
        <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
          <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
            <div>
              <h2 className="text-xs font-medium">Create Dynamic Custom Scheme</h2>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                Dynamic schemes appear immediately in Producer Entry Forms, Analytics, and Excel/CSV/PDF exports.
              </p>
            </div>
            <Sparkles className="size-4 text-[#278ecd]" />
          </div>

          <form onSubmit={handleCreate} className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2 lg:grid-cols-6">
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Scheme Code</span>
              <input required value={code} onChange={(e) => setCode(e.target.value)} placeholder="e.g. CS-33" className={ctrlClass} />
            </label>
            <label className="flex flex-col gap-1 text-xs lg:col-span-2">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">English Scheme Name</span>
              <input required value={label} onChange={(e) => setLabel(e.target.value)} placeholder="e.g. Clean Milk Vessel Grant" className={ctrlClass} />
            </label>
            <label className="flex flex-col gap-1 text-xs lg:col-span-2">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Tamil Label (Optional)</span>
              <input value={tamilLabel} onChange={(e) => setTamilLabel(e.target.value)} placeholder="தூய பால் பாத்திர உதவி" className={ctrlClass} />
            </label>
            <label className="flex flex-col gap-1 text-xs">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Effective From</span>
              <input type="date" value={effectiveFrom} onChange={(e) => setEffectiveFrom(e.target.value)} className={ctrlClass} />
            </label>
            <label className="flex flex-col gap-1 text-xs lg:col-span-2">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Category</span>
              <select value={category} onChange={(e) => setCategory(e.target.value)} className={ctrlClass}>
                {CATEGORIES.map((c) => (
                  <option key={c} value={c}>{c}</option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-xs lg:col-span-3">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">Description</span>
              <input value={description} onChange={(e) => setDescription(e.target.value)} placeholder="Short benefit notes or eligibility" className={ctrlClass} />
            </label>
            <div className="flex items-end">
              <DashboardButton type="submit" variant="primary" size="sm" disabled={saving} className="w-full">
                <Plus aria-hidden />
                {saving ? "Adding..." : "Add Scheme"}
              </DashboardButton>
            </div>
          </form>
        </section>
      )}

      {/* Custom Schemes List */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
          <div>
            <h2 className="text-xs font-medium">Dynamic Custom Schemes ({customSchemes.length})</h2>
            <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Runtime-extensible schemes tracked beyond Columns 7–30.
            </p>
          </div>
          {!isAdmin && (
            <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Managed by Union Administrator
            </span>
          )}
        </div>

        <div className="overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-(--obsidian-dashboard-shell-border) text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                <th className="px-4 py-2.5 font-normal">Code</th>
                <th className="px-4 py-2.5 font-normal">Scheme Name</th>
                <th className="px-4 py-2.5 font-normal">Tamil Label</th>
                <th className="px-4 py-2.5 font-normal">Category</th>
                <th className="px-4 py-2.5 font-normal">Effective</th>
                <th className="px-4 py-2.5 font-normal">Status</th>
                {isAdmin && <th className="px-4 py-2.5 text-right font-normal">Actions</th>}
              </tr>
            </thead>
            <tbody className="divide-y divide-(--obsidian-dashboard-shell-border)">
              {loading && customSchemes.length === 0 ? (
                <tr>
                  <td colSpan={isAdmin ? 7 : 6} className="px-4 py-6 text-center text-(--obsidian-dashboard-shell-text-subtle)">
                    Loading custom schemes...
                  </td>
                </tr>
              ) : customSchemes.length === 0 ? (
                <tr>
                  <td colSpan={isAdmin ? 7 : 6} className="px-4 py-6 text-center text-(--obsidian-dashboard-shell-text-subtle)">
                    No custom schemes defined yet.
                  </td>
                </tr>
              ) : (
                customSchemes.map((cs) => (
                  <tr key={cs.id} className="hover:bg-(--obsidian-dashboard-shell-hover)">
                    <td className="px-4 py-2.5 font-mono text-[11px] font-medium text-[#278ecd]">{cs.code}</td>
                    <td className="px-4 py-2.5">
                      <div className="font-medium">{cs.label}</div>
                      {cs.description && <div className="text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">{cs.description}</div>}
                    </td>
                    <td className="px-4 py-2.5 text-(--obsidian-dashboard-shell-text-muted)">{cs.tamil_label || "—"}</td>
                    <td className="px-4 py-2.5">
                      <span className="inline-flex items-center gap-1.5 text-[11px]">
                        <span className="size-1.5 rounded-full" style={{ backgroundColor: CATEGORY_COLORS[cs.category] ?? "#737373" }} />
                        {cs.category}
                      </span>
                    </td>
                    <td className="px-4 py-2.5 font-mono text-[11px] tabular-nums">{cs.effective_from || "—"}</td>
                    <td className="px-4 py-2.5">
                      <span
                        className={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium ${
                          cs.active
                            ? "bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-success)_14%,transparent)] text-(--obsidian-dashboard-shell-success)"
                            : "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-text-subtle)"
                        }`}
                      >
                        {cs.active ? <CheckCircle2 className="size-3" /> : <PauseCircle className="size-3" />}
                        {cs.active ? "Active" : "Paused"}
                      </span>
                    </td>
                    {isAdmin && (
                      <td className="px-4 py-2.5 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          <DashboardButton variant="secondary" size="sm" onClick={() => void toggleActive(cs)}>
                            {cs.active ? "Pause" : "Activate"}
                          </DashboardButton>
                          <DashboardButton
                            variant="ghost"
                            size="icon"
                            aria-label={`Delete ${cs.label}`}
                            className="text-(--obsidian-dashboard-shell-danger)"
                            onClick={() => void handleDelete(cs)}
                          >
                            <Trash2 className="size-3.5" />
                          </DashboardButton>
                        </div>
                      </td>
                    )}
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>

      {/* Core 24 Services Reference */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3 text-xs font-medium">
          Core Register Services (Columns 7–30 · Built-in)
        </div>
        <div className="grid grid-cols-1 gap-px bg-(--obsidian-dashboard-shell-border) sm:grid-cols-2 lg:grid-cols-4">
          {coreServices.map((c) => (
            <div key={c.key} className="bg-(--obsidian-dashboard-shell-background) p-3">
              <div className="flex items-center gap-1.5">
                <span className="size-1.5 rounded-full" style={{ backgroundColor: CATEGORY_COLORS[c.category] ?? "#278ecd" }} />
                <span className="font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">Col {c.column_no}</span>
              </div>
              <div className="mt-1 text-xs font-medium">{c.label}</div>
              <div className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{c.tamil_label}</div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}

const ctrlClass =
  "h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)";
