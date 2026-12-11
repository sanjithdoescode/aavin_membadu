import { motion } from "motion/react";
import { HeroText } from "./HeroText";
import { VillagePortalBar } from "./VillagePortalBar";
import { WorkspaceShowcase } from "./WorkspaceShowcase";
import type { VillageInfo } from "@/types/membadu";

const EMBLEMS = [
  {
    title: "Aavin Madurai Cooperative",
    icon: "/branding/aavin-logo.svg",
    isWide: true,
    route: "/about" as const,
  },
  {
    title: "Aavin Membadu · Madurai",
    icon: "/branding/aavin-membadu-logo-ui.webp",
    isWide: false,
    route: "/about" as const,
  },
];

interface HeroProps {
  villages: VillageInfo[];
  parameterCount: number;
  onLaunchVillage: (villageId?: string) => void;
  onNavigate: (route: "/" | "/about" | "/contact" | "/login") => void;
}

export function Hero({ villages, parameterCount, onLaunchVillage, onNavigate }: HeroProps) {
  const rotations = [-4, 4];

  return (
    <section className="relative h-fit w-full">
      {/* HERO TOP - Atmospheric Masked Pasture Landscape */}
      <div className="hero h-[640px] sm:h-[780px] lg:h-[880px] w-full overflow-hidden">
        <img
          className="masked-img"
          src="/landing/hero-bg.webp"
          alt="Dairy pasture morning landscape"
          width={1600}
          height={960}
          loading="eager"
          fetchPriority="high"
        />
        <div className="hero-overlay" aria-hidden="true" />
      </div>

      {/* HERO FOREGROUND CONTENT */}
      <div className="relative z-10 flex flex-col items-center justify-center w-full pt-32 sm:pt-40 md:pt-48 gap-12 sm:gap-16 md:gap-24">
        <HeroText text="Every Producer Counted. Every Service Tracked." />

        {/* Dashboard Showcase with Aavin Blue Aura */}
        <motion.div
          initial={{ scale: 0.9, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{
            scale: { type: "spring", stiffness: 80, damping: 18, mass: 1.4 },
            opacity: { duration: 0.8, ease: [0.23, 1, 0.32, 1] },
          }}
          className="relative z-10"
        >
          <div className="relative z-10">
            <WorkspaceShowcase onSelectVillageLogin={(villageId) => onLaunchVillage(villageId)} />
          </div>
          <motion.div
            className="absolute inset-0 rounded-4xl pointer-events-none"
            style={{ boxShadow: "1px -10px 80px -10px #278ecd", opacity: 0 }}
            animate={{ opacity: 0.36 }}
            transition={{ delay: 0.7, duration: 1 }}
          />
        </motion.div>
      </div>

      {/* BELOW SHOWCASE CALL TO ACTION */}
      <div className="flex flex-col items-center justify-center my-24 sm:my-30 gap-10 px-5">
        <h2 className="font-medium text-lg sm:text-2xl text-center text-zinc-900">
          You&apos;ve been managing village dairy sheets manually.
          <br /> Try unified 30-parameter clarity.
        </h2>

        <div className="w-full max-w-2xl">
          <VillagePortalBar
            villages={villages}
            parameterCount={parameterCount}
            onLaunchVillage={(id) => onLaunchVillage(id)}
          />
        </div>

        {/* Tilted Cooperative Badges */}
        <div className="flex flex-col gap-3 items-center">
          <div className="flex items-center gap-2">
            {EMBLEMS.map((item, index) => (
              <button
                key={item.title}
                type="button"
                onClick={() => onNavigate(item.route)}
                title={item.title}
                className="cursor-pointer p-2.5 border border-sky-200 bg-white shadow-md shadow-sky-900/5 rounded-xl hover:-translate-y-2 duration-300 transition-all"
                style={{ transform: `rotate(${rotations[index % rotations.length]}deg)` }}
              >
                <img
                  src={item.icon}
                  alt={item.title}
                  width={item.isWide ? 64 : 28}
                  height={28}
                  decoding="async"
                  className={item.isWide ? "h-7 w-auto object-contain" : "h-7 w-7 object-contain"}
                  loading="lazy"
                />
              </button>
            ))}
          </div>
          <p className="text-zinc-700 font-medium text-sm sm:text-base text-center">
            Madurai District Co-operative Milk Producers&apos; Union · ஆவின் மதுரை
          </p>
        </div>
      </div>
    </section>
  );
}
