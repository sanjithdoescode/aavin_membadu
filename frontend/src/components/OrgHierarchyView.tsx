import { Building2, Droplets, GitBranch, Layers, MapPin, Plus, Trash2, Users } from "lucide-react";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import {
  createBmc,
  createDistrict,
  createSociety,
  createUnion,
  createVillage,
  deleteBmc,
  deleteDistrict,
  deleteSociety,
  deleteUnion,
  fetchOrgHierarchy,
} from "@/lib/api";
import type { OrgHierarchyResponse, VillageUser } from "@/types/membadu";

const numFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 1 });

export function OrgHierarchyView({
  user,
  onSelectSocietyRecords,
  onOrgChanged,
  onToast,
}: {
  user: VillageUser;
  onSelectSocietyRecords: (villageId: string, societyId: string) => void;
  onOrgChanged: () => void;
  onToast: (msg: string) => void;
}) {
  const isAdmin = user.role === "admin";
  const canCreateSociety = user.role !== "society_user";

  const [hierarchy, setHierarchy] = useState<OrgHierarchyResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // New Milk Society form
  const [socVillage, setSocVillage] = useState<string>(
    user.village_id === "all" ? "thirumanagalam" : user.village_id,
  );
  const [socCode, setSocCode] = useState("");
  const [socName, setSocName] = useState("");
  const [socTamil, setSocTamil] = useState("");
  const [savingSoc, setSavingSoc] = useState(false);

  // Admin hierarchy quick forms
  const [adminTab, setAdminTab] = useState<"societies" | "villages" | "bmcs" | "unions" | "districts">("societies");
  const [distCode, setDistCode] = useState("");
  const [distName, setDistName] = useState("");
  const [distTamil, setDistTamil] = useState("");
  const [unionCode, setUnionCode] = useState("");
  const [unionName, setUnionName] = useState("");
  const [unionDistrict, setUnionDistrict] = useState("MDU");
  const [bmcCode, setBmcCode] = useState("");
  const [bmcName, setBmcName] = useState("");
  const [bmcDistrict, setBmcDistrict] = useState("MDU");
  const [bmcUnion, setBmcUnion] = useState("MDMPU");
  const [vilName, setVilName] = useState("");
  const [vilTamil, setVilTamil] = useState("");
  const [vilCode, setVilCode] = useState("");
  const [vilBmc, setVilBmc] = useState("THM-BMC");

  const applyHierarchy = useCallback((res: OrgHierarchyResponse) => {
    setHierarchy(res);
    if (res.villages.length > 0) {
      setSocVillage((cur) => (res.villages.some((v) => v.id === cur) ? cur : res.villages[0].id));
    }
    if (res.bmcs.length > 0) {
      setVilBmc((cur) => (res.bmcs.some((b) => b.code === cur) ? cur : res.bmcs[0].code));
    }
  }, []);

  const loadHierarchy = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetchOrgHierarchy();
      applyHierarchy(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load organization hierarchy");
    } finally {
      setLoading(false);
    }
  }, [applyHierarchy]);

  useEffect(() => {
    let cancelled = false;
    const run = async () => {
      try {
        const res = await fetchOrgHierarchy();
        if (!cancelled) {
          applyHierarchy(res);
          setError(null);
        }
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load organization hierarchy");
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
  }, [applyHierarchy]);

  const handleCreateSociety = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setSavingSoc(true);
    try {
      const created = await createSociety({
        village_id: isAdmin ? socVillage : user.village_id,
        code: socCode.trim(),
        name: socName.trim(),
        tamil_name: socTamil.trim(),
      });
      setSocCode("");
      setSocName("");
      setSocTamil("");
      onToast(`Added Milk Society ${created.name} (${created.code})`);
      await loadHierarchy();
      onOrgChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create milk society");
    } finally {
      setSavingSoc(false);
    }
  };

  const handleDeleteSociety = async (societyId: string, name: string) => {
    setError(null);
    try {
      await deleteSociety(societyId);
      onToast(`Removed milk society ${name}`);
      await loadHierarchy();
      onOrgChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not delete milk society");
    }
  };

  const handleAdminCreate = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    try {
      if (adminTab === "districts") {
        await createDistrict({ code: distCode, name: distName, tamil_name: distTamil });
        setDistCode("");
        setDistName("");
        setDistTamil("");
        onToast("District added");
      } else if (adminTab === "unions") {
        await createUnion({ code: unionCode, name: unionName, district_codes: [unionDistrict] });
        setUnionCode("");
        setUnionName("");
        onToast("Union added");
      } else if (adminTab === "bmcs") {
        await createBmc({ code: bmcCode, name: bmcName, district_code: bmcDistrict, union_code: bmcUnion });
        setBmcCode("");
        setBmcName("");
        onToast("BMC added");
      } else if (adminTab === "villages") {
        const bmcObj = hierarchy?.bmcs.find((b) => b.code === vilBmc);
        await createVillage({
          name: vilName,
          tamil_name: vilTamil,
          society_code: vilCode,
          district_code: bmcObj?.district_code ?? "MDU",
          union_code: bmcObj?.union_code ?? "MDMPU",
          bmc_code: vilBmc,
        });
        setVilName("");
        setVilTamil("");
        setVilCode("");
        onToast("Village added");
      }
      await loadHierarchy();
      onOrgChanged();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Operation failed");
    }
  };

  if (loading && !hierarchy) {
    return (
      <div className="flex flex-1 items-center justify-center p-12 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
        Loading cooperative organization hierarchy...
      </div>
    );
  }

  return (
    <div className="mx-auto flex w-full max-w-6xl flex-col gap-5 p-4 sm:p-6">
      {/* Top Cooperative Chain Overview */}
      {hierarchy && (
        <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) sm:grid-cols-5">
          <StatBox icon={<Building2 className="size-3.5 text-[#278ecd]" />} label="Districts" value={hierarchy.districts.length} />
          <StatBox icon={<GitBranch className="size-3.5 text-[#2563eb]" />} label="Unions" value={hierarchy.unions.length} />
          <StatBox icon={<Layers className="size-3.5 text-[#0891b2]" />} label="BMCs" value={hierarchy.bmcs.length} />
          <StatBox icon={<MapPin className="size-3.5 text-[#81bf41]" />} label="Villages" value={hierarchy.villages.length} />
          <StatBox icon={<Users className="size-3.5 text-[#d97706]" />} label="Milk Societies" value={hierarchy.milk_societies.length} />
        </div>
      )}

      {error && (
        <div
          role="alert"
          className="rounded-lg border border-(--obsidian-dashboard-shell-danger) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-danger)_10%,transparent)] px-3.5 py-2.5 text-xs text-(--obsidian-dashboard-shell-danger)"
        >
          {error}
        </div>
      )}

      {/* Hierarchy Masters Management */}
      {canCreateSociety && (
        <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
            <div>
              <h2 className="text-xs font-medium">Cooperative Organization Masters</h2>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                {isAdmin
                  ? "Manage Districts, Unions, BMCs, Villages, and Milk Societies under each Village."
                  : `Manage Milk Societies operating under ${user.village_name}.`}
              </p>
            </div>
            {isAdmin && (
              <div className="flex flex-wrap items-center gap-1">
                {(["societies", "villages", "bmcs", "unions", "districts"] as const).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setAdminTab(t)}
                    className={`cursor-pointer rounded-md px-2.5 py-1 text-[11px] font-medium capitalize transition-colors ${
                      adminTab === t
                        ? "bg-(--obsidian-dashboard-shell-background) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow)"
                        : "text-(--obsidian-dashboard-shell-text-subtle) hover:text-(--obsidian-dashboard-shell-foreground)"
                    }`}
                  >
                    {t === "bmcs" ? "BMCs" : t}
                  </button>
                ))}
              </div>
            )}
          </div>

          {(!isAdmin || adminTab === "societies") && (
            <form onSubmit={handleCreateSociety} className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2 lg:grid-cols-5">
              {isAdmin && (
                <label className="flex flex-col gap-1 text-xs">
                  <span className="text-(--obsidian-dashboard-shell-text-muted)">Village</span>
                  <select
                    value={socVillage}
                    onChange={(e) => setSocVillage(e.target.value)}
                    className={ctrlClass}
                  >
                    {hierarchy?.villages.map((v) => (
                      <option key={v.id} value={v.id}>
                        {v.name} ({v.society_code})
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label className="flex flex-col gap-1 text-xs">
                <span className="text-(--obsidian-dashboard-shell-text-muted)">Society Code</span>
                <input
                  type="text"
                  required
                  value={socCode}
                  onChange={(e) => setSocCode(e.target.value)}
                  placeholder="e.g. THM-SOC-04"
                  className={ctrlClass}
                />
              </label>
              <label className="flex flex-col gap-1 text-xs">
                <span className="text-(--obsidian-dashboard-shell-text-muted)">Milk Society Name</span>
                <input
                  type="text"
                  required
                  value={socName}
                  onChange={(e) => setSocName(e.target.value)}
                  placeholder="e.g. Kalligudi MPCS"
                  className={ctrlClass}
                />
              </label>
              <label className="flex flex-col gap-1 text-xs">
                <span className="text-(--obsidian-dashboard-shell-text-muted)">Tamil Name (Optional)</span>
                <input
                  type="text"
                  value={socTamil}
                  onChange={(e) => setSocTamil(e.target.value)}
                  placeholder="பால் சங்கம்"
                  className={ctrlClass}
                />
              </label>
              <div className="flex items-end">
                <DashboardButton type="submit" variant="primary" size="sm" disabled={savingSoc} className="w-full">
                  <Plus aria-hidden />
                  {savingSoc ? "Adding..." : "Add Milk Society"}
                </DashboardButton>
              </div>
            </form>
          )}

          {isAdmin && adminTab !== "societies" && (
            <form onSubmit={handleAdminCreate} className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2 lg:grid-cols-5">
              {adminTab === "districts" && (
                <>
                  <input required value={distCode} onChange={(e) => setDistCode(e.target.value)} placeholder="Code (e.g. DGL)" className={ctrlClass} />
                  <input required value={distName} onChange={(e) => setDistName(e.target.value)} placeholder="District Name" className={ctrlClass} />
                  <input value={distTamil} onChange={(e) => setDistTamil(e.target.value)} placeholder="Tamil Name" className={ctrlClass} />
                </>
              )}
              {adminTab === "unions" && (
                <>
                  <input required value={unionCode} onChange={(e) => setUnionCode(e.target.value)} placeholder="Union Code" className={ctrlClass} />
                  <input required value={unionName} onChange={(e) => setUnionName(e.target.value)} placeholder="Union Name" className={ctrlClass} />
                  <select value={unionDistrict} onChange={(e) => setUnionDistrict(e.target.value)} className={ctrlClass}>
                    {hierarchy?.districts.map((d) => (
                      <option key={d.code} value={d.code}>{d.name} ({d.code})</option>
                    ))}
                  </select>
                </>
              )}
              {adminTab === "bmcs" && (
                <>
                  <input required value={bmcCode} onChange={(e) => setBmcCode(e.target.value)} placeholder="BMC Code" className={ctrlClass} />
                  <input required value={bmcName} onChange={(e) => setBmcName(e.target.value)} placeholder="BMC Name" className={ctrlClass} />
                  <select value={bmcDistrict} onChange={(e) => setBmcDistrict(e.target.value)} className={ctrlClass}>
                    {hierarchy?.districts.map((d) => (
                      <option key={d.code} value={d.code}>{d.name}</option>
                    ))}
                  </select>
                  <select value={bmcUnion} onChange={(e) => setBmcUnion(e.target.value)} className={ctrlClass}>
                    {hierarchy?.unions.map((u) => (
                      <option key={u.code} value={u.code}>{u.name}</option>
                    ))}
                  </select>
                </>
              )}
              {adminTab === "villages" && (
                <>
                  <input required value={vilName} onChange={(e) => setVilName(e.target.value)} placeholder="Village Name" className={ctrlClass} />
                  <input value={vilTamil} onChange={(e) => setVilTamil(e.target.value)} placeholder="Tamil Name" className={ctrlClass} />
                  <input required value={vilCode} onChange={(e) => setVilCode(e.target.value)} placeholder="Code (e.g. MD-KGD-06)" className={ctrlClass} />
                  <select value={vilBmc} onChange={(e) => setVilBmc(e.target.value)} className={ctrlClass}>
                    {hierarchy?.bmcs.map((b) => (
                      <option key={b.code} value={b.code}>{b.name}</option>
                    ))}
                  </select>
                </>
              )}
              <div className="flex items-end">
                <DashboardButton type="submit" variant="primary" size="sm" className="w-full">
                  <Plus aria-hidden />
                  Save {adminTab.slice(0, -1)}
                </DashboardButton>
              </div>
            </form>
          )}
        </section>
      )}

      {/* Village → Milk Societies Cards */}
      {hierarchy && (
        <div className="flex flex-col gap-4">
          {hierarchy.villages.map((village) => {
            const villageSocs = hierarchy.milk_societies.filter((s) => s.village_id === village.id);
            return (
              <section key={village.id} className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
                <div className="flex flex-wrap items-center justify-between gap-3 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/45 px-4 py-3">
                  <div>
                    <div className="flex flex-wrap items-center gap-2 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                      <span>{village.district} ({village.district_code})</span>
                      <span>›</span>
                      <span>{village.union_code}</span>
                      <span>›</span>
                      <span>{village.bmc_code}</span>
                    </div>
                    <h3 className="mt-0.5 text-sm font-semibold">
                      {village.name} <span className="font-normal text-(--obsidian-dashboard-shell-text-muted)">({village.tamil_name})</span>
                    </h3>
                  </div>
                  <div className="flex items-center gap-3 text-xs text-(--obsidian-dashboard-shell-text-muted)">
                    <span className="font-mono text-[11px]">{village.society_code}</span>
                    <span>{villageSocs.length} Milk Societies</span>
                    <span>{village.members_count} Members</span>
                    <span className="font-medium text-(--obsidian-dashboard-shell-foreground)">
                      {numFmt.format(village.total_milk_liters)} L
                    </span>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-px bg-(--obsidian-dashboard-shell-border) md:grid-cols-3">
                  {villageSocs.map((soc) => (
                    <div key={soc.society_id} className="flex flex-col justify-between bg-(--obsidian-dashboard-shell-background) p-4">
                      <div>
                        <div className="flex items-start justify-between gap-2">
                          <div>
                            <span className="font-mono text-[10px] font-medium text-[#278ecd]">{soc.code}</span>
                            <div className="mt-1 text-xs font-medium text-(--obsidian-dashboard-shell-foreground)">{soc.name}</div>
                            {soc.tamil_name && (
                              <div className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{soc.tamil_name}</div>
                            )}
                          </div>
                          {canCreateSociety && (soc.members_count ?? 0) === 0 && (
                            <button
                              type="button"
                              aria-label={`Delete ${soc.name}`}
                              onClick={() => void handleDeleteSociety(soc.society_id, soc.name)}
                              className="cursor-pointer rounded p-1 text-(--obsidian-dashboard-shell-text-subtle) hover:text-(--obsidian-dashboard-shell-danger)"
                            >
                              <Trash2 className="size-3.5" />
                            </button>
                          )}
                        </div>

                        <div className="mt-3 grid grid-cols-3 gap-2 rounded-lg border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/35 p-2 text-center">
                          <div>
                            <div className="text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">Members</div>
                            <div className="text-xs font-semibold tabular-nums">{soc.members_count ?? 0}</div>
                          </div>
                          <div>
                            <div className="text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">Milk (L)</div>
                            <div className="inline-flex items-center gap-0.5 text-xs font-semibold tabular-nums">
                              <Droplets className="size-3 text-[#278ecd]" />
                              {numFmt.format(soc.total_milk_liters ?? 0)}
                            </div>
                          </div>
                          <div>
                            <div className="text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">Services</div>
                            <div className="text-xs font-semibold tabular-nums">{soc.services_availed ?? 0}</div>
                          </div>
                        </div>
                      </div>

                      <div className="mt-3">
                        <DashboardButton
                          variant="secondary"
                          size="sm"
                          className="w-full"
                          onClick={() => onSelectSocietyRecords(soc.village_id, soc.society_id)}
                        >
                          Open {soc.code} Records
                        </DashboardButton>
                      </div>
                    </div>
                  ))}
                  {villageSocs.length === 0 && (
                    <div className="col-span-full bg-(--obsidian-dashboard-shell-background) p-6 text-center text-xs text-(--obsidian-dashboard-shell-text-subtle)">
                      No milk societies configured under {village.name} yet.
                    </div>
                  )}
                </div>
              </section>
            );
          })}
        </div>
      )}

      {/* Admin quick tables for Districts / Unions / BMCs */}
      {isAdmin && hierarchy && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          <MiniOrgTable
            title="Districts"
            rows={hierarchy.districts.map((d) => ({ code: d.code, name: d.name, meta: `${d.unions_count} union · ${d.societies_count} societies` }))}
            onDelete={async (code) => {
              try {
                await deleteDistrict(code);
                onToast(`Deleted district ${code}`);
                await loadHierarchy();
              } catch (err) {
                setError(err instanceof Error ? err.message : "Delete failed");
              }
            }}
          />
          <MiniOrgTable
            title="Unions"
            rows={hierarchy.unions.map((u) => ({ code: u.code, name: u.name, meta: `${u.bmcs_count} BMCs · ${u.societies_count} societies` }))}
            onDelete={async (code) => {
              try {
                await deleteUnion(code);
                onToast(`Deleted union ${code}`);
                await loadHierarchy();
              } catch (err) {
                setError(err instanceof Error ? err.message : "Delete failed");
              }
            }}
          />
          <MiniOrgTable
            title="Bulk Milk Coolers (BMCs)"
            rows={hierarchy.bmcs.map((b) => ({ code: b.code, name: b.name, meta: `${b.villages_count} villages · ${b.societies_count} societies` }))}
            onDelete={async (code) => {
              try {
                await deleteBmc(code);
                onToast(`Deleted BMC ${code}`);
                await loadHierarchy();
              } catch (err) {
                setError(err instanceof Error ? err.message : "Delete failed");
              }
            }}
          />
        </div>
      )}
    </div>
  );
}

const ctrlClass =
  "h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)";

function StatBox({ icon, label, value }: { icon: React.ReactNode; label: string; value: number }) {
  return (
    <div className="bg-(--obsidian-dashboard-shell-background) p-3.5">
      <div className="flex items-center justify-between text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
        <span>{label}</span>
        {icon}
      </div>
      <div className="mt-1.5 text-lg font-medium tabular-nums">{value}</div>
    </div>
  );
}

function MiniOrgTable({
  title,
  rows,
  onDelete,
}: {
  title: string;
  rows: { code: string; name: string; meta: string }[];
  onDelete: (code: string) => void;
}) {
  return (
    <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
      <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-2.5 text-xs font-medium">
        {title}
      </div>
      <div className="divide-y divide-(--obsidian-dashboard-shell-border)">
        {rows.map((r) => (
          <div key={r.code} className="flex items-center justify-between gap-2 px-4 py-2.5 text-xs">
            <div className="min-w-0">
              <div className="truncate font-medium">
                <span className="mr-1.5 font-mono text-[10px] text-[#278ecd]">{r.code}</span>
                {r.name}
              </div>
              <div className="text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">{r.meta}</div>
            </div>
            <button
              type="button"
              aria-label={`Delete ${r.name}`}
              onClick={() => onDelete(r.code)}
              className="cursor-pointer rounded p-1 text-(--obsidian-dashboard-shell-text-subtle) hover:text-(--obsidian-dashboard-shell-danger)"
            >
              <Trash2 className="size-3.5" />
            </button>
          </div>
        ))}
      </div>
    </section>
  );
}
