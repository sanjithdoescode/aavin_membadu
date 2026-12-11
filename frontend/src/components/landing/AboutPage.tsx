import { motion } from "motion/react";
import { REGISTER_GROUPS, UNION_TOTALS, VILLAGE_SUMMARIES } from "@/data/membaduLandingData";
import type { LandingRoute } from "./Navbar";

interface AboutPageProps {
  onNavigate: (route: LandingRoute, villageId?: string) => void;
}

export function AboutPage({ onNavigate }: AboutPageProps) {
  return (
    <main className="min-h-screen bg-[#f5f9fd] text-zinc-900 pt-32 pb-20 selection:bg-[#278ecd] selection:text-white">
      {/* Hero Section */}
      <section className="max-w-7xl mx-auto px-6 mb-20">
        <motion.div
          initial={{ opacity: 0, y: 16 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.45 }}
        >
          <span className="text-sm font-mono uppercase tracking-[0.3em] text-[#278ecd] mb-6 block">
            Madurai Dairy Cooperative Heritage · Since 1967
          </span>
          <h1 className="text-5xl sm:text-6xl md:text-8xl font-medium tracking-tighter leading-[0.95] mb-8">
            Building the <br />
            <span className="italic font-serif text-zinc-500">
              Village Dairy Ledger.
            </span>
          </h1>
        </motion.div>
      </section>

      {/* Split Story Section */}
      <section className="max-w-7xl mx-auto px-6 grid grid-cols-1 lg:grid-cols-2 gap-16 items-start mb-28">
        {/* LEFT: Stacked Paper Cooperative Charter */}
        <motion.div
          initial={{ opacity: 0, scale: 0.98 }}
          whileInView={{ opacity: 1, scale: 1 }}
          viewport={{ once: true }}
          className="relative group"
        >
          <div className="absolute inset-0 bg-zinc-200 translate-x-2 translate-y-2 rounded-sm -z-10 group-hover:translate-x-3 group-hover:translate-y-3 transition-transform duration-500" />

          <div className="bg-white border border-zinc-200 p-8 sm:p-10 md:p-14 shadow-sm rounded-sm">
            <div className="flex justify-between items-start mb-10">
              <div>
                <p className="font-mono text-[10px] uppercase tracking-widest text-zinc-400 mb-1">
                  Cooperative Mandate
                </p>
                <h3 className="font-serif italic text-2xl text-zinc-800">
                  Service to Producers
                </h3>
              </div>
              <div className="text-right font-mono text-[10px] uppercase tracking-widest text-zinc-400">
                <div>Ref: AAV-MDU-30</div>
                <div>Madurai Union · 2026</div>
              </div>
            </div>

            <div className="space-y-6 text-lg leading-relaxed text-zinc-700 font-light">
              <p>
                Beginning with the Madurai Milk Project in 1967 and structured as the Madurai District
                Co-operative Milk Producers&apos; Union in 1983, <span className="text-zinc-900 font-medium">Aavin Madurai</span>{" "}
                collects milk twice daily across rural primary dairy societies.
              </p>
              <p className="italic font-serif text-xl text-zinc-900 border-l-2 border-[#278ecd] pl-6 py-2 my-8">
                &ldquo;Every liter poured, every milch animal in lactation, and every veterinary or loan
                service delivered deserves one authoritative record.&rdquo;
              </p>
              <p>
                Instead of fragmented paper logs and disconnected spreadsheets across blocks,{" "}
                <span className="text-[#278ecd] font-medium">Aavin Membadu</span> gives each society an
                isolated MongoDB register covering all 30 bilingual Tamil-English parameters.
              </p>
            </div>

            <div className="mt-12 pt-8 border-t border-zinc-100 flex flex-col sm:flex-row sm:items-center justify-between gap-6">
              <div className="flex items-center gap-3">
                <img
                  src="/branding/aavin-membadu-logo-ui.webp"
                  alt="Aavin Membadu Emblem"
                  width={48}
                  height={48}
                  decoding="async"
                  className="h-12 w-12 object-contain"
                />
                <div className="flex flex-col">
                  <span className="font-mono text-[10px] uppercase text-[#278ecd]">
                    Aavin Membadu
                  </span>
                  <span className="text-[11px] text-zinc-500">
                    மதுரை ஆவின் மேம்பாடு · 30-Parameter Maintainer
                  </span>
                </div>
              </div>
              <div className="font-serif italic text-zinc-400 text-sm">
                For every producer.
              </div>
            </div>
          </div>
        </motion.div>

        {/* RIGHT: 3 Mission Pillars */}
        <motion.div
          initial={{ opacity: 0, x: 30 }}
          whileInView={{ opacity: 1, x: 0 }}
          viewport={{ once: true }}
          className="lg:pt-6"
        >
          <h2 className="text-sm font-mono uppercase tracking-[0.2em] text-zinc-400 mb-12 flex items-center gap-4">
            <span className="w-8 h-[1px] bg-zinc-300" /> Our Mission
          </h2>

          <div className="space-y-14">
            <div className="group">
              <h4 className="text-2xl sm:text-3xl font-semibold mb-3 tracking-tight group-hover:text-[#278ecd] transition-colors duration-300">
                30-Parameter Completeness.
              </h4>
              <p className="text-zinc-600 text-lg leading-relaxed max-w-md">
                From Sl. No., Member ID, Milk Liters, and In-Milk/Dry herd counts (Cols 1–6) through all
                24 cooperative schemes including KCC Loans, TANII, NDDB, and Anna Insurance (Cols 7–30).
              </p>
            </div>

            <div className="group border-l-2 border-zinc-200 pl-8 hover:border-[#278ecd] transition-colors duration-500">
              <h4 className="text-2xl sm:text-3xl font-semibold mb-3 tracking-tight">
                Village Data Sovereignty.
              </h4>
              <p className="text-zinc-600 text-lg leading-relaxed max-w-md">
                Each village—Thirumanagalam, Melur, Usilampatti, Chelampatti, and Vadipati—operates in
                its own physically segregated MongoDB collection secured by Argon2 and scoped JWT tokens.
              </p>
            </div>

            <div className="group">
              <h4 className="text-2xl sm:text-3xl font-semibold mb-3 tracking-tight group-hover:text-[#278ecd] transition-colors duration-300">
                Zero-Friction Excel Consolidation.
              </h4>
              <p className="text-zinc-600 text-lg leading-relaxed max-w-md">
                Powered by a Rust Axum backend with calamine &amp; rust_xlsxwriter, legacy multi-sheet
                Tamil and English Excel workbooks unify cleanly into one verifiable register.
              </p>
            </div>
          </div>
        </motion.div>
      </section>

      {/* Covered Societies & 30-Parameter Architecture Strip */}
      <section className="max-w-7xl mx-auto px-6 mb-28 space-y-12">
        <div className="flex flex-wrap items-end justify-between gap-4 border-b border-zinc-200 pb-6">
          <div>
            <span className="font-mono text-xs uppercase tracking-[0.2em] text-[#278ecd]">
              {UNION_TOTALS.villages} Isolated Societies · {UNION_TOTALS.seededProducers} Seeded Producers
            </span>
            <h2 className="text-3xl sm:text-4xl font-semibold tracking-tight mt-2">
              Covered Madurai Cooperative Blocks
            </h2>
          </div>
          <span className="font-mono text-xs text-zinc-500">
            {UNION_TOTALS.totalMilkLiters.toLocaleString("en-IN")} L total milk · {UNION_TOTALS.totalServiceAllocations} active service allocations
          </span>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-4">
          {VILLAGE_SUMMARIES.map((v) => (
            <button
              key={v.id}
              type="button"
              onClick={() => onNavigate("/login", v.id)}
              className="cursor-pointer text-left rounded-2xl border border-zinc-200 bg-white p-5 shadow-xs hover:border-sky-300 hover:shadow-md transition-all flex flex-col justify-between gap-4"
            >
              <div>
                <span className="font-mono text-[11px] text-[#278ecd] font-medium">{v.societyCode}</span>
                <div className="text-lg font-semibold text-zinc-900 mt-1">{v.name}</div>
                <div className="text-sm text-zinc-500">{v.tamilName}</div>
              </div>
              <div className="border-t border-zinc-100 pt-3 flex items-center justify-between text-xs text-zinc-600">
                <span>{v.members} members</span>
                <span className="font-mono font-medium">{v.milkLiters} L</span>
              </div>
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-5 gap-4 pt-4">
          {REGISTER_GROUPS.map((grp) => (
            <div key={grp.range} className="rounded-2xl border border-zinc-200/90 bg-white/85 p-5">
              <div className="flex items-center gap-2">
                <span className="h-2.5 w-2.5 rounded-full" style={{ backgroundColor: grp.color }} />
                <span className="font-mono text-xs font-semibold text-zinc-500">{grp.range}</span>
              </div>
              <h3 className="text-base font-semibold text-zinc-900 mt-2">{grp.title}</h3>
              <p className="text-xs text-zinc-500 mb-3">{grp.tamil}</p>
              <ul className="space-y-1 text-xs text-zinc-600">
                {grp.columns.map((col) => (
                  <li key={col} className="truncate">
                    {col}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </section>

      {/* Final Statement CTA */}
      <section className="max-w-5xl mx-auto px-6 text-center py-20 sm:py-24 bg-zinc-900 rounded-[2.5rem] sm:rounded-[4rem] text-[#f5f9fd] relative overflow-hidden">
        <div className="absolute top-0 right-0 w-64 h-64 bg-[#278ecd] blur-[120px] opacity-20 pointer-events-none" />

        <h2 className="text-4xl sm:text-5xl md:text-7xl font-medium mb-6 tracking-tighter">
          Built for Madurai&apos;s <br /> Dairy Cooperatives.
        </h2>
        <p className="text-zinc-400 mb-10 text-base sm:text-lg max-w-xl mx-auto px-4">
          Sign in with your village society ID to manage all 30 member parameters, import sheets, and
          export clean union registers.
        </p>
        <button
          type="button"
          onClick={() => onNavigate("/login")}
          className="cursor-pointer text-sm sm:text-base lg:text-lg border border-zinc-900 bg-linear-to-t from-[#1d6fa5] to-[#278ecd] hover:from-[#1d4ed8] hover:to-[#2563eb] font-semibold text-white px-7 py-3 rounded-full transition-all duration-300 relative z-10 inline-block"
        >
          Access Village Portal
        </button>
      </section>
    </main>
  );
}
