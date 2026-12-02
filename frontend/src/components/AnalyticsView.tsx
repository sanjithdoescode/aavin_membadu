import { Award, Droplets, FileSpreadsheet, Layers, Milk, TrendingUp, Users } from "lucide-react";
import { useMemo, useState } from "react";
import { DashboardButton } from "@/components/block/dashboard-shell";
import { cn } from "@/lib/utils";
import { CATEGORY_COLORS, type VillageAnalytics } from "@/types/membadu";

const numFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 1 });

export function AnalyticsView({
  analytics,
  loading,
  onFilterByService,
  onInspectRecord,
  onGoToRecords,
}: {
  analytics: VillageAnalytics | null;
  loading: boolean;
  onFilterByService: (serviceKey: string) => void;
  onInspectRecord: (recordId: string) => void;
  onGoToRecords: () => void;
}) {
  const [serviceSort, setServiceSort] = useState<"adoption" | "column">("adoption");
  const [selectedCategory, setSelectedCategory] = useState<string>("all");
  const [hoveredBucket, setHoveredBucket] = useState<string | null>(null);
  const [hoveredHerd, setHoveredHerd] = useState<string | null>(null);

  const categories = useMemo(() => {
    if (!analytics) return ["all"];
    return ["all", ...analytics.category_breakdown.map((c) => c.category)];
  }, [analytics]);

  const displayedServices = useMemo(() => {
    if (!analytics) return [];
    const list = analytics.service_adoption.filter(
      (s) => selectedCategory === "all" || s.category === selectedCategory,
    );
    if (serviceSort === "adoption") {
      return [...list].sort((a, b) => b.count - a.count || a.column_no - b.column_no);
    }
    return [...list].sort((a, b) => a.column_no - b.column_no);
  }, [analytics, selectedCategory, serviceSort]);

  if (loading && !analytics) {
    return (
      <div className="flex flex-1 items-center justify-center p-12 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
        Computing village analytics from MongoDB...
      </div>
    );
  }

  if (!analytics || analytics.total_members === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 p-12 text-center">
        <p className="text-sm font-medium">No records available to visualize yet</p>
        <p className="text-xs text-(--obsidian-dashboard-shell-text-subtle)">
          Add records through the form or import Excel sheets to populate village visualizations.
        </p>
        <DashboardButton variant="primary" size="sm" onClick={onGoToRecords}>
          Go to Records
        </DashboardButton>
      </div>
    );
  }

  const maxBucketMembers = Math.max(1, ...analytics.milk_distribution.map((b) => b.members));
  const maxHerdAvg = Math.max(1, ...analytics.herd_buckets.map((b) => b.avg_milk_liters));
  const maxProducerMilk = Math.max(1, ...analytics.top_producers.map((p) => p.milk_quantity_liters));

  // Donut SVG geometry for In Milk vs Dry
  const radius = 44;
  const circumference = 2 * Math.PI * radius;
  const inMilkRatio = analytics.total_animals > 0 ? analytics.total_in_milk / analytics.total_animals : 0;
  const inMilkStroke = inMilkRatio * circumference;
  const dryStroke = circumference - inMilkStroke;

  return (
    <div className="flex flex-col gap-5 p-4 sm:p-6">
      {/* KPI Strip matching ObsidianUI gap-px divider grid */}
      <div className="grid grid-cols-1 gap-px overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) sm:grid-cols-2 xl:grid-cols-4">
        <KpiCard
          icon={<Users className="size-4 text-[#278ecd]" />}
          label="Total Village Members"
          value={String(analytics.total_members)}
          sub={`${analytics.source_sheets.length} consolidated source sheets`}
        />
        <KpiCard
          icon={<Droplets className="size-4 text-[#278ecd]" />}
          label="Total Milk Poured"
          value={`${numFmt.format(analytics.total_milk_liters)} L`}
          sub={`Avg ${numFmt.format(analytics.avg_milk_liters)} L / member · Peak ${numFmt.format(analytics.max_milk_liters)} L`}
        />
        <KpiCard
          icon={<Milk className="size-4 text-[#81bf41]" />}
          label="Milch Animals (In Milk / Dry)"
          value={`${analytics.total_in_milk} / ${analytics.total_dry}`}
          sub={`${analytics.lactating_ratio_pct}% lactating (${analytics.total_animals} total animals)`}
        />
        <KpiCard
          icon={<Layers className="size-4 text-(--obsidian-dashboard-shell-accent)" />}
          label="Service Allocations (Cols 7–30)"
          value={String(analytics.total_service_allocations)}
          sub={`Avg ${analytics.avg_services_per_member} services / member`}
        />
      </div>

      {/* Row 2: Milk Yield Distribution + Herd Composition Donut & Productivity */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
        {/* Milk Yield Distribution Histogram */}
        <section className="flex flex-col overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) lg:col-span-6">
          <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
            <div>
              <h3 className="text-xs font-medium">Milk Yield Distribution (Liters)</h3>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                Member distribution across daily/register milk poured brackets
              </p>
            </div>
            <TrendingUp className="size-4 text-[#278ecd]" />
          </div>

          <div className="flex flex-1 flex-col justify-between p-4">
            <div className="flex h-48 items-end gap-3 pt-4">
              {analytics.milk_distribution.map((bucket) => {
                const heightPct = Math.max(8, Math.round((bucket.members / maxBucketMembers) * 100));
                const isHovered = hoveredBucket === bucket.label;
                return (
                  <div
                    key={bucket.label}
                    onMouseEnter={() => setHoveredBucket(bucket.label)}
                    onMouseLeave={() => setHoveredBucket(null)}
                    className="group flex h-full flex-1 flex-col items-center justify-end gap-1.5"
                  >
                    <span className="text-[11px] font-medium tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
                      {bucket.members}
                    </span>
                    <div className="relative flex h-32 w-full items-end overflow-hidden rounded-md bg-(--obsidian-dashboard-shell-muted)/60 p-1">
                      <div
                        className={cn(
                          "w-full rounded transition-all duration-300",
                          isHovered ? "bg-(--obsidian-dashboard-shell-accent)" : "bg-[#278ecd]",
                        )}
                        style={{ height: `${heightPct}%` }}
                      />
                    </div>
                    <span className="text-center text-[11px] font-medium text-(--obsidian-dashboard-shell-foreground)">
                      {bucket.label}
                    </span>
                    <span className="text-[10px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                      {numFmt.format(bucket.total_milk)} L
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        </section>

        {/* Herd Composition Donut + Productivity by Herd Size */}
        <section className="flex flex-col overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) lg:col-span-6">
          <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
            <div>
              <h3 className="text-xs font-medium">Milch Herd Ratio &amp; Productivity</h3>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                In-Milk vs Dry breakdown and average milk poured by herd size
              </p>
            </div>
          </div>

          <div className="grid flex-1 grid-cols-1 gap-4 p-4 sm:grid-cols-12">
            {/* SVG Donut */}
            <div className="flex flex-col items-center justify-center gap-3 sm:col-span-5 sm:border-r sm:border-(--obsidian-dashboard-shell-border) sm:pr-4">
              <div className="relative flex size-32 items-center justify-center">
                <svg viewBox="0 0 112 112" className="size-full -rotate-90">
                  <circle
                    cx="56"
                    cy="56"
                    r={radius}
                    fill="none"
                    stroke="var(--obsidian-dashboard-shell-muted)"
                    strokeWidth="12"
                  />
                  {analytics.total_animals > 0 && (
                    <>
                      <circle
                        cx="56"
                        cy="56"
                        r={radius}
                        fill="none"
                        stroke="#81bf41"
                        strokeWidth="12"
                        strokeDasharray={`${inMilkStroke} ${circumference}`}
                        strokeLinecap="butt"
                      />
                      <circle
                        cx="56"
                        cy="56"
                        r={radius}
                        fill="none"
                        stroke="#d97706"
                        strokeWidth="12"
                        strokeDasharray={`${dryStroke} ${circumference}`}
                        strokeDashoffset={-inMilkStroke}
                        strokeLinecap="butt"
                      />
                    </>
                  )}
                </svg>
                <div className="absolute flex flex-col items-center text-center">
                  <span className="text-lg font-medium tabular-nums leading-none">{analytics.lactating_ratio_pct}%</span>
                  <span className="mt-1 text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">In Milk</span>
                </div>
              </div>

              <div className="flex w-full justify-center gap-4 text-[11px]">
                <span className="flex items-center gap-1.5">
                  <span className="size-2 rounded-full bg-[#81bf41]" />
                  In Milk: <strong className="tabular-nums">{analytics.total_in_milk}</strong>
                </span>
                <span className="flex items-center gap-1.5">
                  <span className="size-2 rounded-full bg-[#d97706]" />
                  Dry: <strong className="tabular-nums">{analytics.total_dry}</strong>
                </span>
              </div>
            </div>

            {/* Herd Size vs Avg Milk */}
            <div className="flex flex-col justify-center gap-3 sm:col-span-7">
              <span className="text-[11px] font-medium uppercase tracking-[1px] text-(--obsidian-dashboard-shell-text-subtle)">
                Avg Milk by Herd Size
              </span>
              {analytics.herd_buckets.map((hb) => {
                const widthPct = Math.round((hb.avg_milk_liters / maxHerdAvg) * 100);
                const hovered = hoveredHerd === hb.label;
                return (
                  <div
                    key={hb.label}
                    onMouseEnter={() => setHoveredHerd(hb.label)}
                    onMouseLeave={() => setHoveredHerd(null)}
                    className="flex flex-col gap-1"
                  >
                    <div className="flex items-baseline justify-between text-xs">
                      <span className="font-medium">
                        {hb.label}{" "}
                        <span className="font-normal text-(--obsidian-dashboard-shell-text-subtle)">
                          ({hb.members} {hb.members === 1 ? "member" : "members"})
                        </span>
                      </span>
                      <span className="tabular-nums text-(--obsidian-dashboard-shell-foreground)">
                        {numFmt.format(hb.avg_milk_liters)} L avg
                      </span>
                    </div>
                    <div className="h-2 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)">
                      <div
                        className={cn(
                          "h-full rounded-full transition-all duration-300",
                          hovered ? "bg-(--obsidian-dashboard-shell-accent)" : "bg-[#81bf41]",
                        )}
                        style={{ width: `${Math.max(hb.members > 0 ? 6 : 0, widthPct)}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </section>
      </div>

      {/* Row 3: All 24 Services Adoption Ranking (Cols 7–30) */}
      <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
          <div>
            <h3 className="text-xs font-medium">All 24 Services Adoption (Columns 7–30)</h3>
            <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
              Click any service bar to jump directly to members who received that service.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <DashboardButton
              variant={serviceSort === "adoption" ? "muted" : "ghost"}
              size="sm"
              onClick={() => setServiceSort("adoption")}
            >
              Most Adopted
            </DashboardButton>
            <DashboardButton
              variant={serviceSort === "column" ? "muted" : "ghost"}
              size="sm"
              onClick={() => setServiceSort("column")}
            >
              Column Order (7–30)
            </DashboardButton>
          </div>
        </div>

        {/* Category pills */}
        <div className="flex flex-wrap items-center gap-1 border-b border-(--obsidian-dashboard-shell-border) px-4 py-2">
          {categories.map((cat) => (
            <button
              key={cat}
              type="button"
              onClick={() => setSelectedCategory(cat)}
              className={cn(
                "cursor-pointer rounded-md px-2 py-1 text-[11px] font-medium transition-colors",
                selectedCategory === cat
                  ? "bg-(--obsidian-dashboard-shell-muted) text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow)"
                  : "text-(--obsidian-dashboard-shell-text-subtle) hover:bg-(--obsidian-dashboard-shell-hover) hover:text-(--obsidian-dashboard-shell-foreground)",
              )}
            >
              {cat === "all" ? "All Categories" : cat}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 gap-x-6 gap-y-2.5 p-4 md:grid-cols-2">
          {displayedServices.map((svc) => {
            const color = CATEGORY_COLORS[svc.category] ?? "#2563eb";
            return (
              <button
                key={svc.key}
                type="button"
                onClick={() => onFilterByService(svc.key)}
                className="group flex cursor-pointer flex-col gap-1.5 rounded-lg border border-transparent px-2.5 py-2 text-left transition-colors hover:border-(--obsidian-dashboard-shell-border) hover:bg-(--obsidian-dashboard-shell-hover)"
              >
                <div className="flex items-baseline justify-between gap-2 text-xs">
                  <span className="min-w-0 truncate font-medium">
                    <span className="mr-1.5 font-mono text-[10px] text-(--obsidian-dashboard-shell-text-subtle)">
                      #{svc.column_no}
                    </span>
                    {svc.label}
                  </span>
                  <span className="shrink-0 font-mono text-[11px] tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
                    {svc.count}/{analytics.total_members} ({svc.percentage}%)
                  </span>
                </div>
                <div className="h-2 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)">
                  <div
                    className="h-full rounded-full transition-all duration-300 group-hover:opacity-90"
                    style={{ width: `${Math.max(svc.count > 0 ? 4 : 0, svc.percentage)}%`, backgroundColor: color }}
                  />
                </div>
              </button>
            );
          })}
        </div>
      </section>

      {/* Row 4: Top Producers + Service Categories + Source Sheets */}
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
        {/* Top Milk Producers Leaderboard */}
        <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border) lg:col-span-7">
          <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
            <div>
              <h3 className="text-xs font-medium">Top Milk Producers Leaderboard</h3>
              <p className="mt-0.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                Click any producer to view all 30 columns in detail
              </p>
            </div>
            <Award className="size-4 text-[#d97706]" />
          </div>

          <div className="divide-y divide-(--obsidian-dashboard-shell-border)">
            {analytics.top_producers.map((p, idx) => {
              const barPct = Math.round((p.milk_quantity_liters / maxProducerMilk) * 100);
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => onInspectRecord(p.id)}
                  className="flex w-full cursor-pointer items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-(--obsidian-dashboard-shell-hover)"
                >
                  <span className="grid size-6 shrink-0 place-items-center rounded-md border border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted) font-mono text-[11px] font-medium tabular-nums">
                    {idx + 1}
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline justify-between gap-2 text-xs">
                      <span className="truncate font-medium">
                        {p.member_name}{" "}
                        <span className="font-mono text-[11px] font-normal text-(--obsidian-dashboard-shell-text-subtle)">
                          ({p.member_number})
                        </span>
                      </span>
                      <span className="shrink-0 font-medium tabular-nums">{numFmt.format(p.milk_quantity_liters)} L</span>
                    </div>
                    <div className="mt-1.5 flex items-center gap-3">
                      <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)">
                        <div className="h-full rounded-full bg-[#278ecd]" style={{ width: `${barPct}%` }} />
                      </div>
                      <span className="shrink-0 text-[10px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                        {p.milch_animals_in_milk} in milk · {p.services_count} svcs
                      </span>
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        {/* Right Stack: Category Coverage + Consolidated Excel Sheets */}
        <div className="flex flex-col gap-5 lg:col-span-5">
          <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
            <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
              <h3 className="text-xs font-medium">Service Category Penetration</h3>
            </div>
            <div className="flex flex-col gap-3 p-4">
              {analytics.category_breakdown.map((cat) => (
                <div key={cat.category} className="flex flex-col gap-1">
                  <div className="flex items-baseline justify-between text-xs">
                    <span className="flex items-center gap-1.5 font-medium">
                      <span
                        className="size-2 rounded-full"
                        style={{ backgroundColor: CATEGORY_COLORS[cat.category] ?? "#2563eb" }}
                      />
                      {cat.category}
                    </span>
                    <span className="tabular-nums text-[11px] text-(--obsidian-dashboard-shell-text-muted)">
                      {cat.total_allocations} hits · {cat.coverage_pct}%
                    </span>
                  </div>
                  <div className="h-1.5 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)">
                    <div
                      className="h-full rounded-full"
                      style={{
                        width: `${Math.max(cat.total_allocations > 0 ? 4 : 0, cat.coverage_pct)}%`,
                        backgroundColor: CATEGORY_COLORS[cat.category] ?? "#2563eb",
                      }}
                    />
                  </div>
                </div>
              ))}
            </div>
          </section>

          <section className="overflow-hidden rounded-xl border border-(--obsidian-dashboard-shell-border)">
            <div className="flex items-center justify-between border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/40 px-4 py-3">
              <h3 className="text-xs font-medium">Consolidated Excel / Register Sources</h3>
              <FileSpreadsheet className="size-4 text-(--obsidian-dashboard-shell-text-subtle)" />
            </div>
            <div className="divide-y divide-(--obsidian-dashboard-shell-border)">
              {analytics.source_sheets.map((sheet) => (
                <div key={sheet.sheet_name} className="flex items-center justify-between gap-2 px-4 py-2.5 text-xs">
                  <span className="truncate font-medium">{sheet.sheet_name}</span>
                  <span className="shrink-0 tabular-nums text-(--obsidian-dashboard-shell-text-muted)">
                    {sheet.records} rows · {numFmt.format(sheet.total_milk)} L
                  </span>
                </div>
              ))}
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}

function KpiCard({
  icon,
  label,
  value,
  sub,
}: {
  icon: React.ReactNode;
  label: string;
  value: string;
  sub: string;
}) {
  return (
    <div className="flex flex-col justify-between bg-(--obsidian-dashboard-shell-background) p-4">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs text-(--obsidian-dashboard-shell-text-subtle)">{label}</span>
        {icon}
      </div>
      <div className="mt-2 text-2xl font-medium tracking-tight tabular-nums">{value}</div>
      <div className="mt-1 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">{sub}</div>
    </div>
  );
}
