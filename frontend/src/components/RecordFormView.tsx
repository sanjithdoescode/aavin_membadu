import { Check, CheckCheck, Eraser, Plus, Save, Search, Sparkles } from "lucide-react";
import { useMemo, useState, type FormEvent } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { createRecord, updateRecord } from "@/lib/api";
import { cn } from "@/lib/utils";
import {
  CATEGORY_COLORS,
  type ColumnMeta,
  type CustomScheme,
  type MemberRecord,
  type MilkSocietyInfo,
  type ServiceEntry,
  type UpsertMemberPayload,
  type VillageInfo,
  type VillageUser,
} from "@/types/membadu";

function makeInitialServices(allCols: ColumnMeta[], existing?: Record<string, ServiceEntry>): Record<string, ServiceEntry> {
  const out: Record<string, ServiceEntry> = {};
  for (const col of allCols) {
    const prev = existing?.[col.key];
    out[col.key] = {
      received: !!prev?.received,
      detail: prev?.detail ?? "",
    };
  }
  return out;
}

export function RecordFormView({
  user,
  villages,
  milkSocieties,
  serviceColumns,
  customSchemes = [],
  defaultVillageId,
  defaultSocietyId,
  nextSlNo,
  editingRecord,
  onSaved,
  onCancel,
}: {
  user: VillageUser;
  villages: VillageInfo[];
  milkSocieties: MilkSocietyInfo[];
  serviceColumns: ColumnMeta[];
  customSchemes?: CustomScheme[];
  defaultVillageId?: string;
  defaultSocietyId?: string;
  nextSlNo: number;
  editingRecord: MemberRecord | null;
  onSaved: (record: MemberRecord, addAnother: boolean) => void;
  onCancel: () => void;
}) {
  const isEditing = editingRecord !== null;
  const isAdmin = user.role === "admin";
  const isSocietyUser = user.role === "society_user";

  const combinedServiceCols = useMemo<ColumnMeta[]>(() => {
    const customCols: ColumnMeta[] = customSchemes
      .filter((c) => c.active || editingRecord?.services[c.key]?.received)
      .map((c, idx) => ({
        column_no: 31 + idx,
        key: c.key,
        label: `${c.label} (${c.code})`,
        tamil_label: c.tamil_label || c.code,
        section: "services",
        category: c.category || "Other / Custom",
        description: c.description || `Custom scheme effective ${c.effective_from}`,
      }));
    return [...serviceColumns, ...customCols];
  }, [customSchemes, editingRecord, serviceColumns]);

  const initialVillageId =
    editingRecord?.village_id ??
    (isAdmin
      ? defaultVillageId && defaultVillageId !== "all"
        ? defaultVillageId
        : villages[0]?.id ?? "thirumanagalam"
      : user.village_id);

  const [villageId, setVillageId] = useState<string>(initialVillageId);

  const villageSocieties = useMemo(
    () => milkSocieties.filter((s) => s.village_id === villageId),
    [milkSocieties, villageId],
  );

  const initialSocId =
    editingRecord?.society_id ??
    (isSocietyUser
      ? user.society_id ?? ""
      : defaultSocietyId && defaultSocietyId !== "all" && villageSocieties.some((s) => s.society_id === defaultSocietyId)
        ? defaultSocietyId
        : villageSocieties[0]?.society_id ?? "");

  const [societyId, setSocietyId] = useState<string>(initialSocId);
  const [slNo, setSlNo] = useState<string>(String(editingRecord?.sl_no ?? nextSlNo));
  const [memberNumber, setMemberNumber] = useState<string>(editingRecord?.member_number ?? "");
  const [memberName, setMemberName] = useState<string>(editingRecord?.member_name ?? "");
  const [milkQty, setMilkQty] = useState<string>(editingRecord ? String(editingRecord.milk_quantity_liters) : "");
  const [inMilk, setInMilk] = useState<string>(editingRecord ? String(editingRecord.milch_animals_in_milk) : "1");
  const [dry, setDry] = useState<string>(editingRecord ? String(editingRecord.milch_animals_dry) : "0");
  const [sourceSheet, setSourceSheet] = useState<string>(editingRecord?.source_sheet ?? "Manual Entry");
  const [remarks, setRemarks] = useState<string>(editingRecord?.remarks ?? "");
  const [services, setServices] = useState<Record<string, ServiceEntry>>(() =>
    makeInitialServices(combinedServiceCols, editingRecord?.services),
  );

  const [serviceCategory, setServiceCategory] = useState<string>("all");
  const [serviceSearch, setServiceSearch] = useState<string>("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const categories = useMemo(() => {
    const set = new Set(combinedServiceCols.map((c) => c.category));
    return ["all", ...Array.from(set)];
  }, [combinedServiceCols]);

  const filteredServices = useMemo(() => {
    const q = serviceSearch.trim().toLowerCase();
    return combinedServiceCols.filter((col) => {
      if (serviceCategory !== "all" && col.category !== serviceCategory) return false;
      if (!q) return true;
      return (
        col.label.toLowerCase().includes(q) ||
        col.tamil_label.toLowerCase().includes(q) ||
        col.description.toLowerCase().includes(q) ||
        String(col.column_no) === q
      );
    });
  }, [combinedServiceCols, serviceCategory, serviceSearch]);

  const selectedServiceCount = useMemo(
    () => Object.values(services).filter((s) => s.received).length,
    [services],
  );

  const handleVillageChange = (newVillageId: string) => {
    setVillageId(newVillageId);
    const first = milkSocieties.find((s) => s.village_id === newVillageId);
    setSocietyId(first?.society_id ?? "");
  };

  const toggleService = (key: string) => {
    setServices((prev) => ({
      ...prev,
      [key]: {
        received: !prev[key]?.received,
        detail: !prev[key]?.received ? prev[key]?.detail ?? "" : "",
      },
    }));
  };

  const setServiceDetail = (key: string, detail: string) => {
    setServices((prev) => ({
      ...prev,
      [key]: {
        received: true,
        detail,
      },
    }));
  };

  const applyPreset = (keys: string[]) => {
    setServices((prev) => {
      const next = { ...prev };
      for (const k of keys) {
        next[k] = { received: true, detail: prev[k]?.detail || "" };
      }
      return next;
    });
  };

  const clearAllServices = () => {
    setServices(makeInitialServices(combinedServiceCols));
  };

  const handleSubmit = async (e: FormEvent, addAnother = false) => {
    e.preventDefault();
    setError(null);

    const parsedSl = Number.parseInt(slNo, 10);
    const parsedMilk = Number.parseFloat(milkQty);
    const parsedInMilk = Number.parseInt(inMilk || "0", 10);
    const parsedDry = Number.parseInt(dry || "0", 10);

    if (!Number.isFinite(parsedSl) || parsedSl < 1) {
      setError("Sl. No. must be 1 or greater.");
      return;
    }
    if (!memberNumber.trim()) {
      setError("Member Number is required.");
      return;
    }
    if (!memberName.trim()) {
      setError("Member Name is required.");
      return;
    }
    if (!milkQty.trim() || !Number.isFinite(parsedMilk) || parsedMilk < 0) {
      setError("Quantity of Milk Poured must be 0 or greater.");
      return;
    }
    if (!Number.isFinite(parsedInMilk) || parsedInMilk < 0 || !Number.isFinite(parsedDry) || parsedDry < 0) {
      setError("Animal counts must be zero or positive integers.");
      return;
    }

    const resolvedSocietyId = societyId || villageSocieties[0]?.society_id || undefined;
    const payload: UpsertMemberPayload = {
      sl_no: parsedSl,
      member_number: memberNumber.trim(),
      member_name: memberName.trim(),
      milk_quantity_liters: parsedMilk,
      milch_animals_in_milk: parsedInMilk,
      milch_animals_dry: parsedDry,
      village_id: villageId,
      society_id: resolvedSocietyId,
      services,
      source_sheet: sourceSheet.trim() || "Manual Entry",
      remarks: remarks.trim() || null,
    };

    setSubmitting(true);
    try {
      const saved = isEditing
        ? await updateRecord(editingRecord.id, payload)
        : await createRecord(payload);

      if (addAnother && !isEditing) {
        setSlNo(String(saved.sl_no + 1));
        setMemberNumber("");
        setMemberName("");
        setMilkQty("");
        setInMilk("1");
        setDry("0");
        setRemarks("");
        setServices(makeInitialServices(combinedServiceCols));
      }
      onSaved(saved, addAnother);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save record");
    } finally {
      setSubmitting(false);
    }
  };

  const totalAnimalsPreview =
    Math.max(0, Number.parseInt(inMilk || "0", 10) || 0) +
    Math.max(0, Number.parseInt(dry || "0", 10) || 0);

  return (
    <form onSubmit={(e) => handleSubmit(e, false)} className="mx-auto flex w-full max-w-5xl flex-col gap-5 p-4 sm:p-6">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 p-4">
        <div>
          <span className="text-[11px] font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
            {villageId.toUpperCase()} · {isEditing ? "Edit Member Record" : "New Member Entry"}
          </span>
          <h2 className="mt-1 text-base font-medium">
            {isEditing ? `Updating ${editingRecord.member_name} (#${editingRecord.sl_no})` : "Create New Producer Record"}
          </h2>
          <p className="mt-0.5 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
            Assign the Milk Society, enter Columns 1–6 parameters, and toggle applicable services &amp; dynamic schemes.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <DashboardButton variant="secondary" size="sm" onClick={onCancel}>
            Back to Records
          </DashboardButton>
          {!isEditing && (
            <DashboardButton
              type="button"
              variant="secondary"
              size="sm"
              disabled={submitting}
              onClick={(e) => handleSubmit(e as unknown as FormEvent, true)}
            >
              <Plus aria-hidden />
              Save &amp; Add Next
            </DashboardButton>
          )}
          <DashboardButton type="submit" variant="primary" size="sm" disabled={submitting}>
            <Save aria-hidden />
            {submitting ? "Saving..." : isEditing ? "Save Changes" : "Save Record"}
          </DashboardButton>
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-lg border border-(--obsidian-dashboard-shell-danger) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-danger)_10%,transparent)] px-3.5 py-2.5 text-xs text-(--obsidian-dashboard-shell-danger)"
        >
          {error}
        </div>
      )}

      {/* Section 1: Core Parameters (Cols 1–6 + Society) */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/50 px-4 py-2.5">
          <span className="text-xs font-medium">Part 1 · Society Assignment &amp; Core Parameters (Columns 1–6)</span>
          <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
            Total Herd: <strong className="tabular-nums text-(--obsidian-dashboard-shell-foreground)">{totalAnimalsPreview}</strong> animals
          </span>
        </div>

        <div className="grid grid-cols-1 gap-4 p-4 sm:grid-cols-2 lg:grid-cols-3">
          {isAdmin && (
            <FieldBox label="Village" tamil="கிராமம்" required>
              <select
                value={villageId}
                disabled={isEditing}
                onChange={(e) => handleVillageChange(e.target.value)}
                className={inputClass}
              >
                {villages.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.name} ({v.society_code})
                  </option>
                ))}
              </select>
            </FieldBox>
          )}

          <FieldBox label="Milk Society" tamil="பால் சங்கம்" required>
            <select
              value={societyId || villageSocieties[0]?.society_id || ""}
              disabled={isSocietyUser}
              onChange={(e) => setSocietyId(e.target.value)}
              required
              className={inputClass}
            >
              {villageSocieties.map((s) => (
                <option key={s.society_id} value={s.society_id}>
                  {s.code} · {s.name}
                </option>
              ))}
            </select>
          </FieldBox>

          <FieldBox label="1. Sl. No." tamil="வ.எண்" required>
            <input
              type="number"
              min={1}
              value={slNo}
              onChange={(e) => setSlNo(e.target.value)}
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="2. Member Number" tamil="உறுப்பினர் எண்" required>
            <input
              type="text"
              value={memberNumber}
              onChange={(e) => setMemberNumber(e.target.value)}
              placeholder={`e.g. ${villageId.slice(0, 3).toUpperCase()}-1015`}
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="3. Member Name" tamil="உறுப்பினர் பெயர்" required>
            <input
              type="text"
              value={memberName}
              onChange={(e) => setMemberName(e.target.value)}
              placeholder="Producer full name"
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="4. Quantity of Milk Poured (Liters)" tamil="ஊற்றிய பாலின் அளவு" required>
            <input
              type="number"
              min={0}
              step="0.01"
              value={milkQty}
              onChange={(e) => setMilkQty(e.target.value)}
              placeholder="e.g. 64.5"
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="5. Milch Animals – In Milk" tamil="கறவையில் உள்ளது" required>
            <input
              type="number"
              min={0}
              step={1}
              value={inMilk}
              onChange={(e) => setInMilk(e.target.value)}
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="6. Milch Animals – Dry" tamil="வற்றது" required>
            <input
              type="number"
              min={0}
              step={1}
              value={dry}
              onChange={(e) => setDry(e.target.value)}
              required
              className={inputClass}
            />
          </FieldBox>

          <FieldBox label="Source Register / Sheet" tamil="பதிவேடு மூலம்">
            <input
              type="text"
              value={sourceSheet}
              onChange={(e) => setSourceSheet(e.target.value)}
              placeholder="Manual Entry"
              className={inputClass}
            />
          </FieldBox>

          <div className={isAdmin ? "sm:col-span-2 lg:col-span-3" : "sm:col-span-2"}>
            <FieldBox label="Optional Remarks" tamil="கூடுதல் குறிப்பு">
              <input
                type="text"
                value={remarks}
                onChange={(e) => setRemarks(e.target.value)}
                placeholder="Any society notes, shift timing, or follow-up"
                className={inputClass}
              />
            </FieldBox>
          </div>
        </div>
      </section>

      {/* Section 2: Services Provided / Received + Custom Schemes */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/50 px-4 py-2.5">
          <div>
            <span className="text-xs font-medium">
              Part 2 · Services &amp; Dynamic Schemes (Columns 7–{30 + customSchemes.filter((c) => c.active).length})
            </span>
            <p className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Click any card to toggle service status. Optional amount, quantity, or note can be entered once enabled.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="inline-flex items-center rounded-md border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-background) px-2 py-1 text-xs font-medium tabular-nums">
              {selectedServiceCount} / {combinedServiceCols.length} selected
            </span>
            <DashboardButton
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => applyPreset(["milk_testing", "spot_acknowledgement", "cattle_feed", "mineral_mixture"])}
            >
              <Sparkles aria-hidden />
              Common Dairy Kit
            </DashboardButton>
            <DashboardButton
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => applyPreset(combinedServiceCols.map((c) => c.key))}
            >
              <CheckCheck aria-hidden />
              Select All
            </DashboardButton>
            <DashboardButton type="button" variant="ghost" size="sm" onClick={clearAllServices}>
              <Eraser aria-hidden />
              Clear
            </DashboardButton>
          </div>
        </div>

        {/* Category Filter Tabs + Quick Search */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-(--obsidian-dashboard-shell-border) px-4 py-2.5">
          <div className="flex flex-wrap items-center gap-1">
            {categories.map((cat) => {
              const active = serviceCategory === cat;
              return (
                <button
                  key={cat}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setServiceCategory(cat)}
                  className={cn(
                    "cursor-pointer rounded-md px-2 py-1 text-[11px] font-medium transition-colors",
                    active
                      ? "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow)"
                      : "text-(--obsidian-dashboard-shell-text-subtle) hover:bg-(--obsidian-dashboard-shell-hover) hover:text-(--obsidian-dashboard-shell-foreground)",
                  )}
                >
                  {cat === "all" ? `All ${combinedServiceCols.length} Services` : cat}
                </button>
              );
            })}
          </div>

          <div className="relative w-full sm:w-56">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)" />
            <input
              type="search"
              value={serviceSearch}
              onChange={(e) => setServiceSearch(e.target.value)}
              placeholder="Filter services & schemes..."
              className="h-8 w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
            />
          </div>
        </div>

        <div className="grid grid-cols-1 gap-2.5 p-4 sm:grid-cols-2 lg:grid-cols-3">
          {filteredServices.map((col) => {
            const entry = services[col.key] ?? { received: false, detail: "" };
            const active = entry.received;
            const catColor = CATEGORY_COLORS[col.category] ?? "#2563eb";
            return (
              <div
                key={col.key}
                className={cn(
                  "flex flex-col justify-between rounded-lg border p-3 transition-colors duration-150",
                  active
                    ? "border-(--obsidian-dashboard-shell-accent) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-accent)_6%,transparent)]"
                    : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-control) hover:bg-(--obsidian-dashboard-shell-hover)",
                )}
              >
                <button
                  type="button"
                  aria-pressed={active}
                  onClick={() => toggleService(col.key)}
                  className="flex w-full cursor-pointer items-start justify-between gap-2 text-left outline-none"
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="size-1.5 shrink-0 rounded-full" style={{ backgroundColor: catColor }} />
                      <span className="font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">
                        {col.column_no <= 30 ? `Col ${col.column_no}` : "Dynamic"}
                      </span>
                    </div>
                    <div className="mt-1 text-xs font-medium leading-snug text-(--obsidian-dashboard-shell-foreground)">
                      {col.label}
                    </div>
                    <div className="mt-0.5 truncate text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                      {col.tamil_label}
                    </div>
                  </div>
                  <span
                    className={cn(
                      "grid size-5 shrink-0 place-items-center rounded-[5px] border transition-colors",
                      active
                        ? "border-(--obsidian-dashboard-shell-accent) bg-(--obsidian-dashboard-shell-accent) text-white"
                        : "border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-background)",
                    )}
                  >
                    {active && <Check className="size-3.5" />}
                  </span>
                </button>

                {active && (
                  <div className="mt-2.5 border-t border-(--obsidian-dashboard-shell-border) pt-2">
                    <input
                      type="text"
                      value={entry.detail ?? ""}
                      onChange={(e) => setServiceDetail(col.key, e.target.value)}
                      placeholder={
                        col.column_no === 25
                          ? "Enter Column 25 value / note"
                          : "Optional amount / qty / note (defaults to Yes)"
                      }
                      className="h-7 w-full rounded bg-(--obsidian-dashboard-shell-background) px-2 text-[11px] text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                    />
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </section>

      <div className="sticky bottom-3 z-10 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-menu) px-4 py-2.5 shadow-(--obsidian-dashboard-shell-menu-shadow) backdrop-blur-xl">
        <span className="text-xs text-(--obsidian-dashboard-shell-text-muted)">
          {memberName.trim() ? (
            <>
              Ready to save <strong className="text-(--obsidian-dashboard-shell-foreground)">{memberName}</strong> ·{" "}
              <span className="tabular-nums">{selectedServiceCount}/{combinedServiceCols.length}</span> services
            </>
          ) : (
            "Assign Milk Society, fill Columns 1–6 and select applicable services"
          )}
        </span>
        <div className="flex items-center gap-2">
          <DashboardButton type="button" variant="secondary" size="sm" onClick={onCancel}>
            Cancel
          </DashboardButton>
          {!isEditing && (
            <DashboardButton
              type="button"
              variant="secondary"
              size="sm"
              disabled={submitting}
              onClick={(e) => handleSubmit(e as unknown as FormEvent, true)}
            >
              <Plus aria-hidden />
              Save &amp; Add Another
            </DashboardButton>
          )}
          <DashboardButton type="submit" variant="primary" size="sm" disabled={submitting}>
            <Save aria-hidden />
            {submitting ? "Saving..." : isEditing ? "Update Record" : "Save Record"}
          </DashboardButton>
        </div>
      </div>
    </form>
  );
}

const inputClass =
  "h-9 w-full rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)";

function FieldBox({
  label,
  tamil,
  required,
  children,
}: {
  label: string;
  tamil: string;
  required?: boolean;
  children: React.ReactNode;
}) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="flex items-baseline justify-between gap-2">
        <span className="text-xs font-medium text-(--obsidian-dashboard-shell-foreground)">
          {label}
          {required && <span className="ml-0.5 text-(--obsidian-dashboard-shell-danger)">*</span>}
        </span>
        <span className="truncate text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">{tamil}</span>
      </span>
      {children}
    </label>
  );
}
