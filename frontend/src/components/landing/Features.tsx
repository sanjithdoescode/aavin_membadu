import { BarChart3, CheckCircle2, Database, FileSpreadsheet, Layers, ShieldCheck } from "lucide-react";
import { VILLAGE_SUMMARIES } from "@/data/membaduLandingData";

interface FeaturesProps {
  onLaunchLogin: () => void;
}

function IsolatedVillagesArtwork() {
  return (
    <div className="absolute inset-0 bg-[#0c0c0e] p-6 sm:p-8 flex items-start justify-center overflow-hidden">
      <div
        className="absolute top-6 left-1/2 -translate-x-1/2 h-56 w-80 rounded-full opacity-25 blur-3xl pointer-events-none"
        style={{ background: "radial-gradient(circle, #278ecd 0%, #81bf41 60%, transparent 100%)" }}
      />
      <div className="relative w-full max-w-md mt-2 sm:mt-5 space-y-2.5">
        <div className="flex items-center justify-between rounded-xl border border-zinc-800 bg-zinc-900/90 px-4 py-2.5 text-xs">
          <span className="flex items-center gap-2 font-mono text-zinc-300">
            <ShieldCheck className="h-4 w-4 text-[#81bf41]" />
            Argon2 + JWT Collection Gate
          </span>
          <span className="rounded-full bg-[#81bf41]/15 px-2 py-0.5 text-[10px] font-medium text-[#81bf41]">
            Isolated
          </span>
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
          {VILLAGE_SUMMARIES.slice(0, 4).map((v) => (
            <div
              key={v.id}
              className="rounded-xl border border-zinc-800/90 bg-zinc-950/85 px-3.5 py-2.5 flex items-center justify-between"
            >
              <div>
                <div className="text-xs font-semibold text-zinc-100">{v.name}</div>
                <div className="font-mono text-[10px] text-zinc-500">records_{v.id}</div>
              </div>
              <span className="font-mono text-[10px] text-[#278ecd]">{v.societyCode}</span>
            </div>
          ))}
        </div>
        <div className="rounded-xl border border-zinc-800/90 bg-zinc-950/85 px-3.5 py-2.5 flex items-center justify-between">
          <div>
            <div className="text-xs font-semibold text-zinc-100">Vadipati · வாடிப்பட்டி</div>
            <div className="font-mono text-[10px] text-zinc-500">records_vadipati</div>
          </div>
          <span className="font-mono text-[10px] text-[#278ecd]">MD-VDP-05</span>
        </div>
      </div>
    </div>
  );
}

function ExcelPipelineArtwork() {
  const columns = [
    "1. Sl. No. (வ.எண்)",
    "2. Member No. (உறுப்பினர் எண்)",
    "3. Member Name (உறுப்பினர் பெயர்)",
    "4. Milk Poured (Liters)",
    "5. Milch Animals · In Milk",
    "7. KCC Loan · 21. TANII · 25. Col 25",
  ];

  return (
    <div className="absolute inset-0 bg-[#0d0d10] p-6 sm:p-8 flex items-start justify-center overflow-hidden">
      <div
        className="absolute top-4 right-8 h-52 w-72 rounded-full opacity-25 blur-3xl pointer-events-none"
        style={{ background: "radial-gradient(circle, #278ecd 0%, #81bf41 70%, transparent 100%)" }}
      />
      <div className="relative w-full max-w-md mt-2 sm:mt-4 rounded-2xl border border-zinc-800 bg-zinc-900/80 p-4 backdrop-blur-md">
        <div className="flex items-center justify-between border-b border-zinc-800 pb-2.5 mb-3">
          <div className="flex items-center gap-2">
            <span className="rounded-md bg-[#278ecd]/15 px-2 py-0.5 font-mono text-[10px] text-[#38bdf8]">
              .XLSX / .CSV
            </span>
            <span className="text-xs font-medium text-zinc-200">Rust calamine multi-sheet parser</span>
          </div>
          <span className="font-mono text-[10px] text-[#81bf41]">30/30 mapped</span>
        </div>
        <div className="space-y-1.5">
          {columns.map((col) => (
            <div
              key={col}
              className="flex items-center justify-between rounded-lg border border-zinc-800/80 bg-zinc-950/80 px-3 py-1.5 text-[11px] text-zinc-300"
            >
              <span className="truncate">{col}</span>
              <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-[#81bf41]" />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

function AnalyticsCardArtwork() {
  const heights = [38, 62, 54, 88, 72, 95, 64];
  return (
    <div className="absolute inset-0 bg-[#0d0d0f] flex items-start justify-center pt-8 sm:pt-12 px-6 overflow-hidden">
      <div
        className="absolute top-6 left-1/2 -translate-x-1/2 h-56 w-72 rounded-full opacity-25 blur-3xl pointer-events-none"
        style={{ background: "radial-gradient(circle, #278ecd 0%, transparent 75%)" }}
      />
      {/* Angled cool-ivory card inspired by template portfolio.png in Aavin Blue & Green */}
      <div
        className="relative w-full max-w-sm rounded-2xl bg-[#f7fbff] p-5 text-zinc-900 shadow-2xl border border-white/40"
        style={{ transform: "perspective(800px) rotateY(-10deg) rotateX(6deg)" }}
      >
        <div className="flex items-center justify-between">
          <div>
            <div className="text-xs font-medium text-zinc-500">Madurai Union Milk Yield</div>
            <div className="text-xl font-bold tracking-tight text-zinc-950 mt-0.5">4,476.4 Liters</div>
          </div>
          <span className="rounded-full bg-[#278ecd] px-2.5 py-1 text-[10px] font-semibold text-white">
            78% In Milk
          </span>
        </div>

        <div className="mt-5 flex items-end gap-2 h-24 border-b border-dashed border-zinc-300 pb-2">
          {heights.map((h, i) => (
            <div key={i} className="flex-1 flex flex-col items-center justify-end h-full">
              <div
                className="w-full rounded-t-md transition-all"
                style={{
                  height: `${h}%`,
                  background: i === 5 ? "#2563eb" : i % 2 === 0 ? "#278ecd" : "#81bf41",
                }}
              />
            </div>
          ))}
        </div>

        <div className="mt-3 flex items-center justify-between text-[11px] text-zinc-600 font-mono">
          <span>52 seeded producers</span>
          <span>363 services active</span>
        </div>
      </div>
    </div>
  );
}

const MINI_CARDS = [
  {
    images: ["/landing/photos/milk-collection.webp", "/landing/photos/ervaadi-cattle.webp"],
    rotation: "rotate-1 sm:rotate-2",
    title: "Consolidate multi-sheet Tamil & English village registers without manual errors",
  },
  {
    images: ["/landing/photos/dairy-entrepreneur.webp", "/landing/photos/kangayam.webp"],
    rotation: "-rotate-1 sm:-rotate-3",
    title: "Track KCC loans, cattle feed, AI breeding & welfare across 24 schemes",
  },
  {
    images: ["/branding/aavin-logo.svg", "/branding/aavin-membadu-logo-ui.webp"],
    rotation: "rotate-1 sm:rotate-4",
    title: "Built with Rust, MongoDB & React for fast daily cooperative operations",
    whiteBg: true,
  },
];

export function Features({ onLaunchLogin }: FeaturesProps) {
  const thumbRotations = [-6, 5, -4];

  return (
    <section id="features" className="px-2 sm:px-4 lg:px-6 w-full mt-10 sm:mt-16 lg:mt-20">
      <div className="h-fit w-full bg-[#0F0F0F] rounded-2xl sm:rounded-3xl lg:rounded-4xl px-4 sm:px-8 lg:px-12 xl:px-20">
        {/* Features Header */}
        <div className="flex flex-col lg:flex-row justify-between gap-8 lg:gap-12 py-12 sm:py-16 lg:py-20 xl:py-32 px-5">
          <h3 className="text-white text-2xl sm:text-3xl lg:text-4xl xl:text-5xl font-medium max-w-full lg:max-w-[700px] leading-tight">
            A unified system where every village society thrives—and no producer record gets left behind.
          </h3>

          <div className="flex flex-col gap-6 sm:gap-8 lg:gap-10 max-w-full lg:max-w-[600px]">
            <p className="text-zinc-400 text-base sm:text-lg leading-relaxed">
              We built Aavin Membadu specifically for Madurai&apos;s cooperative dairy societies—combining
              isolated per-village MongoDB registers, bilingual 30-parameter tracking, and instant Excel
              consolidation behind a fast Rust API.
            </p>

            <button
              type="button"
              onClick={onLaunchLogin}
              className="w-fit cursor-pointer bg-linear-to-t from-zinc-900 to-zinc-700 border border-t-zinc-500 hover:from-zinc-900 hover:to-zinc-800 border-zinc-700 font-semibold text-white px-6 sm:px-7 py-2.5 sm:py-3 rounded-full transition-all duration-300 text-sm sm:text-base"
            >
              Let&apos;s Dive In
            </button>
          </div>
        </div>

        {/* 2x2 Bento Grid of Feature Cards */}
        <div className="border-4 sm:border-6 border-zinc-900 rounded-2xl sm:rounded-3xl lg:rounded-4xl grid grid-cols-1 lg:grid-cols-2 w-full mb-6 sm:mb-8 lg:mb-10 p-1 sm:p-2 gap-1 sm:gap-2">
          {/* Card 1: 30-Parameter Register */}
          <div className="relative h-[340px] sm:h-[420px] lg:h-[520px] xl:h-[580px] w-full border border-zinc-800 rounded-2xl sm:rounded-3xl lg:rounded-4xl overflow-hidden">
            <img
              src="/landing/feature-schema.webp"
              alt="30-Parameter Register Matrix"
              width={1024}
              height={1024}
              decoding="async"
              className="w-full h-full object-cover"
              loading="lazy"
            />
            <div className="absolute inset-0 bg-linear-to-t from-black via-black/45 to-transparent" />
            <div className="absolute bottom-3 sm:bottom-4 lg:bottom-6 left-3 sm:left-4 lg:left-6 right-3 text-white p-4 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-3 sm:gap-4">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white/10 border border-white/15 backdrop-blur-sm">
                <Layers className="h-5 w-5 text-[#278ecd]" />
              </div>
              <h2 className="text-xl sm:text-2xl lg:text-3xl xl:text-4xl font-semibold leading-tight">
                Complete 30-Parameter Coverage
              </h2>
              <p className="text-sm sm:text-base lg:text-lg text-zinc-400 leading-relaxed">
                Track Columns 1–6 (member ID, milk poured, in-milk &amp; dry animals) alongside all 24
                welfare, loan, feed, veterinary, and equipment schemes—including reserved Column 25.
              </p>
            </div>
          </div>

          {/* Card 2: Isolated Per-Village Databases */}
          <div className="relative h-[340px] sm:h-[420px] lg:h-[520px] xl:h-[580px] w-full border border-zinc-800 rounded-2xl sm:rounded-3xl lg:rounded-4xl overflow-hidden">
            <IsolatedVillagesArtwork />
            <div className="absolute inset-0 bg-linear-to-t from-black via-black/50 to-transparent" />
            <div className="absolute bottom-3 sm:bottom-4 lg:bottom-6 left-3 sm:left-4 lg:left-6 right-3 text-white p-4 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-3 sm:gap-4">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white/10 border border-white/15 backdrop-blur-sm">
                <Database className="h-5 w-5 text-[#278ecd]" />
              </div>
              <h2 className="text-xl sm:text-2xl lg:text-3xl xl:text-4xl font-semibold leading-tight">
                Isolated Per-Village Collections
              </h2>
              <p className="text-sm sm:text-base lg:text-lg text-zinc-400 leading-relaxed">
                Thirumanagalam, Melur, Usilampatti, Chelampatti, and Vadipati each sign in via Argon2
                credentials and JWT isolation to access only their segregated MongoDB records.
              </p>
            </div>
          </div>

          {/* Card 3: Multi-Sheet Excel Consolidation */}
          <div className="relative h-[340px] sm:h-[420px] lg:h-[520px] xl:h-[580px] w-full border border-zinc-800 rounded-2xl sm:rounded-3xl lg:rounded-4xl overflow-hidden">
            <ExcelPipelineArtwork />
            <div className="absolute inset-0 bg-linear-to-t from-black via-black/50 to-transparent" />
            <div className="absolute bottom-3 sm:bottom-4 lg:bottom-6 left-3 sm:left-4 lg:left-6 right-3 text-white p-4 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-3 sm:gap-4">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white/10 border border-white/15 backdrop-blur-sm">
                <FileSpreadsheet className="h-5 w-5 text-[#81bf41]" />
              </div>
              <h2 className="text-xl sm:text-2xl lg:text-3xl xl:text-4xl font-semibold leading-tight">
                Multi-Sheet Excel Consolidation
              </h2>
              <p className="text-sm sm:text-base lg:text-lg text-zinc-400 leading-relaxed">
                Upload .xlsx, .xls, .ods, or .csv workbooks into the Rust calamine importer. Tamil and
                English headers auto-map cleanly with preview and styled .xlsx export.
              </p>
            </div>
          </div>

          {/* Card 4: Real-Time Analytics */}
          <div className="relative h-[340px] sm:h-[420px] lg:h-[520px] xl:h-[580px] w-full border border-zinc-800 rounded-2xl sm:rounded-3xl lg:rounded-4xl overflow-hidden">
            <AnalyticsCardArtwork />
            <div className="absolute inset-0 bg-linear-to-t from-black via-black/55 to-transparent" />
            <div className="absolute bottom-3 sm:bottom-4 lg:bottom-6 left-3 sm:left-4 lg:left-6 right-3 text-white p-4 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-3 sm:gap-4">
              <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-white/10 border border-white/15 backdrop-blur-sm">
                <BarChart3 className="h-5 w-5 text-[#278ecd]" />
              </div>
              <h2 className="text-xl sm:text-2xl lg:text-3xl xl:text-4xl font-semibold leading-tight">
                Real-Time Village Visualizations
              </h2>
              <p className="text-sm sm:text-base lg:text-lg text-zinc-400 leading-relaxed">
                Inspect milk yield brackets, in-milk vs. dry herd ratios, 24-service adoption bars,
                and top producer leaderboards computed live from MongoDB.
              </p>
            </div>
          </div>
        </div>

        {/* Center Tagline Showcase */}
        <div className="h-[300px] sm:h-[350px] lg:h-[400px] xl:h-[500px] w-full relative flex items-center justify-center overflow-hidden rounded-3xl">
          <img
            src="/landing/features-glow.webp"
            alt="Atmospheric dark glow"
            width={1600}
            height={900}
            decoding="async"
            className="h-full w-full object-contain opacity-95"
            loading="lazy"
          />
          <h3 className="text-3xl sm:text-4xl lg:text-5xl xl:text-6xl 2xl:text-7xl text-white max-w-2xl sm:max-w-3xl lg:max-w-4xl absolute top-0 mt-8 sm:mt-12 lg:mt-16 xl:mt-20 text-center leading-tight px-4 sm:px-6 font-medium">
            Procure, monitor, and empower{" "}
            <span className="text-zinc-400">across every Madurai dairy society.</span>
          </h3>
        </div>

        {/* Mini Overlapping Tilted Cards */}
        <div className="h-fit w-full flex flex-col sm:flex-row justify-center items-center gap-4 sm:gap-6 lg:gap-8 relative -top-12 sm:-top-16 lg:-top-20 xl:-top-24 mb-12 sm:mb-16 lg:mb-20 px-2 sm:px-4">
          {MINI_CARDS.map((card, cIdx) => (
            <div
              key={cIdx}
              className={`p-4 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-6 sm:gap-8 lg:gap-12 xl:gap-16 h-fit w-full sm:w-1/2 lg:w-1/3 bg-zinc-900/80 rounded-2xl sm:rounded-3xl lg:rounded-4xl border border-zinc-800 shadow-2xl shadow-black ${card.rotation}`}
            >
              <div className="flex flex-wrap gap-2 sm:gap-3">
                {card.images.map((img, idx) => (
                  <img
                    key={img}
                    src={img}
                    width={80}
                    height={80}
                    decoding="async"
                    style={{ transform: `rotate(${thumbRotations[idx % thumbRotations.length]}deg)` }}
                    alt={card.title}
                    className={`h-12 w-12 sm:h-16 sm:w-16 lg:h-20 lg:w-20 rounded-lg sm:rounded-xl border border-zinc-400 shadow-lg shadow-black ${
                      card.whiteBg ? "bg-white p-1.5 object-contain" : "object-cover"
                    }`}
                    loading="lazy"
                  />
                ))}
              </div>
              <p className="text-lg sm:text-xl lg:text-2xl font-medium text-white leading-tight">
                {card.title}
              </p>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
