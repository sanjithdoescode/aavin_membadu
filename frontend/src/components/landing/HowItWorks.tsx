import { useEffect, useState } from "react";
import { motion } from "motion/react";
import { BarChart3, CheckCircle2, FileSpreadsheet, KeyRound, Lock, ShieldCheck } from "lucide-react";

const STEPS = [
  {
    title: "Authenticate Your Village Society",
    icon: ShieldCheck,
    description:
      "Each of the 5 Madurai dairy societies—Thirumanagalam, Melur, Usilampatti, Chelampatti, and Vadipati—signs in with its dedicated society Login ID and Argon2-verified password. Your JWT session strictly binds every read, import, and export to your village's own MongoDB collection.",
  },
  {
    title: "Consolidate Sheets & Manage 30 Columns",
    icon: FileSpreadsheet,
    description:
      "Drop multi-sheet .xlsx, .xls, .ods, or .csv workbooks directly into the Rust calamine importer, or add members via the categorized 30-parameter form. Switch between Compact table view and the full 30-Column Excel Matrix grid anytime.",
  },
  {
    title: "Analyze Yield & Export Union Reports",
    icon: BarChart3,
    description:
      "Review real-time milk yield histograms, lactating vs. dry herd ratios, 24-service coverage bars, and top producer leaderboards—then download styled .xlsx consolidation registers or .csv files in one click.",
  },
];

function StepPreviewCard({ stepIndex }: { stepIndex: number }) {
  if (stepIndex === 0) {
    return (
      <div className="w-full max-w-md rounded-2xl border border-zinc-200 bg-[#fcfaf7] p-5 sm:p-6 text-zinc-900 shadow-2xl">
        <div className="flex items-center justify-between border-b border-zinc-200 pb-3 mb-4">
          <div className="flex items-center gap-2.5">
            <img
              src="/branding/aavin-membadu-logo-ui.webp"
              alt="Aavin Membadu"
              width={28}
              height={28}
              decoding="async"
              className="h-7 w-7 object-contain"
            />
            <span className="text-sm font-semibold">Village Society Sign In</span>
          </div>
          <span className="rounded-md bg-emerald-100 px-2 py-0.5 font-mono text-[10px] font-medium text-emerald-700">
            MD-THM-01
          </span>
        </div>
        <div className="space-y-3 text-xs">
          <div className="rounded-lg border border-sky-300 bg-sky-50/70 px-3.5 py-2.5 flex items-center justify-between">
            <span className="font-medium">Thirumanagalam · திருமங்கலம்</span>
            <span className="font-mono text-[11px] text-zinc-500">thirumanagalam</span>
          </div>
          <div className="rounded-lg border border-zinc-200 bg-white px-3.5 py-2.5 flex items-center justify-between text-zinc-500">
            <span className="flex items-center gap-2">
              <Lock className="h-3.5 w-3.5" />
              ••••••••••••
            </span>
            <KeyRound className="h-3.5 w-3.5 text-zinc-400" />
          </div>
          <div className="w-full rounded-full bg-zinc-900 py-2.5 text-center font-semibold text-white">
            Access Village Database →
          </div>
        </div>
      </div>
    );
  }

  if (stepIndex === 1) {
    return (
      <div className="w-full max-w-md rounded-2xl border border-zinc-200 bg-[#fcfaf7] p-5 sm:p-6 text-zinc-900 shadow-2xl">
        <div className="flex items-center justify-between border-b border-zinc-200 pb-3 mb-4">
          <div>
            <div className="text-[10px] font-mono uppercase tracking-wider text-zinc-400">
              Rust calamine importer
            </div>
            <div className="text-sm font-semibold">Q1 Procurement Register.xlsx</div>
          </div>
          <span className="rounded-full bg-emerald-100 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-700">
            3 sheets scanned
          </span>
        </div>
        <div className="space-y-2 text-xs">
          {[
            { col: "#1–3", label: "Sl. No., Member # & Name (வ.எண் / பெயர்)", status: "Mapped" },
            { col: "#4–6", label: "Milk Liters, In Milk & Dry Herd", status: "Mapped" },
            { col: "#7–24", label: "KCC, Feed, AI Breeding, TANII, NDDB", status: "Mapped" },
            { col: "#25–30", label: "Col 25, Chaff Cutter, Shed, Health Camp", status: "Mapped" },
          ].map((row) => (
            <div
              key={row.col}
              className="flex items-center justify-between rounded-lg border border-zinc-200 bg-white px-3 py-2"
            >
              <div className="flex items-center gap-2 min-w-0">
                <span className="font-mono text-[10px] font-semibold text-[#278ecd]">{row.col}</span>
                <span className="truncate text-zinc-700">{row.label}</span>
              </div>
              <CheckCircle2 className="h-4 w-4 shrink-0 text-[#81bf41]" />
            </div>
          ))}
        </div>
      </div>
    );
  }

  return (
    <div className="w-full max-w-md rounded-2xl border border-zinc-200 bg-[#fcfaf7] p-5 sm:p-6 text-zinc-900 shadow-2xl">
      <div className="flex items-center justify-between border-b border-zinc-200 pb-3 mb-4">
        <div>
          <div className="text-[10px] font-mono uppercase tracking-wider text-zinc-400">
            Visualizations &amp; Export
          </div>
          <div className="text-sm font-semibold">Thirumanagalam Analytics</div>
        </div>
        <span className="rounded-full bg-sky-100 px-2.5 py-0.5 text-[10px] font-semibold text-[#1d6fa5]">
          1,045.7 L
        </span>
      </div>
      <div className="grid grid-cols-3 gap-2 mb-4 text-center">
        <div className="rounded-lg bg-white border border-zinc-200 p-2.5">
          <div className="text-base font-bold text-zinc-900">12</div>
          <div className="text-[10px] text-zinc-500">Members</div>
        </div>
        <div className="rounded-lg bg-white border border-zinc-200 p-2.5">
          <div className="text-base font-bold text-[#81bf41]">78%</div>
          <div className="text-[10px] text-zinc-500">In Milk</div>
        </div>
        <div className="rounded-lg bg-white border border-zinc-200 p-2.5">
          <div className="text-base font-bold text-[#278ecd]">96</div>
          <div className="text-[10px] text-zinc-500">Services</div>
        </div>
      </div>
      <div className="flex items-center justify-between rounded-xl bg-zinc-900 px-4 py-2.5 text-xs text-white">
        <span>Consolidated 30-Col Report</span>
        <span className="font-mono text-emerald-400">Export .xlsx ✓</span>
      </div>
    </div>
  );
}

export function HowItWorks() {
  const [currentStep, setCurrentStep] = useState(0);

  useEffect(() => {
    const timer = setInterval(() => {
      setCurrentStep((prev) => (prev + 1) % STEPS.length);
    }, 7000);
    return () => clearInterval(timer);
  }, []);

  return (
    <section
      id="how-it-works"
      className="w-full my-16 sm:my-20 lg:my-24 xl:my-32 px-4 sm:px-6 lg:px-8 xl:px-10 flex flex-col lg:flex-row h-fit gap-8 lg:gap-0 items-stretch"
    >
      {/* LEFT SIDE */}
      <div className="w-full lg:w-[47%] p-6 sm:p-8 lg:p-12 flex flex-col gap-8 sm:gap-12 lg:gap-14">
        <h3 className="text-3xl sm:text-4xl lg:text-5xl xl:text-6xl text-zinc-900 font-medium leading-tight">
          <span className="text-zinc-600">So… How Does This System </span>
          Actually Work?
        </h3>

        <p className="text-zinc-500 text-base sm:text-lg font-semibold leading-relaxed">
          Yes, all 30 columns map automatically, yes, every village stays strictly isolated, and no,
          society secretaries don&apos;t need database training to run it.
        </p>

        <div className="flex flex-col gap-3 sm:gap-4 lg:gap-5 pr-0 lg:pr-10 relative">
          {STEPS.map((step, index) => {
            const isActive = currentStep === index;
            const StepIcon = step.icon;

            return (
              <button
                key={step.title}
                type="button"
                onClick={() => setCurrentStep(index)}
                className="px-4 sm:px-5 lg:px-7 py-3 sm:py-4 lg:py-5 rounded-lg sm:rounded-xl flex gap-3 sm:gap-4 lg:gap-5 items-center relative overflow-hidden cursor-pointer text-left"
              >
                <motion.div
                  layoutId="howitworks-highlight"
                  className={`absolute inset-0 ${
                    isActive ? "bg-sky-100" : "bg-zinc-400/10"
                  } rounded-lg sm:rounded-xl -z-10`}
                  transition={{ type: "spring", stiffness: 250, damping: 28 }}
                />

                {isActive && (
                  <motion.div
                    key={currentStep}
                    className="absolute inset-0 bg-[#278ecd]/30 -z-10 rounded-lg sm:rounded-xl origin-left"
                    initial={{ scaleX: 0 }}
                    animate={{ scaleX: 1 }}
                    transition={{ duration: 7, ease: "linear" }}
                  />
                )}

                <StepIcon
                  className={`h-5 w-5 sm:h-6 sm:w-6 lg:h-7 lg:w-7 shrink-0 ${
                    isActive ? "text-zinc-950" : "text-zinc-700"
                  }`}
                />
                <span className="text-zinc-900 font-semibold text-sm sm:text-base lg:text-lg">
                  {step.title}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* RIGHT SIDE */}
      <div className="w-full lg:w-[53%] rounded-2xl sm:rounded-3xl lg:rounded-4xl relative overflow-hidden min-h-[420px] sm:min-h-[480px]">
        <div className="absolute inset-0 rounded-2xl sm:rounded-3xl lg:rounded-4xl overflow-hidden">
          <img
            src="/landing/howitworks-bg.webp"
            className="w-full h-full object-cover"
            alt="How It Works Background"
            width={1200}
            height={1000}
            decoding="async"
            loading="lazy"
          />
          <div className="absolute inset-0 bg-black/30" />
        </div>

        <div className="relative z-10 h-full flex flex-col justify-between p-6 sm:p-8 lg:p-12">
          <div className="flex-1 flex items-center justify-center min-h-0 mb-8">
            <motion.div
              key={currentStep}
              initial={{ opacity: 0.85, y: 10, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              transition={{ duration: 0.35, ease: [0.23, 1, 0.32, 1] }}
              className="w-full flex justify-center"
            >
              <StepPreviewCard stepIndex={currentStep} />
            </motion.div>
          </div>

          <motion.div
            key={STEPS[currentStep].description}
            className="shrink-0"
            initial={{ opacity: 0.85 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.3 }}
          >
            <p className="text-white/85 font-medium text-sm sm:text-base lg:text-lg leading-relaxed">
              {STEPS[currentStep].description}
            </p>
          </motion.div>
        </div>
      </div>
    </section>
  );
}
