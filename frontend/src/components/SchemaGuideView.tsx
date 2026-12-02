import { MapPin, TableProperties } from "lucide-react";
import { CATEGORY_COLORS, type ColumnMeta, type VillageInfo } from "@/types/membadu";

export function SchemaGuideView({
  coreColumns,
  serviceColumns,
  villages,
  currentVillageId,
}: {
  coreColumns: ColumnMeta[];
  serviceColumns: ColumnMeta[];
  villages: VillageInfo[];
  currentVillageId: string;
}) {
  const allCols = [...coreColumns, ...serviceColumns];

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-5 p-4 sm:p-6">
      {/* 5 Villages Directory */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
          <div>
            <h2 className="text-xs font-medium">Aavin Madurai · 5 Isolated Village Societies</h2>
            <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Each society logs in independently to maintain its dedicated MongoDB collection.
            </p>
          </div>
          <MapPin className="size-4 text-[#278ecd]" />
        </div>
        <div className="grid grid-cols-1 gap-px bg-(--obsidian-dashboard-shell-border) sm:grid-cols-2 lg:grid-cols-5">
          {villages.map((v) => {
            const isCurrent = v.id === currentVillageId;
            return (
              <div key={v.id} className="flex flex-col justify-between bg-(--obsidian-dashboard-shell-background) p-3.5">
                <div>
                  <div className="flex items-center justify-between gap-1">
                    <span className="font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">{v.society_code}</span>
                    {isCurrent && (
                      <span className="rounded bg-(--obsidian-dashboard-shell-muted) px-1.5 py-0.5 text-[10px] font-medium text-(--obsidian-dashboard-shell-success)">
                        Active
                      </span>
                    )}
                  </div>
                  <div className="mt-1.5 text-xs font-medium">{v.name}</div>
                  <div className="text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{v.tamil_name}</div>
                </div>
                <div className="mt-3 border-t border-(--obsidian-dashboard-shell-border) pt-2 font-mono text-[10px] text-(--obsidian-dashboard-shell-text-muted)">
                  ID: {v.default_username}
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* Complete 30-Column Reference */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
          <div>
            <h2 className="text-xs font-medium">Unified 30-Parameter Register Specification (Columns 1–30)</h2>
            <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Exact column order used for Excel consolidation, exports, and database storage.
            </p>
          </div>
          <TableProperties className="size-4 text-(--obsidian-dashboard-shell-accent)" />
        </div>

        <div className="overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-(--obsidian-dashboard-shell-border) text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                <th className="w-16 px-4 py-2.5 font-normal">Col #</th>
                <th className="px-4 py-2.5 font-normal">English Parameter</th>
                <th className="px-4 py-2.5 font-normal">Tamil Label</th>
                <th className="px-4 py-2.5 font-normal">Category</th>
                <th className="px-4 py-2.5 font-normal">Description</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-(--obsidian-dashboard-shell-border)">
              {allCols.map((col) => (
                <tr key={col.key} className="hover:bg-(--obsidian-dashboard-shell-hover)">
                  <td className="px-4 py-2 font-mono text-[11px] font-medium tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
                    #{col.column_no}
                  </td>
                  <td className="px-4 py-2 font-medium">{col.label}</td>
                  <td className="px-4 py-2 text-(--obsidian-dashboard-shell-text-muted)">{col.tamil_label}</td>
                  <td className="whitespace-nowrap px-4 py-2">
                    <span className="inline-flex items-center gap-1.5 text-[11px] text-(--obsidian-dashboard-shell-text-muted)">
                      <span
                        className="size-1.5 rounded-full"
                        style={{ backgroundColor: CATEGORY_COLORS[col.category] ?? "#278ecd" }}
                      />
                      {col.category}
                    </span>
                  </td>
                  <td className="px-4 py-2 text-(--obsidian-dashboard-shell-text-subtle)">{col.description}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
