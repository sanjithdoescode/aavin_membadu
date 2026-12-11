import { Building2, CheckCircle2, CircleDashed, Download, Droplets, FileSpreadsheet, FileText, Pencil, Trash2 } from "lucide-react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { ShellDialog } from "@/components/shared/ObsidianPrimitives";
import { downloadExportFile } from "@/lib/api";
import { cn } from "@/lib/utils";
import { CATEGORY_COLORS, type ColumnMeta, type CustomScheme, type MemberRecord } from "@/types/membadu";

const numberFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 2 });

export function RecordDetailPanel({
  record,
  open,
  isDark,
  serviceColumns,
  customSchemes = [],
  villageAvgMilk,
  onClose,
  onEdit,
  onDelete,
}: {
  record: MemberRecord | null;
  open: boolean;
  isDark: boolean;
  serviceColumns: ColumnMeta[];
  customSchemes?: CustomScheme[];
  villageAvgMilk: number;
  onClose: () => void;
  onEdit: (record: MemberRecord) => void;
  onDelete: (record: MemberRecord) => void;
}) {
  if (!record) return null;

  const customCols: ColumnMeta[] = customSchemes
    .filter((cs) => cs.active || record.services[cs.key]?.received)
    .map((cs, idx) => ({
      column_no: 31 + idx,
      key: cs.key,
      label: `${cs.label} (${cs.code})`,
      tamil_label: cs.tamil_label || cs.code,
      section: "services",
      category: cs.category || "Other / Custom",
      description: cs.description,
    }));

  const allServices = [...serviceColumns, ...customCols];
  const groupedServices = allServices.reduce<Record<string, ColumnMeta[]>>((acc, col) => {
    (acc[col.category] ??= []).push(col);
    return acc;
  }, {});

  const milkDiffPct =
    villageAvgMilk > 0 ? Math.round(((record.milk_quantity_liters - villageAvgMilk) / villageAvgMilk) * 100) : 0;
  const servicePct = allServices.length > 0 ? Math.round((record.services_count / allServices.length) * 100) : 0;
  const lactatingPct =
    record.total_milch_animals > 0 ? Math.round((record.milch_animals_in_milk / record.total_milch_animals) * 100) : 0;

  return (
    <ShellDialog
      open={open}
      onClose={onClose}
      isDark={isDark}
      maxWidth="max-w-4xl"
      title={
        <span className="flex items-center gap-2">
          <span className="rounded border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 font-mono text-xs tabular-nums">
            Sl. #{record.sl_no}
          </span>
          <span>{record.member_name}</span>
        </span>
      }
      subtitle={`${record.member_number} · ${record.society_name || record.village_id} (${record.society_code || record.village_id})`}
      headerExtra={
        <div className="flex items-center gap-1.5">
          <DashboardButton
            variant="secondary"
            size="sm"
            onClick={() => void downloadExportFile("xlsx", [record.id], false, { village_id: record.village_id })}
            title="Export this record to Excel"
          >
            <Download aria-hidden />
            <span className="hidden sm:inline">Excel</span>
          </DashboardButton>
          <DashboardButton
            variant="secondary"
            size="sm"
            onClick={() => void downloadExportFile("pdf", [record.id], false, { village_id: record.village_id })}
            title="Export this record to PDF"
          >
            <FileText aria-hidden />
            <span className="hidden sm:inline">PDF</span>
          </DashboardButton>
          <DashboardButton
            variant="secondary"
            size="sm"
            onClick={() => {
              onClose();
              onEdit(record);
            }}
          >
            <Pencil aria-hidden />
            Edit
          </DashboardButton>
          <DashboardButton
            variant="ghost"
            size="icon"
            aria-label="Delete record"
            className="text-(--obsidian-dashboard-shell-danger) hover:text-(--obsidian-dashboard-shell-danger)"
            onClick={() => {
              onClose();
              onDelete(record);
            }}
          >
            <Trash2 aria-hidden />
          </DashboardButton>
        </div>
      }
    >
      <div className="flex flex-col">
        <div className="flex flex-wrap items-center justify-between gap-4 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/35 px-5 py-4">
          <div className="flex items-center gap-3.5">
            <div className="flex size-12 shrink-0 items-center justify-center">
              <img
                src="/branding/aavin-membadu-logo-ui.webp"
                alt="Aavin Membadu"
                width={48}
                height={48}
                decoding="async"
                className="size-full object-contain"
              />
            </div>
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-sm font-medium">{record.member_name}</span>
                <span className="rounded bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 font-mono text-[11px] text-(--obsidian-dashboard-shell-text-muted)">
                  {record.member_number}
                </span>
              </div>
              <p className="mt-0.5 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
                {record.village_id} · {record.society_name || "Society"} ({record.society_code || "MPCS"})
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 text-xs">
            <span className="inline-flex items-center gap-1.5 rounded-md border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) px-2.5 py-1 text-(--obsidian-dashboard-shell-text-muted)">
              <Building2 className="size-3.5 text-[#278ecd]" />
              {record.society_name || record.village_id}
            </span>
            <span className="inline-flex items-center gap-1.5 rounded-md border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) px-2.5 py-1 text-(--obsidian-dashboard-shell-text-muted)">
              <FileSpreadsheet className="size-3.5 text-[#278ecd]" />
              {record.source_sheet}
            </span>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-px border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) sm:grid-cols-4">
          <div className="bg-(--obsidian-dashboard-shell-background) p-4">
            <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">4. Quantity of Milk Poured</span>
            <div className="mt-1.5 flex items-baseline gap-2">
              <span className="inline-flex items-center gap-1 text-lg font-medium tabular-nums">
                <Droplets className="size-4 text-[#278ecd]" />
                {numberFmt.format(record.milk_quantity_liters)} L
              </span>
              {villageAvgMilk > 0 && (
                <span
                  className={cn(
                    "text-[11px] font-medium tabular-nums",
                    milkDiffPct >= 0 ? "text-(--obsidian-dashboard-shell-success)" : "text-(--obsidian-dashboard-shell-warning)",
                  )}
                >
                  {milkDiffPct >= 0 ? `+${milkDiffPct}%` : `${milkDiffPct}%`} vs avg
                </span>
              )}
            </div>
          </div>

          <div className="bg-(--obsidian-dashboard-shell-background) p-4">
            <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">5. Milch Animals – In Milk</span>
            <div className="mt-1.5 flex items-baseline gap-2">
              <span className="text-lg font-medium tabular-nums text-(--obsidian-dashboard-shell-success)">
                {record.milch_animals_in_milk}
              </span>
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{lactatingPct}% lactating</span>
            </div>
          </div>

          <div className="bg-(--obsidian-dashboard-shell-background) p-4">
            <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">6. Milch Animals – Dry</span>
            <div className="mt-1.5 flex items-baseline gap-2">
              <span className="text-lg font-medium tabular-nums">{record.milch_animals_dry}</span>
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                Total herd: {record.total_milch_animals}
              </span>
            </div>
          </div>

          <div className="bg-(--obsidian-dashboard-shell-background) p-4">
            <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Services &amp; Schemes</span>
            <div className="mt-1.5 flex items-center gap-2">
              <span className="text-lg font-medium tabular-nums">
                {record.services_count} / {allServices.length}
              </span>
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">({servicePct}%)</span>
            </div>
            <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)">
              <div className="h-full rounded-full bg-[#81bf41]" style={{ width: `${servicePct}%` }} />
            </div>
          </div>
        </div>

        <div className="p-5">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-xs font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
                Details of Services &amp; Schemes Provided (Columns 7–{allServices.length + 6})
              </h3>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                உறுப்பினர்களுக்கு வழங்கப்படும் / பெறப்பட்ட சேவைகளின் விவரம்
              </p>
            </div>
          </div>

          <div className="flex flex-col gap-4">
            {Object.entries(groupedServices).map(([category, cols]) => {
              const catActiveCount = cols.filter((c) => record.services[c.key]?.received).length;
              return (
                <div
                  key={category}
                  className="overflow-hidden rounded-lg border border-(--obsidian-dashboard-shell-border)"
                >
                  <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/50 px-3 py-2">
                    <span className="flex items-center gap-2 text-xs font-medium">
                      <span
                        className="size-2 rounded-full"
                        style={{ backgroundColor: CATEGORY_COLORS[category] ?? "#2563eb" }}
                      />
                      {category}
                    </span>
                    <span className="text-[11px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                      {catActiveCount} / {cols.length} availed
                    </span>
                  </div>

                  <div className="grid grid-cols-1 gap-px bg-(--obsidian-dashboard-shell-border) sm:grid-cols-2">
                    {cols.map((col) => {
                      const entry = record.services[col.key];
                      const active = !!entry?.received;
                      return (
                        <div
                          key={col.key}
                          className={cn(
                            "flex items-start justify-between gap-3 bg-(--obsidian-dashboard-shell-background) px-3 py-2.5",
                            !active && "opacity-65",
                          )}
                        >
                          <div className="flex min-w-0 items-start gap-2">
                            {active ? (
                              <CheckCircle2 className="mt-0.5 size-3.5 shrink-0 text-(--obsidian-dashboard-shell-success)" />
                            ) : (
                              <CircleDashed className="mt-0.5 size-3.5 shrink-0 text-(--obsidian-dashboard-shell-text-subtle)" />
                            )}
                            <div className="min-w-0">
                              <div className="text-xs font-medium leading-snug">
                                <span className="mr-1 font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">
                                  {col.column_no}.
                                </span>
                                {col.label}
                              </div>
                              <div className="truncate text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                                {col.tamil_label}
                              </div>
                            </div>
                          </div>

                          <div className="shrink-0 text-right">
                            {active ? (
                              <span className="inline-flex items-center rounded border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-2 py-0.5 text-[11px] font-medium text-(--obsidian-dashboard-shell-foreground)">
                                {entry?.detail || "Received"}
                              </span>
                            ) : (
                              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Not availed</span>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>

          {record.remarks && (
            <div className="mt-4 rounded-lg border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 p-3">
              <span className="text-[11px] font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
                Remarks / Notes
              </span>
              <p className="mt-1 text-xs leading-relaxed text-(--obsidian-dashboard-shell-foreground)">{record.remarks}</p>
            </div>
          )}

          <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-(--obsidian-dashboard-shell-border) pt-3 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
            <span>Created by: {record.created_by}</span>
            <span>Updated: {new Date(record.updated_at).toLocaleString()}</span>
          </div>
        </div>
      </div>
    </ShellDialog>
  );
}
