import { useEffect, useState, type FormEvent } from "react";
import { ArrowRight, MapPin } from "lucide-react";
import { UNION_TOTALS, VILLAGE_SUMMARIES } from "@/data/membaduLandingData";
import type { VillageInfo } from "@/types/membadu";

function AnimatedCounter({ value }: { value: number }) {
  const [displayValue, setDisplayValue] = useState(value);
  const [isAnimating, setIsAnimating] = useState(false);

  useEffect(() => {
    if (value !== displayValue) {
      const timer = setTimeout(() => setIsAnimating(true), 0);
      const updateTimer = setTimeout(() => {
        setDisplayValue(value);
        setIsAnimating(false);
      }, 600);
      return () => {
        clearTimeout(timer);
        clearTimeout(updateTimer);
      };
    }
  }, [value, displayValue]);

  return (
    <div className="relative overflow-hidden h-10 flex items-center justify-center">
      <span
        className={`text-3xl font-extrabold bg-linear-to-r from-[#1d6fa5] via-[#278ecd] to-[#2563eb] bg-clip-text text-transparent transition-all duration-600 ease-out ${
          isAnimating ? "-translate-y-full opacity-0" : "translate-y-0 opacity-100"
        }`}
      >
        {displayValue.toLocaleString()}
      </span>
      {isAnimating && (
        <span className="text-3xl font-extrabold bg-linear-to-r from-[#1d6fa5] via-[#278ecd] to-[#2563eb] bg-clip-text text-transparent absolute transition-all duration-600 ease-out translate-y-full opacity-0 animate-slide-up">
          {value.toLocaleString()}
        </span>
      )}
    </div>
  );
}

interface VillagePortalBarProps {
  villages: VillageInfo[];
  parameterCount: number;
  onLaunchVillage: (villageId: string) => void;
}

export function VillagePortalBar({ villages, parameterCount, onLaunchVillage }: VillagePortalBarProps) {
  const options =
    villages.length > 0
      ? villages.map((v) => ({ id: v.id, label: `${v.name} (${v.tamil_name}) · ${v.society_code}` }))
      : VILLAGE_SUMMARIES.map((v) => ({ id: v.id, label: `${v.name} (${v.tamilName}) · ${v.societyCode}` }));

  const [selectedVillage, setSelectedVillage] = useState<string>(options[0]?.id ?? "thirumanagalam");

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    onLaunchVillage(selectedVillage);
  };

  return (
    <div id="village-portal" className="flex flex-col items-center gap-6 w-full" style={{ scrollMarginTop: "32vh" }}>
      <form
        onSubmit={handleSubmit}
        className="flex flex-col sm:flex-row gap-4 max-w-2xl mx-auto w-full animate-fade-in relative"
      >
        <div className="flex-1 relative">
          <MapPin className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 h-4 w-4 text-[#278ecd]" />
          <select
            aria-label="Select Madurai village society"
            value={selectedVillage}
            onChange={(e) => setSelectedVillage(e.target.value)}
            className="h-12 w-full rounded-md border border-zinc-200 bg-white/95 pl-10 pr-4 text-base text-zinc-900 backdrop-blur-sm transition-all duration-300 hover:shadow-md focus:border-[#278ecd] focus:outline-none focus:ring-2 focus:ring-[#278ecd]/20 cursor-pointer"
          >
            {options.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        <button
          type="submit"
          className="h-12 px-8 rounded-md cursor-pointer bg-linear-to-r from-[#278ecd] to-[#2563eb] hover:from-[#1d6fa5] hover:to-[#1d4ed8] text-white font-semibold text-base whitespace-nowrap transition-all duration-300 hover:shadow-lg hover:scale-105 inline-flex items-center justify-center gap-2"
        >
          <span>Open Portal</span>
          <ArrowRight className="h-4 w-4" />
        </button>
      </form>

      {/* Signature Glass Counter Card */}
      <div className="flex items-center gap-4 px-8 py-4 bg-white/95 backdrop-blur-lg rounded-2xl border border-sky-200/70 shadow-xl hover:shadow-2xl transition-all duration-500 hover:scale-105 group relative">
        <div className="relative">
          <AnimatedCounter value={parameterCount || UNION_TOTALS.parameters} />
          <div className="absolute inset-0 bg-linear-to-r from-[#278ecd]/30 via-[#2563eb]/25 to-[#81bf41]/25 blur-xl -z-10 opacity-60 group-hover:opacity-80 transition-opacity duration-500" />
        </div>
        <div className="w-px h-8 bg-linear-to-b from-transparent via-zinc-300 to-transparent group-hover:via-[#278ecd] transition-colors duration-300" />
        <span className="text-zinc-700 font-semibold text-base animate-fade-in group-hover:text-zinc-900 transition-colors duration-300">
          parameters unified across {options.length} Madurai societies
        </span>
        <div className="absolute top-2 right-2 w-1.5 h-1.5 bg-[#278ecd] rounded-full animate-ping opacity-40" />
      </div>
    </div>
  );
}
