import { useState } from "react";
import { ArrowUpRight, ChartPie, Clipboard, FileSpreadsheet, LayoutGrid, MapPin } from "lucide-react";
import { VILLAGE_SUMMARIES } from "@/data/membaduLandingData";

interface WorkspaceShowcaseProps {
  onSelectVillageLogin: (villageId: string) => void;
}

const numFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 1 });

export function WorkspaceShowcase({ onSelectVillageLogin }: WorkspaceShowcaseProps) {
  const [activeId, setActiveId] = useState<string>(VILLAGE_SUMMARIES[0].id);
  const village = VILLAGE_SUMMARIES.find((v) => v.id === activeId) ?? VILLAGE_SUMMARIES[0];

  return (
    <div className="w-[94vw] max-w-5xl rounded-2xl border border-zinc-200/90 bg-white/98 text-zinc-900 shadow-2xl overflow-hidden backdrop-blur-sm">
      {/* Top browser / window bar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-zinc-200/80 bg-[#fcfaf7] px-4 py-2.5">
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-[#ff5f57]" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#febc2e]" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#28c840]" />
          <span className="ml-2 font-mono text-[11px] text-zinc-500 hidden sm:inline">
            aavin-membadu · {village.societyCode} · {village.tamilName}
          </span>
        </div>

        {/* Live Village Switcher Pills */}
        <div className="flex flex-wrap items-center gap-1">
          {VILLAGE_SUMMARIES.map((v) => {
            const active = v.id === village.id;
            return (
              <button
                key={v.id}
                type="button"
                onClick={() => setActiveId(v.id)}
                className={`cursor-pointer rounded-full px-2.5 py-1 text-[11px] font-medium transition-all ${
                  active
                    ? "bg-zinc-900 text-white shadow-sm"
                    : "bg-zinc-100 text-zinc-600 hover:bg-zinc-200 hover:text-zinc-900"
                }`}
              >
                {v.name}
              </button>
            );
          })}
        </div>
      </div>

      {/* Dashboard Body matching template dashboard.png aesthetic + real Aavin Membadu modules */}
      <div className="grid grid-cols-1 md:grid-cols-12">
        {/* Left Sidebar */}
        <aside className="hidden md:flex md:col-span-3 flex-col justify-between border-r border-zinc-100 bg-[#fdfbf8] p-4">
          <div>
            <div className="flex items-center gap-2.5 pb-4 border-b border-zinc-100">
              <div className="flex h-8 w-8 items-center justify-center">
                <img
                  src="/branding/aavin-membadu-logo-ui.webp"
                  alt="Aavin Membadu"
                  width={32}
                  height={32}
                  decoding="async"
                  className="h-full w-full object-contain"
                />
              </div>
              <div className="min-w-0">
                <div className="text-xs font-semibold text-zinc-900 truncate">Aavin Membadu</div>
                <div className="text-[10px] text-zinc-500 truncate">
                  {village.name} · {village.societyCode}
                </div>
              </div>
            </div>

            <div className="mt-4">
              <div className="px-2 text-[10px] font-semibold uppercase tracking-wider text-zinc-400">Database</div>
              <div className="mt-1.5 space-y-1 text-xs">
                <div className="flex items-center justify-between rounded-lg bg-[#eef6fc] px-2.5 py-1.5 font-medium text-zinc-900">
                  <span className="flex items-center gap-2">
                    <LayoutGrid className="h-3.5 w-3.5 text-[#278ecd]" />
                    All Records
                  </span>
                  <span className="font-mono text-[10px] text-zinc-600">{village.members}</span>
                </div>
                <div className="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-600">
                  <ChartPie className="h-3.5 w-3.5 text-zinc-400" />
                  Visualizations
                </div>
                <div className="flex items-center justify-between rounded-lg px-2.5 py-1.5 text-zinc-600">
                  <span className="flex items-center gap-2">
                    <FileSpreadsheet className="h-3.5 w-3.5 text-zinc-400" />
                    Import Excel
                  </span>
                  <span className="font-mono text-[10px] text-zinc-400">{village.sheetsCount}</span>
                </div>
                <div className="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-600">
                  <Clipboard className="h-3.5 w-3.5 text-zinc-400" />
                  30-Col Schema
                </div>
              </div>
            </div>
          </div>

          {/* Lactating Herd Progress Footer */}
          <div className="rounded-xl border border-zinc-200/80 bg-white p-3">
            <div className="flex items-baseline justify-between text-[11px]">
              <span className="font-medium text-zinc-800">Lactating Herd</span>
              <span className="font-mono text-zinc-500">
                {village.inMilk} / {village.inMilk + village.dry}
              </span>
            </div>
            <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-zinc-100">
              <div
                className="h-full rounded-full bg-[#81bf41] transition-all duration-500"
                style={{ width: `${village.lactatingPct}%` }}
              />
            </div>
            <div className="mt-1.5 text-[10px] text-zinc-500">
              {village.lactatingPct}% in milk · {numFmt.format(village.milkLiters)} L
            </div>
          </div>
        </aside>

        {/* Main Content Pane */}
        <div className="md:col-span-9 p-4 sm:p-6 bg-white">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h3 className="text-lg sm:text-xl font-bold tracking-tight text-zinc-900">
                {village.name} Society Dashboard
              </h3>
              <p className="text-xs text-zinc-500">
                {village.tamilName} · Segregated MongoDB collection <code className="font-mono">records_{village.id}</code>
              </p>
            </div>
            <button
              type="button"
              onClick={() => onSelectVillageLogin(village.id)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-[#278ecd] px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-[#1d6fa5] transition-colors"
            >
              <MapPin className="h-3.5 w-3.5" />
              Sign in to {village.name}
            </button>
          </div>

          {/* 4 KPI Cards in Aavin Cerulean Blue & Ice Neutrals */}
          <div className="mt-4 grid grid-cols-2 lg:grid-cols-4 gap-3">
            <div className="rounded-xl bg-linear-to-br from-[#278ecd] to-[#1d6fa5] p-3.5 text-white shadow-sm">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-medium text-white/85">Milk Poured</span>
                <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white text-[#278ecd]">
                  <ArrowUpRight className="h-3.5 w-3.5" />
                </span>
              </div>
              <div className="mt-2 text-2xl font-bold tabular-nums">{numFmt.format(village.milkLiters)} L</div>
              <div className="mt-1 text-[11px] text-white/80">{village.lactatingPct}% lactating herd</div>
            </div>

            <div className="rounded-xl bg-[#f3f8fd] p-3.5 text-zinc-900">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-medium text-zinc-600">Members</span>
                <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white text-zinc-700">
                  <ArrowUpRight className="h-3.5 w-3.5" />
                </span>
              </div>
              <div className="mt-2 text-2xl font-bold tabular-nums">{village.members}</div>
              <div className="mt-1 text-[11px] text-[#278ecd] font-medium">30 params each</div>
            </div>

            <div className="rounded-xl bg-[#f3f8fd] p-3.5 text-zinc-900">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-medium text-zinc-600">Services Availed</span>
                <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white text-zinc-700">
                  <ArrowUpRight className="h-3.5 w-3.5" />
                </span>
              </div>
              <div className="mt-2 text-2xl font-bold tabular-nums">{village.servicesAllocated}</div>
              <div className="mt-1 text-[11px] text-zinc-500">Across Cols 7–30</div>
            </div>

            <div className="rounded-xl bg-[#f3f8fd] p-3.5 text-zinc-900">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-medium text-zinc-600">Excel Sheets</span>
                <span className="flex h-6 w-6 items-center justify-center rounded-full bg-white text-zinc-700">
                  <ArrowUpRight className="h-3.5 w-3.5" />
                </span>
              </div>
              <div className="mt-2 text-2xl font-bold tabular-nums">{village.sheetsCount}</div>
              <div className="mt-1 text-[11px] text-zinc-500">Unified in Rust</div>
            </div>
          </div>

          {/* Featured Producers Row */}
          <div className="mt-5">
            <div className="flex items-baseline justify-between mb-2.5">
              <div>
                <h4 className="text-sm font-semibold text-zinc-900">Top Milk Producers</h4>
                <p className="text-[11px] text-zinc-500">
                  Verified member rows with milk quantity, milch animals, and availed services.
                </p>
              </div>
              <span className="hidden sm:inline font-mono text-[10px] text-zinc-400">COLS 1–30 LIVE SNAPSHOT</span>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              {village.topProducers.map((prod) => (
                <div
                  key={prod.memberNo}
                  className="rounded-xl border border-zinc-200/90 bg-white p-3.5 flex flex-col justify-between gap-2.5 hover:border-sky-300 transition-colors"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-[#eef6fc] text-[11px] font-bold text-[#1d6fa5]">
                        {prod.name
                          .split(" ")
                          .map((p) => p[0])
                          .join("")
                          .slice(0, 2)}
                      </span>
                      <div className="min-w-0">
                        <div className="truncate text-xs font-semibold text-zinc-900">{prod.name}</div>
                        <div className="font-mono text-[10px] text-zinc-500">{prod.memberNo}</div>
                      </div>
                    </div>
                    <span className="shrink-0 rounded-full border border-zinc-200 px-2 py-0.5 text-[10px] font-medium text-zinc-600">
                      {prod.inMilk}M / {prod.dry}D
                    </span>
                  </div>

                  <div>
                    <div className="flex items-baseline justify-between text-[11px]">
                      <span className="font-semibold text-zinc-900">{numFmt.format(prod.milk)} L poured</span>
                      <span className="text-zinc-500">{prod.servicesCount}/24 services</span>
                    </div>
                    <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-zinc-100">
                      <div
                        className="h-full rounded-full bg-[#278ecd]"
                        style={{ width: `${Math.min(100, Math.round((prod.milk / 180) * 100))}%` }}
                      />
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Service Adoption Strip */}
          <div className="mt-4 rounded-xl border border-zinc-100 bg-[#fcfaf7] px-3.5 py-2.5 flex flex-wrap items-center justify-between gap-3">
            <span className="text-[11px] font-medium text-zinc-600">Service Adoption Snapshot</span>
            <div className="flex flex-wrap items-center gap-3">
              {village.topServices.map((svc) => (
                <div key={svc.colNo} className="flex items-center gap-1.5 text-[11px]">
                  <span className="h-2 w-2 rounded-full" style={{ backgroundColor: svc.color }} />
                  <span className="font-medium text-zinc-800">{svc.label}</span>
                  <span className="font-mono text-zinc-500">{svc.pct}%</span>
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
