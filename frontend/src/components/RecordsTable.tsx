import {
  ArrowDown,
  ArrowUp,
  Building2,
  ChevronsUpDown,
  Droplets,
  Ellipsis,
  Eye,
  FileSpreadsheet,
  Pencil,
  Trash2,
} from "lucide-react";
import { Fragment, useEffect, useMemo, useRef, type MouseEvent } from "react";
import {
  DashboardButton,
  DashboardMenu,
  DashboardMenuContent,
  DashboardMenuItem,
  DashboardMenuSeparator,
  DashboardMenuTrigger,
} from "@/components/block/dashboard-shell";
import { ShellCheckbox } from "@/components/shared/ObsidianPrimitives";
import { cn } from "@/lib/utils";
import type { ColumnMeta, CustomScheme, MemberRecord } from "@/types/membadu";

export type RecordSortKey = "sl_no" | "member_number" | "name" | "society" | "milk" | "in_milk" | "dry" | "services" | "updated";
export type RecordSortState = { key: RecordSortKey; order: "asc" | "desc" };

const cell = "px-3 py-2.5 align-middle @lg/table:px-4";
const hideBelow = {
  md: "hidden @md/table:table-cell",
  lg: "hidden @lg/table:table-cell",
  xl: "hidden @xl/table:table-cell",
  "2xl": "hidden @2xl/table:table-cell",
};

const numberFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 2 });

function SortHeader({
  label,
  sortKey,
  sort,
  onSort,
  className,
}: {
  label: string;
  sortKey: RecordSortKey;
  sort: RecordSortState;
  onSort: (key: RecordSortKey) => void;
  className?: string;
}) {
  const isActive = sort.key === sortKey;
  const Icon = !isActive ? ChevronsUpDown : sort.order === "asc" ? ArrowUp : ArrowDown;

  return (
    <th scope="col" aria-sort={isActive ? (sort.order === "asc" ? "ascending" : "descending") : undefined} className={cn(cell, "font-normal", className)}>
      <button
        type="button"
        onClick={() => onSort(sortKey)}
        className={cn(
          "-mx-1.5 inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-1 outline-none transition-colors duration-150 hover:bg-(--obsidian-dashboard-shell-muted) hover:text-(--obsidian-dashboard-shell-foreground) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)",
          isActive && "font-medium text-(--obsidian-dashboard-shell-accent-text)",
        )}
      >
        {label}
        <Icon aria-hidden className={cn("size-3", !isActive && "opacity-60")} />
      </button>
    </th>
  );
}

export function RecordsTable({
  records,
  serviceColumns,
  customSchemes = [],
  groupBySociety = false,
  matrixMode,
  selectedIds,
  maxMilkInView,
  sort,
  onSort,
  onSelectSociety,
  onToggle,
  onToggleAll,
  onViewDetail,
  onEdit,
  onDelete,
}: {
  records: MemberRecord[];
  serviceColumns: ColumnMeta[];
  customSchemes?: CustomScheme[];
  groupBySociety?: boolean;
  matrixMode: boolean;
  selectedIds: string[];
  maxMilkInView: number;
  sort: RecordSortState;
  onSort: (key: RecordSortKey) => void;
  onSelectSociety?: (societyId: string) => void;
  onToggle: (id: string) => void;
  onToggleAll: () => void;
  onViewDetail: (record: MemberRecord) => void;
  onEdit: (record: MemberRecord) => void;
  onDelete: (record: MemberRecord) => void;
}) {
  const selectAllRef = useRef<HTMLInputElement>(null);
  const selectedCount = records.filter((r) => selectedIds.includes(r.id)).length;
  const allSelected = records.length > 0 && selectedCount === records.length;

  useEffect(() => {
    if (selectAllRef.current) {
      selectAllRef.current.indeterminate = selectedCount > 0 && !allSelected;
    }
  }, [allSelected, selectedCount]);

  const activeCustom = useMemo(() => customSchemes.filter((c) => c.active), [customSchemes]);
  const totalServiceSlots = serviceColumns.length + activeCustom.length;

  const groupedSections = useMemo(() => {
    if (!groupBySociety) return null;
    const map = new Map<
      string,
      { societyId: string; code: string; name: string; villageId: string; rows: MemberRecord[]; milkSum: number }
    >();
    for (const r of records) {
      const key = r.society_id || r.village_id;
      const existing = map.get(key);
      if (existing) {
        existing.rows.push(r);
        existing.milkSum += r.milk_quantity_liters;
      } else {
        map.set(key, {
          societyId: key,
          code: r.society_code || r.village_id.toUpperCase(),
          name: r.society_name || r.village_id,
          villageId: r.village_id,
          rows: [r],
          milkSum: r.milk_quantity_liters,
        });
      }
    }
    return Array.from(map.values());
  }, [groupBySociety, records]);

  const onRowClick = (event: MouseEvent<HTMLTableRowElement>, record: MemberRecord) => {
    if ((event.target as HTMLElement).closest("button, a, input, [role='menuitem'], [data-checkbox-cell]")) return;
    onViewDetail(record);
  };

  if (matrixMode) {
    return (
      <div className="obsidian-dashboard-shell-scroll w-full overflow-x-auto border-t border-(--obsidian-dashboard-shell-border)">
        <table className="w-max min-w-full border-collapse text-left text-xs">
          <thead>
            <tr className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/50 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              <th className="sticky left-0 z-20 w-10 bg-(--obsidian-dashboard-shell-background) py-2.5 pl-3 pr-2">
                <ShellCheckbox ref={selectAllRef} checked={allSelected} onChange={onToggleAll} label="Select all rows" />
              </th>
              <th className="sticky left-10 z-20 min-w-16 bg-(--obsidian-dashboard-shell-background) px-2.5 py-2.5 font-medium text-(--obsidian-dashboard-shell-foreground)">
                1. Sl. No.
              </th>
              <th className="sticky left-26 z-20 min-w-28 bg-(--obsidian-dashboard-shell-background) px-2.5 py-2.5 font-medium text-(--obsidian-dashboard-shell-foreground)">
                2. Member No.
              </th>
              <th className="sticky left-54 z-20 min-w-44 border-r border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) px-3 py-2.5 font-medium text-(--obsidian-dashboard-shell-foreground)">
                3. Member Name
              </th>
              <th className="whitespace-nowrap px-3 py-2.5 font-medium">Milk Society</th>
              <th className="whitespace-nowrap px-3 py-2.5 font-medium">4. Milk Poured (L)</th>
              <th className="whitespace-nowrap px-3 py-2.5 font-medium">5. In Milk</th>
              <th className="whitespace-nowrap px-3 py-2.5 font-medium">6. Dry</th>
              {serviceColumns.map((col) => (
                <th key={col.key} title={`${col.label} (${col.tamil_label})`} className="max-w-36 whitespace-nowrap px-3 py-2.5 font-normal">
                  <span className="font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">{col.column_no}. </span>
                  {col.column_no === 25 ? "Col 25 (Blank)" : col.label}
                </th>
              ))}
              {activeCustom.map((cs) => (
                <th key={cs.key} title={`${cs.label} (${cs.tamil_label})`} className="max-w-36 whitespace-nowrap px-3 py-2.5 font-normal">
                  <span className="font-mono text-[10px] text-[#278ecd]">{cs.code}. </span>
                  {cs.label}
                </th>
              ))}
              <th className="whitespace-nowrap px-3 py-2.5 font-normal">Source Sheet</th>
              <th className="w-10 px-3 py-2.5 text-right font-normal">
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {records.map((r) => {
              const isSelected = selectedIds.includes(r.id);
              return (
                <tr
                  key={r.id}
                  data-selected={isSelected}
                  onClick={(e) => onRowClick(e, r)}
                  className="group/row cursor-pointer border-b border-(--obsidian-dashboard-shell-border) transition-colors duration-150 hover:bg-(--obsidian-dashboard-shell-hover) data-[selected=true]:bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-accent)_9%,transparent)]"
                >
                  <td
                    data-checkbox-cell
                    className="sticky left-0 z-10 w-10 bg-(--obsidian-dashboard-shell-background) py-2 pl-3 pr-2 group-hover/row:bg-(--obsidian-dashboard-shell-muted)/50"
                  >
                    <ShellCheckbox checked={isSelected} onChange={() => onToggle(r.id)} label={`Select ${r.member_name}`} />
                  </td>
                  <td className="sticky left-10 z-10 min-w-16 bg-(--obsidian-dashboard-shell-background) px-2.5 py-2 font-mono tabular-nums group-hover/row:bg-(--obsidian-dashboard-shell-muted)/50">
                    {r.sl_no}
                  </td>
                  <td className="sticky left-26 z-10 min-w-28 bg-(--obsidian-dashboard-shell-background) px-2.5 py-2 font-mono text-(--obsidian-dashboard-shell-text-muted) group-hover/row:bg-(--obsidian-dashboard-shell-muted)/50">
                    {r.member_number}
                  </td>
                  <td className="sticky left-54 z-10 min-w-44 border-r border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) px-3 py-2 font-medium group-hover/row:bg-(--obsidian-dashboard-shell-muted)/50">
                    {r.member_name}
                  </td>
                  <td className="whitespace-nowrap px-3 py-2 text-(--obsidian-dashboard-shell-text-muted)">
                    <span className="font-mono text-[10px] text-[#278ecd]">{r.society_code}</span> · {r.society_name}
                  </td>
                  <td className="whitespace-nowrap px-3 py-2 font-medium tabular-nums">{numberFmt.format(r.milk_quantity_liters)} L</td>
                  <td className="whitespace-nowrap px-3 py-2 tabular-nums">{r.milch_animals_in_milk}</td>
                  <td className="whitespace-nowrap px-3 py-2 tabular-nums text-(--obsidian-dashboard-shell-text-muted)">{r.milch_animals_dry}</td>
                  {serviceColumns.map((col) => {
                    const entry = r.services[col.key];
                    const active = !!entry?.received;
                    return (
                      <td key={col.key} className="max-w-40 truncate whitespace-nowrap px-3 py-2">
                        {active ? (
                          <span className="inline-flex items-center gap-1 rounded border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 text-[11px] text-(--obsidian-dashboard-shell-foreground)">
                            <span className="size-1.5 rounded-full bg-(--obsidian-dashboard-shell-success)" />
                            {entry?.detail || "Yes"}
                          </span>
                        ) : (
                          <span className="text-(--obsidian-dashboard-shell-text-subtle)">—</span>
                        )}
                      </td>
                    );
                  })}
                  {activeCustom.map((cs) => {
                    const entry = r.services[cs.key];
                    const active = !!entry?.received;
                    return (
                      <td key={cs.key} className="max-w-40 truncate whitespace-nowrap px-3 py-2">
                        {active ? (
                          <span className="inline-flex items-center gap-1 rounded border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 text-[11px] text-(--obsidian-dashboard-shell-foreground)">
                            <span className="size-1.5 rounded-full bg-[#278ecd]" />
                            {entry?.detail || "Yes"}
                          </span>
                        ) : (
                          <span className="text-(--obsidian-dashboard-shell-text-subtle)">—</span>
                        )}
                      </td>
                    );
                  })}
                  <td className="whitespace-nowrap px-3 py-2 text-(--obsidian-dashboard-shell-text-muted)">{r.source_sheet}</td>
                  <td className="px-3 py-2 text-right">
                    <RowMenu record={r} onViewDetail={onViewDetail} onEdit={onEdit} onDelete={onDelete} />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    );
  }

  const renderRow = (r: MemberRecord) => {
    const isSelected = selectedIds.includes(r.id);
    const pctMilk = maxMilkInView > 0 ? Math.min(100, Math.round((r.milk_quantity_liters / maxMilkInView) * 100)) : 0;
    const allServices = [
      ...serviceColumns.map((col) => ({ key: col.key, label: col.column_no === 25 ? "Col 25" : col.label })),
      ...activeCustom.map((cs) => ({ key: cs.key, label: cs.label })),
    ];
    const activeServiceLabels = allServices
      .filter((col) => r.services[col.key]?.received)
      .slice(0, 3)
      .map((col) => col.label);

    return (
      <tr
        key={r.id}
        data-selected={isSelected}
        onClick={(e) => onRowClick(e, r)}
        className="group/row cursor-pointer border-b border-(--obsidian-dashboard-shell-border) transition-colors duration-150 last:border-b-0 hover:bg-(--obsidian-dashboard-shell-hover) data-[selected=true]:bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-accent)_9%,transparent)]"
      >
        <td
          data-checkbox-cell
          className="relative w-10 py-2.5 pl-3 pr-0 align-middle before:absolute before:inset-y-1 before:left-0 before:w-0.5 before:scale-y-0 before:rounded-full before:bg-(--obsidian-dashboard-shell-accent) before:transition-[scale] before:duration-200 before:ease-[cubic-bezier(0.25,1,0.5,1)] group-data-[selected=true]/row:before:scale-y-100 @lg/table:pl-4"
        >
          <ShellCheckbox checked={isSelected} onChange={() => onToggle(r.id)} label={`Select ${r.member_name}`} />
        </td>

        <td className={cell}>
          <div className="flex min-w-0 items-center gap-2.5">
            <span className="inline-flex h-6 min-w-7 shrink-0 items-center justify-center rounded-md border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted) px-1.5 font-mono text-[11px] font-medium tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
              #{r.sl_no}
            </span>
            <div className="flex min-w-0 flex-col gap-0.5">
              <span className="truncate font-medium leading-snug text-(--obsidian-dashboard-shell-foreground)">{r.member_name}</span>
              <span className="truncate font-mono text-[11px] leading-none text-(--obsidian-dashboard-shell-text-subtle)">
                {r.member_number}
                {!groupBySociety && r.society_code ? ` · ${r.society_code}` : ""}
              </span>
            </div>
          </div>
        </td>

        <td className={cn(cell, hideBelow.md, "whitespace-nowrap")}>
          <span className="inline-flex items-center gap-1.5 text-xs text-(--obsidian-dashboard-shell-text-muted)">
            <span className="rounded border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/60 px-1.5 py-0.5 font-mono text-[10px] text-[#278ecd]">
              {r.society_code || r.village_id}
            </span>
            <span className="max-w-36 truncate">{r.society_name || r.village_id}</span>
          </span>
        </td>

        <td className={cn(cell, "whitespace-nowrap")}>
          <div className="flex items-center gap-2.5">
            <div className="hidden h-1.5 w-14 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted) @sm/table:block">
              <div
                className="h-full rounded-full bg-[#278ecd] transition-[width] duration-300"
                style={{ width: `${pctMilk}%` }}
              />
            </div>
            <span className="inline-flex items-center gap-1 text-xs font-medium tabular-nums">
              <Droplets className="size-3 text-[#278ecd]" />
              {numberFmt.format(r.milk_quantity_liters)} L
            </span>
          </div>
        </td>

        <td className={cn(cell, hideBelow.md, "whitespace-nowrap")}>
          <div className="flex items-center gap-1.5 text-xs">
            <span className="inline-flex items-center gap-1 rounded-md border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 tabular-nums">
              <span className="size-1.5 rounded-full bg-(--obsidian-dashboard-shell-success)" />
              {r.milch_animals_in_milk} In Milk
            </span>
            <span className="inline-flex items-center gap-1 rounded-md border border-(--obsidian-dashboard-shell-border) px-1.5 py-0.5 tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
              {r.milch_animals_dry} Dry
            </span>
          </div>
        </td>

        <td className={cn(cell, hideBelow.lg)}>
          <div className="flex flex-wrap items-center gap-1">
            <span className="inline-flex items-center rounded-md border border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 text-[11px] font-medium tabular-nums">
              {r.services_count}/{totalServiceSlots}
            </span>
            {activeServiceLabels.map((lbl) => (
              <span
                key={lbl}
                className="hidden rounded border border-(--obsidian-dashboard-shell-border) px-1.5 py-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-muted) @2xl/table:inline-flex"
              >
                {lbl}
              </span>
            ))}
            {r.services_count > 3 && (
              <span className="hidden text-[11px] text-(--obsidian-dashboard-shell-text-subtle) @2xl/table:inline">
                +{r.services_count - 3} more
              </span>
            )}
          </div>
        </td>

        <td className={cn(cell, hideBelow.xl, "whitespace-nowrap")}>
          <span className="inline-flex items-center gap-1 text-xs text-(--obsidian-dashboard-shell-text-muted)">
            <FileSpreadsheet className="size-3 text-(--obsidian-dashboard-shell-text-subtle)" />
            <span className="max-w-36 truncate">{r.source_sheet}</span>
          </span>
        </td>

        <td className="w-24 py-2.5 pl-0 pr-3 text-right align-middle @lg/table:pr-4">
          <div className="inline-flex items-center justify-end gap-1">
            <DashboardButton
              variant="ghost"
              size="icon"
              className="size-7"
              aria-label={`View full details for ${r.member_name}`}
              onClick={() => onViewDetail(r)}
            >
              <Eye aria-hidden />
            </DashboardButton>
            <RowMenu record={r} onViewDetail={onViewDetail} onEdit={onEdit} onDelete={onDelete} />
          </div>
        </td>
      </tr>
    );
  };

  return (
    <table className="w-full border-collapse text-left text-sm">
      <thead>
        <tr className="border-y border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-sidebar) text-xs text-(--obsidian-dashboard-shell-text-subtle)">
          <th scope="col" className="w-10 py-2.5 pl-3 pr-0 @lg/table:pl-4">
            <ShellCheckbox ref={selectAllRef} checked={allSelected} onChange={onToggleAll} label="Select all records in view" />
          </th>
          <SortHeader label="Sl. / Member" sortKey="sl_no" sort={sort} onSort={onSort} />
          <SortHeader label="Milk Society" sortKey="society" sort={sort} onSort={onSort} className={hideBelow.md} />
          <SortHeader label="Milk Poured" sortKey="milk" sort={sort} onSort={onSort} />
          <SortHeader label="Milch Animals" sortKey="in_milk" sort={sort} onSort={onSort} className={hideBelow.md} />
          <SortHeader label="Services" sortKey="services" sort={sort} onSort={onSort} className={hideBelow.lg} />
          <th scope="col" className={cn(cell, hideBelow.xl, "font-normal")}>
            Source Sheet
          </th>
          <th scope="col" className="w-24 py-2.5 pl-0 pr-3 text-right font-normal @lg/table:pr-4">
            <span className="sr-only">Actions</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {groupedSections ? (
          groupedSections.map((group) => (
            <Fragment key={group.societyId}>
              <tr className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/55">
                <td colSpan={8} className="px-3 py-2 @lg/table:px-4">
                  <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                    <button
                      type="button"
                      onClick={() => onSelectSociety?.(group.societyId)}
                      className="inline-flex cursor-pointer items-center gap-2 font-medium text-(--obsidian-dashboard-shell-foreground) hover:text-[#278ecd]"
                    >
                      <Building2 className="size-3.5 text-[#278ecd]" />
                      <span className="font-mono text-[11px] text-[#278ecd]">{group.code}</span>
                      <span>{group.name}</span>
                    </button>
                    <span className="text-[11px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                      {group.rows.length} {group.rows.length === 1 ? "member" : "members"} · {numberFmt.format(group.milkSum)} L
                    </span>
                  </div>
                </td>
              </tr>
              {group.rows.map(renderRow)}
            </Fragment>
          ))
        ) : (
          records.map(renderRow)
        )}
      </tbody>
    </table>
  );
}

function RowMenu({
  record,
  onViewDetail,
  onEdit,
  onDelete,
}: {
  record: MemberRecord;
  onViewDetail: (record: MemberRecord) => void;
  onEdit: (record: MemberRecord) => void;
  onDelete: (record: MemberRecord) => void;
}) {
  return (
    <DashboardMenu>
      <DashboardMenuTrigger asChild>
        <DashboardButton variant="ghost" size="icon" aria-label={`Actions for ${record.member_name}`} className="size-7">
          <Ellipsis aria-hidden />
        </DashboardButton>
      </DashboardMenuTrigger>
      <DashboardMenuContent align="end" className="min-w-44">
        <DashboardMenuItem onSelect={() => onViewDetail(record)}>
          <Eye aria-hidden />
          View all parameters
        </DashboardMenuItem>
        <DashboardMenuItem onSelect={() => onEdit(record)}>
          <Pencil aria-hidden />
          Edit record
        </DashboardMenuItem>
        <DashboardMenuSeparator />
        <DashboardMenuItem
          onSelect={() => onDelete(record)}
          className="text-(--obsidian-dashboard-shell-danger) data-[highlighted]:text-(--obsidian-dashboard-shell-danger)"
        >
          <Trash2 aria-hidden />
          Delete record
        </DashboardMenuItem>
      </DashboardMenuContent>
    </DashboardMenu>
  );
}
