import { AlertTriangle, CheckCircle2, Download, FileSpreadsheet, Upload } from "lucide-react";
import { useRef, useState } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { commitSpreadsheetImport, downloadExportFile, previewSpreadsheetImport } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { ImportPreviewResponse, VillageUser } from "@/types/membadu";

export function ExcelImportView({
  user,
  onImported,
  onBackToRecords,
}: {
  user: VillageUser;
  onImported: (message: string) => void;
  onBackToRecords: () => void;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [dragging, setDragging] = useState(false);
  const [parsing, setParsing] = useState(false);
  const [committing, setCommitting] = useState(false);
  const [mode, setMode] = useState<"upsert" | "skip_existing">("upsert");
  const [preview, setPreview] = useState<ImportPreviewResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  const handleFile = async (file: File) => {
    setError(null);
    setParsing(true);
    try {
      const result = await previewSpreadsheetImport(file);
      setPreview(result);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to parse spreadsheet");
    } finally {
      setParsing(false);
    }
  };

  const handleCommit = async () => {
    if (!preview || preview.rows.length === 0) return;
    setError(null);
    setCommitting(true);
    try {
      const res = await commitSpreadsheetImport(mode, preview.rows);
      setPreview(null);
      onImported(
        `Consolidated ${res.inserted} new and ${res.updated} updated records (${res.skipped} skipped) into ${user.village_name}`,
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
            Multi-Sheet Excel Consolidation · {user.village_name}
          </span>
          <h2 className="mt-1 text-base font-medium">Import &amp; Unify Excel / CSV Registers</h2>
          <p className="mt-0.5 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
            Upload `.xlsx`, `.xls`, `.ods`, or `.csv` files. Multi-sheet workbooks are scanned sheet-by-sheet and auto-mapped to Columns 1–30 (including Tamil headers and Column 25).
          </p>
        </div>
        <div className="flex items-center gap-2">
          <DashboardButton variant="secondary" size="sm" onClick={() => void downloadExportFile("xlsx", undefined, true)}>
            <Download aria-hidden />
            Blank 30-Col Template
          </DashboardButton>
          <DashboardButton variant="secondary" size="sm" onClick={() => void downloadExportFile("xlsx")}>
            <Download aria-hidden />
            Export Current .xlsx
          </DashboardButton>
          <DashboardButton variant="secondary" size="sm" onClick={onBackToRecords}>
            Back to Records
          </DashboardButton>
        </div>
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
            Supports English &amp; Tamil headers (வ.எண், உறுப்பினர் எண், உறுப்பினர் பெயர், Columns 7–30) or raw 30-column sheets.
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
          {/* Preview Summary Strip */}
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

          {/* Conflict Mode + Commit Actions */}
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
              <DashboardButton variant="secondary" size="sm" onClick={() => setPreview(null)}>
                Discard Preview
              </DashboardButton>
              <DashboardButton variant="primary" size="sm" disabled={committing || preview.rows.length === 0} onClick={handleCommit}>
                <CheckCircle2 aria-hidden />
                {committing ? "Importing to MongoDB..." : `Consolidate ${preview.rows.length} Rows`}
              </DashboardButton>
            </div>
          </div>

          {/* Parsed Rows Preview Table */}
          <div className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
            <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-2.5 text-xs font-medium">
              Preview ({preview.rows.length} parsed rows)
            </div>
            <div className="obsidian-dashboard-shell-scroll max-h-96 overflow-auto">
              <table className="w-full border-collapse text-left text-xs">
                <thead>
                  <tr className="border-b border-(--obsidian-dashboard-shell-border) text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                    <th className="px-3 py-2 font-normal">Status</th>
                    <th className="px-3 py-2 font-normal">Sheet</th>
                    <th className="px-3 py-2 font-normal">Sl. No.</th>
                    <th className="px-3 py-2 font-normal">Member No.</th>
                    <th className="px-3 py-2 font-normal">Member Name</th>
                    <th className="px-3 py-2 font-normal">Milk (L)</th>
                    <th className="px-3 py-2 font-normal">In Milk / Dry</th>
                    <th className="px-3 py-2 font-normal">Services Found</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-(--obsidian-dashboard-shell-border)">
                  {preview.rows.map((r, idx) => {
                    const svcCount = Object.values(r.services).filter((s) => s.received).length;
                    return (
                      <tr key={`${r.sheet_name}-${r.row_number}-${idx}`}>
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
                          {r.warnings.length > 0 && (
                            <span title={r.warnings.join("; ")} className="ml-1 inline-flex align-middle text-(--obsidian-dashboard-shell-warning)">
                              <AlertTriangle className="size-3" />
                            </span>
                          )}
                        </td>
                        <td className="max-w-36 truncate px-3 py-2 text-(--obsidian-dashboard-shell-text-muted)">{r.sheet_name}</td>
                        <td className="px-3 py-2 font-mono tabular-nums">{r.sl_no}</td>
                        <td className="px-3 py-2 font-mono">{r.member_number}</td>
                        <td className="px-3 py-2 font-medium">{r.member_name}</td>
                        <td className="px-3 py-2 tabular-nums">{r.milk_quantity_liters}</td>
                        <td className="px-3 py-2 tabular-nums">
                          {r.milch_animals_in_milk} / {r.milch_animals_dry}
                        </td>
                        <td className="px-3 py-2 tabular-nums">{svcCount} / 24</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
