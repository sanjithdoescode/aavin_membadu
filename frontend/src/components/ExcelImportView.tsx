import { AlertTriangle, CheckCircle2, Download, FileSpreadsheet, Upload } from "lucide-react";
import { memo, type UIEvent, useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { commitSpreadsheetImport, downloadExportFile, previewSpreadsheetImport } from "@/lib/api";
import { cn } from "@/lib/utils";
import type {
  CustomScheme,
  ImportPreviewResponse,
  ImportRowCandidate,
  MilkSocietyInfo,
  VillageInfo,
  VillageUser,
} from "@/types/membadu";

const EMPTY_CUSTOM_SCHEMES: CustomScheme[] = [];
const PREVIEW_ROW_HEIGHT = 36;
const PREVIEW_DEFAULT_VIEWPORT_HEIGHT = 384;
const PREVIEW_OVERSCAN_ROWS = 6;

function countReceivedServices(services: ImportRowCandidate["services"]): number {
  let count = 0;
  for (const key in services) {
    if (Object.prototype.hasOwnProperty.call(services, key) && services[key]?.received) {
      count += 1;
    }
  }
  return count;
}

function computeVisibleRange(
  totalRows: number,
  scrollTop: number,
  viewportHeight: number,
): { startIndex: number; endIndex: number } {
  if (totalRows <= 0) {
    return { startIndex: 0, endIndex: 0 };
  }
  const visibleCount = Math.ceil(viewportHeight / PREVIEW_ROW_HEIGHT);
  const rawStart = Math.floor(Math.max(0, scrollTop) / PREVIEW_ROW_HEIGHT);
  const startIndex = Math.max(0, rawStart - PREVIEW_OVERSCAN_ROWS);
  const endIndex = Math.min(totalRows, rawStart + visibleCount + PREVIEW_OVERSCAN_ROWS);
  return { startIndex, endIndex };
}

const ImportPreviewTable = memo(function ImportPreviewTable({
  rows,
  totalServiceSlots,
}: {
  rows: ImportRowCandidate[];
  totalServiceSlots: number;
}) {
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const [range, setRange] = useState(() =>
    computeVisibleRange(rows.length, 0, PREVIEW_DEFAULT_VIEWPORT_HEIGHT),
  );

  const receivedCounts = useMemo(
    () => rows.map((row) => countReceivedServices(row.services)),
    [rows],
  );

  useLayoutEffect(() => {
    const container = scrollContainerRef.current;
    if (container) {
      container.scrollTop = 0;
    }
    const viewportHeight = container?.clientHeight || PREVIEW_DEFAULT_VIEWPORT_HEIGHT;
    const next = computeVisibleRange(rows.length, 0, viewportHeight);
    setRange((prev) =>
      prev.startIndex === next.startIndex && prev.endIndex === next.endIndex ? prev : next,
    );
  }, [rows]);

  const handleScroll = useCallback(
    (e: UIEvent<HTMLDivElement>) => {
      const target = e.currentTarget;
      const viewportHeight = target.clientHeight || PREVIEW_DEFAULT_VIEWPORT_HEIGHT;
      const next = computeVisibleRange(rows.length, target.scrollTop, viewportHeight);
      setRange((prev) =>
        prev.startIndex === next.startIndex && prev.endIndex === next.endIndex ? prev : next,
      );
    },
    [rows.length],
  );

  const safeStart = Math.min(range.startIndex, rows.length);
  const safeEnd = Math.min(Math.max(range.endIndex, safeStart), rows.length);
  const visibleRows = rows.slice(safeStart, safeEnd);
  const topSpacerHeight = safeStart * PREVIEW_ROW_HEIGHT;
  const bottomSpacerHeight = Math.max(0, rows.length - safeEnd) * PREVIEW_ROW_HEIGHT;

  return (
    <div
      ref={scrollContainerRef}
      onScroll={handleScroll}
      className="obsidian-dashboard-shell-scroll max-h-96 overflow-auto"
    >
      <table className="w-full border-collapse text-left text-xs">
        <thead>
          <tr className="border-b border-(--obsidian-dashboard-shell-border) text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
            <th className="whitespace-nowrap px-3 py-2 font-normal">Status</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Milk Society</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Sheet</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Sl. No.</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Member No.</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Member Name</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Milk (L)</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">In Milk / Dry</th>
            <th className="whitespace-nowrap px-3 py-2 font-normal">Services Found</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-(--obsidian-dashboard-shell-border)">
          {topSpacerHeight > 0 && (
            <tr aria-hidden="true" data-virtual-spacer="top" className="border-0">
              <td colSpan={9} className="border-0 p-0" style={{ height: topSpacerHeight }} />
            </tr>
          )}
          {visibleRows.map((r, offset) => {
            const idx = safeStart + offset;
            const svcCount = receivedCounts[idx] ?? 0;
            return (
              <tr key={`${r.sheet_name}-${r.row_number}-${idx}`} className="h-9">
                <td className="whitespace-nowrap px-3 py-2">
                  <span
                    className={cn(
                      "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium",
                      r.status === "new"
                        ? "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-success)"
                        : "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-warning)",
                    )}
                  >
                    {r.status === "new" ? "New" : "Exists"}
                  </span>
                  {(r.warnings?.length ?? 0) > 0 && (
                    <span
                      title={(r.warnings ?? []).join("; ")}
                      className="ml-1 inline-flex align-middle text-(--obsidian-dashboard-shell-warning)"
                    >
                      <AlertTriangle className="size-3" />
                    </span>
                  )}
                </td>
                <td
                  title={r.society_name || "Default"}
                  className="max-w-36 truncate whitespace-nowrap px-3 py-2 text-(--obsidian-dashboard-shell-text-muted)"
                >
                  {r.society_name || "Default"}
                </td>
                <td
                  title={r.sheet_name}
                  className="max-w-36 truncate whitespace-nowrap px-3 py-2 text-(--obsidian-dashboard-shell-text-muted)"
                >
                  {r.sheet_name}
                </td>
                <td className="whitespace-nowrap px-3 py-2 font-mono tabular-nums">{r.sl_no}</td>
                <td
                  title={r.member_number}
                  className="max-w-36 truncate whitespace-nowrap px-3 py-2 font-mono"
                >
                  {r.member_number}
                </td>
                <td
                  title={r.member_name}
                  className="max-w-48 truncate whitespace-nowrap px-3 py-2 font-medium"
                >
                  {r.member_name}
                </td>
                <td className="whitespace-nowrap px-3 py-2 tabular-nums">
                  {r.milk_quantity_liters}
                </td>
                <td className="whitespace-nowrap px-3 py-2 tabular-nums">
                  {r.milch_animals_in_milk} / {r.milch_animals_dry}
                </td>
                <td className="whitespace-nowrap px-3 py-2 tabular-nums">
                  {svcCount} / {totalServiceSlots}
                </td>
              </tr>
            );
          })}
          {bottomSpacerHeight > 0 && (
            <tr aria-hidden="true" data-virtual-spacer="bottom" className="border-0">
              <td colSpan={9} className="border-0 p-0" style={{ height: bottomSpacerHeight }} />
            </tr>
          )}
        </tbody>
      </table>
    </div>
  );
});

export function ExcelImportView({
  user,
  villages,
  milkSocieties,
  customSchemes = EMPTY_CUSTOM_SCHEMES,
  defaultVillageId,
  defaultSocietyId,
  onImported,
  onBackToRecords,
}: {
  user: VillageUser;
  villages: VillageInfo[];
  milkSocieties: MilkSocietyInfo[];
  customSchemes?: CustomScheme[];
  defaultVillageId?: string;
  defaultSocietyId?: string;
  onImported: (message: string) => void;
  onBackToRecords: () => void;
}) {
  const isAdmin = user.role === "admin";
  const isSocietyUser = user.role === "society_user";

  const [villageId, setVillageId] = useState<string>(
    isAdmin
      ? defaultVillageId && defaultVillageId !== "all"
        ? defaultVillageId
        : villages[0]?.id ?? "thirumanagalam"
      : user.village_id,
  );

  const villageSocieties = useMemo(
    () => milkSocieties.filter((s) => s.village_id === villageId),
    [milkSocieties, villageId],
  );

  const [societyId, setSocietyId] = useState<string>(
    isSocietyUser
      ? user.society_id ?? ""
      : defaultSocietyId && defaultSocietyId !== "all"
        ? defaultSocietyId
        : villageSocieties[0]?.society_id ?? "",
  );

  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);
  const [parsing, setParsing] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [mode, setMode] = useState<"upsert" | "skip_existing">("upsert");
  const [preview, setPreview] = useState<ImportPreviewResponse | null>(null);
  const [selectedFile, setSelectedFile] = useState<File | null>(null);
  const [error, setError] = useState<string | null>(null);

  const totalServiceSlots = useMemo(
    () => 24 + customSchemes.filter((c) => c.active).length,
    [customSchemes],
  );

  const clearPreview = () => {
    setPreview(null);
    setSelectedFile(null);
    if (inputRef.current) {
      inputRef.current.value = "";
    }
  };

  const handleFile = async (file: File) => {
    setError(null);
    setParsing(true);
    try {
      const resolvedSoc = societyId || villageSocieties[0]?.society_id;
      const result = await previewSpreadsheetImport(file, villageId, resolvedSoc);
      setPreview(result);
      setSelectedFile(file);
    } catch (err) {
      setPreview(null);
      setSelectedFile(null);
      setError(err instanceof Error ? err.message : "Failed to parse spreadsheet");
    } finally {
      setParsing(false);
    }
  };

  const handleCommit = async () => {
    if (!preview || !selectedFile || preview.total_rows === 0) return;
    setError(null);
    setCommitting(true);
    try {
      const resolvedSoc = societyId || villageSocieties[0]?.society_id;
      const res = await commitSpreadsheetImport(selectedFile, mode, villageId, resolvedSoc);
      clearPreview();
      onImported(
        `Consolidated ${res.inserted} new and ${res.updated} updated records (${res.skipped} skipped) into ${villageId}`,
      );
      onBackToRecords();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save imported records");
    } finally {
      setCommitting(false);
    }
  };

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-5 p-4 sm:p-6">
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 p-4">
        <div>
          <span className="text-[11px] font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
            Multi-Sheet Excel Consolidation · {villageId}
          </span>
          <h2 className="mt-1 text-base font-medium">Import &amp; Unify Excel / CSV Registers</h2>
          <p className="mt-0.5 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
            Upload `.xlsx`, `.xls`, `.ods`, or `.csv` (up to 25 MB). Multi-sheet workbooks auto-map Milk Society, Columns 1–30 (Tamil + English), and dynamic custom schemes.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <DashboardButton
            variant="secondary"
            size="sm"
            onClick={() => void downloadExportFile("xlsx", undefined, true, { village_id: villageId })}
          >
            <Download aria-hidden />
            Blank Template
          </DashboardButton>
          <DashboardButton
            variant="secondary"
            size="sm"
            onClick={() => void downloadExportFile("xlsx", undefined, false, { village_id: villageId, society_id: societyId })}
          >
            <Download aria-hidden />
            Export .xlsx
          </DashboardButton>
          <DashboardButton variant="secondary" size="sm" onClick={onBackToRecords}>
            Back to Records
          </DashboardButton>
        </div>
      </div>

      {/* Target Village & Default Milk Society Selector */}
      <div className="grid grid-cols-1 gap-3 rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) p-4 sm:grid-cols-2">
        {isAdmin && (
          <label className="flex flex-col gap-1 text-xs">
            <span className="font-medium text-(--obsidian-dashboard-shell-text-muted)">Target Village</span>
            <select
              value={villageId}
              onChange={(e) => {
                const vid = e.target.value;
                setVillageId(vid);
                const first = milkSocieties.find((s) => s.village_id === vid);
                setSocietyId(first?.society_id ?? "");
                clearPreview();
              }}
              className="h-9 rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none"
            >
              {villages.map((v) => (
                <option key={v.id} value={v.id}>
                  {v.name} ({v.society_code})
                </option>
              ))}
            </select>
          </label>
        )}
        <label className="flex flex-col gap-1 text-xs">
          <span className="font-medium text-(--obsidian-dashboard-shell-text-muted)">
            Default Milk Society (used when sheet has no Society column)
          </span>
          <select
            value={societyId || villageSocieties[0]?.society_id || ""}
            disabled={isSocietyUser}
            onChange={(e) => {
              setSocietyId(e.target.value);
              clearPreview();
            }}
            className="h-9 rounded-md bg-(--obsidian-dashboard-shell-control) px-2.5 text-xs shadow-(--obsidian-dashboard-shell-control-shadow) outline-none"
          >
            {villageSocieties.map((s) => (
              <option key={s.society_id} value={s.society_id}>
                {s.code} · {s.name}
              </option>
            ))}
          </select>
        </label>
      </div>

      {/* Dropzone */}
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragging(false);
          const file = e.dataTransfer.files?.[0];
          if (file) void handleFile(file);
        }}
        className={cn(
          "flex flex-col items-center justify-center gap-3 rounded-xl border border-dashed px-6 py-10 text-center transition-colors",
          dragging
            ? "border-(--obsidian-dashboard-shell-accent) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-accent)_8%,transparent)]"
            : "border-(--obsidian-dashboard-shell-border-strong) bg-(--obsidian-dashboard-shell-muted)/25",
        )}
      >
        <span className="grid size-11 place-items-center rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) shadow-(--obsidian-dashboard-shell-control-shadow)">
          <FileSpreadsheet className="size-5 text-[#278ecd]" />
        </span>
        <div>
          <p className="text-sm font-medium">
            {parsing ? "Parsing Excel sheets in Rust backend..." : "Drop an Excel (.xlsx / .xls) or CSV file here"}
          </p>
          <p className="mt-1 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
            Supports English &amp; Tamil headers (வ.எண், உறுப்பினர் எண், உறுப்பினர் பெயர், பால் சங்கம், Columns 7–30) or raw 30-column sheets.
          </p>
        </div>
        <input
          ref={inputRef}
          type="file"
          accept=".xlsx,.xls,.ods,.csv"
          className="hidden"
          onChange={(e) => {
            const file = e.target.files?.[0];
            if (file) void handleFile(file);
          }}
        />
        <DashboardButton variant="primary" size="sm" disabled={parsing} onClick={() => inputRef.current?.click()}>
          <Upload aria-hidden />
          Choose Spreadsheet File
        </DashboardButton>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-lg border border-(--obsidian-dashboard-shell-danger) bg-[color-mix(in_oklab,var(--obsidian-dashboard-shell-danger)_10%,transparent)] px-3.5 py-2.5 text-xs text-(--obsidian-dashboard-shell-danger)"
        >
          {error}
        </div>
      )}

      {preview && (
        <div className="flex flex-col gap-4">
          <div className="grid grid-cols-2 gap-px overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) sm:grid-cols-4">
            <div className="bg-(--obsidian-dashboard-shell-background) p-3.5">
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">File / Sheets</span>
              <div className="mt-1 truncate text-sm font-medium">{preview.sheets_detected.length} sheet(s)</div>
              <div className="truncate text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{preview.filename}</div>
            </div>
            <div className="bg-(--obsidian-dashboard-shell-background) p-3.5">
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">New Members</span>
              <div className="mt-1 text-sm font-medium tabular-nums text-(--obsidian-dashboard-shell-success)">
                {preview.new_count}
              </div>
              <div className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Will be inserted</div>
            </div>
            <div className="bg-(--obsidian-dashboard-shell-background) p-3.5">
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Existing Member IDs</span>
              <div className="mt-1 text-sm font-medium tabular-nums text-(--obsidian-dashboard-shell-warning)">
                {preview.existing_count}
              </div>
              <div className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Duplicate check matched</div>
            </div>
            <div className="bg-(--obsidian-dashboard-shell-background) p-3.5">
              <span className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">Mapped Columns</span>
              <div className="mt-1 text-sm font-medium tabular-nums">{preview.matched_columns.length}</div>
              <div className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                {preview.skipped_rows} summary/blank rows ignored
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-(--obsidian-dashboard-shell-border) p-4">
            <div className="flex flex-wrap items-center gap-2 text-xs">
              <span className="text-(--obsidian-dashboard-shell-text-muted)">When Member Number already exists:</span>
              <button
                type="button"
                onClick={() => setMode("upsert")}
                className={cn(
                  "cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium",
                  mode === "upsert"
                    ? "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow)"
                    : "text-(--obsidian-dashboard-shell-text-subtle) hover:bg-(--obsidian-dashboard-shell-hover)",
                )}
              >
                Update existing &amp; insert new
              </button>
              <button
                type="button"
                onClick={() => setMode("skip_existing")}
                className={cn(
                  "cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium",
                  mode === "skip_existing"
                    ? "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow)"
                    : "text-(--obsidian-dashboard-shell-text-subtle) hover:bg-(--obsidian-dashboard-shell-hover)",
                )}
              >
                Skip existing, insert new only
              </button>
            </div>
            <div className="flex items-center gap-2">
              <DashboardButton variant="secondary" size="sm" onClick={clearPreview}>
                Discard Preview
              </DashboardButton>
              <DashboardButton
                variant="primary"
                size="sm"
                disabled={committing || !selectedFile || preview.total_rows === 0}
                onClick={handleCommit}
              >
                <CheckCircle2 aria-hidden />
                {committing ? "Importing to MongoDB..." : `Consolidate ${preview.total_rows} Rows`}
              </DashboardButton>
            </div>
          </div>

          <div className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-2.5 text-xs font-medium">
              <span>Preview ({preview.total_rows} parsed rows)</span>
              {preview.total_rows > preview.preview_limit && (
                <span className="font-normal text-(--obsidian-dashboard-shell-text-subtle)">
                  Showing first {preview.preview_limit} of {preview.total_rows} parsed rows
                </span>
              )}
            </div>
            <ImportPreviewTable rows={preview.rows} totalServiceSlots={totalServiceSlots} />
          </div>
        </div>
      )}
    </div>
  );
}
