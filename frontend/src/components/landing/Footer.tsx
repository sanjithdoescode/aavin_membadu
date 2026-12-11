import { useState, type FormEvent } from "react";
import { CornerDownRight } from "lucide-react";
import { VILLAGE_SUMMARIES } from "@/data/membaduLandingData";
import type { LandingRoute } from "./Navbar";

interface FooterProps {
  onNavigate: (route: LandingRoute, villageId?: string) => void;
}

const FOOTER_ITEMS: { title: string; route: LandingRoute }[] = [
  { title: "Home", route: "/" },
  { title: "About", route: "/about" },
  { title: "Contact", route: "/contact" },
  { title: "Village Sign In", route: "/login" },
];

export function Footer({ onNavigate }: FooterProps) {
  const [villageQuery, setVillageQuery] = useState("");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const handleQuickJump = (e: FormEvent) => {
    e.preventDefault();
    const q = villageQuery.trim().toLowerCase();
    const match = VILLAGE_SUMMARIES.find(
      (v) =>
        v.id === q ||
        v.name.toLowerCase().includes(q) ||
        v.societyCode.toLowerCase() === q ||
        v.username === q,
    );
    if (match) {
      setStatusMsg(null);
      onNavigate("/login", match.id);
    } else if (!q) {
      onNavigate("/login");
    } else {
      setStatusMsg("Try: thirumanagalam, melur, usilampatti, chelampatti, or vadipati");
    }
  };

  return (
    <section className="w-full h-[640px] sm:h-[740px] lg:h-[820px] p-2 sm:p-3 lg:p-4 relative overflow-x-hidden">
      <img
        src="/landing/footer-bg.webp"
        alt="Aavin Membadu Atmospheric Backdrop"
        width={1600}
        height={1000}
        decoding="async"
        className="w-full h-full object-cover object-center rounded-2xl sm:rounded-3xl lg:rounded-4xl"
        loading="lazy"
      />
      <div className="absolute text-white inset-0 p-2 sm:p-3 lg:p-4 w-full h-full flex flex-col">
        {/* Upper Showcase */}
        <div className="flex-1 w-full pt-8 sm:pt-12 lg:pt-16 flex flex-col items-center justify-center gap-6 sm:gap-8 lg:gap-10">
          <h2 className="font-medium text-2xl sm:text-3xl lg:text-4xl xl:text-5xl 2xl:text-6xl text-center max-w-sm sm:max-w-2xl lg:max-w-3xl xl:max-w-4xl px-4 leading-tight">
            Unifying dairy records before the next morning shift begins.
          </h2>

          <div className="flex flex-col gap-2 sm:gap-3 items-center">
            <div className="flex gap-2 sm:gap-3 lg:gap-4">
              <button
                type="button"
                onClick={() => onNavigate("/about")}
                className="cursor-pointer p-2 sm:p-2.5 lg:p-3 border border-zinc-300 bg-white shadow-zinc-500 rounded-lg sm:rounded-xl hover:-translate-y-1 sm:hover:-translate-y-2 duration-300 transition-all"
                style={{ transform: "rotate(-5deg)" }}
                title="Aavin Madurai Logo"
              >
                <img src="/branding/aavin-logo.svg" alt="Aavin" className="h-5 w-auto sm:h-6 object-contain" />
              </button>
              <button
                type="button"
                onClick={() => onNavigate("/login")}
                className="cursor-pointer p-2 sm:p-2.5 lg:p-3 border border-zinc-300 bg-white shadow-zinc-500 rounded-lg sm:rounded-xl hover:-translate-y-1 sm:hover:-translate-y-2 duration-300 transition-all"
                style={{ transform: "rotate(4deg)" }}
                title="Aavin Membadu"
              >
                <img
                  src="/branding/aavin-membadu-logo-ui.webp"
                  alt="Aavin Membadu"
                  width={28}
                  height={28}
                  decoding="async"
                  className="h-6 w-6 sm:h-7 sm:w-7 object-contain"
                />
              </button>
            </div>

            <p className="text-zinc-400 font-medium text-sm sm:text-base text-center px-4">
              Madurai District Co-operative Milk Producers&apos; Union
            </p>
          </div>
        </div>

        {/* Bottom Dashed Translucent Dock */}
        <div className="w-full backdrop-blur-2xl border-dashed border-t border-zinc-700 flex flex-col sm:flex-row rounded-b-2xl sm:rounded-b-3xl lg:rounded-b-4xl">
          <div className="sm:w-[65%] lg:w-[70%] border-r-0 sm:border-r border-dashed border-zinc-700 flex flex-col justify-center p-5 sm:p-6 lg:p-8 xl:p-10">
            <div className="grid grid-cols-2 sm:flex sm:flex-wrap gap-3 sm:gap-6">
              {FOOTER_ITEMS.map((item) => (
                <button
                  key={item.title}
                  type="button"
                  onClick={() => {
                    onNavigate(item.route);
                    window.scrollTo({ top: 0, behavior: "smooth" });
                  }}
                  className="cursor-pointer text-left text-white text-sm sm:text-base lg:text-lg font-medium hover:text-zinc-300 transition-colors"
                >
                  {item.title}
                </button>
              ))}
            </div>
          </div>

          <div className="sm:w-[35%] lg:w-[30%] p-5 sm:p-6 lg:p-8 xl:p-10 flex flex-col gap-3">
            <div className="text-white font-medium text-sm sm:text-base lg:text-lg">
              Quick Society Portal
            </div>
            <form onSubmit={handleQuickJump} className="w-full">
              <div className="w-full h-11 lg:h-12 bg-[#121111cb] rounded-lg sm:rounded-xl border border-zinc-700 flex justify-between p-[2px]">
                <input
                  type="text"
                  list="aavin-villages-list"
                  value={villageQuery}
                  onChange={(e) => {
                    setVillageQuery(e.target.value);
                    setStatusMsg(null);
                  }}
                  placeholder="thirumanagalam, melur..."
                  className="w-full px-3 sm:px-4 focus:outline-none text-sm bg-transparent text-white placeholder-zinc-400"
                />
                <datalist id="aavin-villages-list">
                  {VILLAGE_SUMMARIES.map((v) => (
                    <option key={v.id} value={v.id}>
                      {v.name} ({v.societyCode})
                    </option>
                  ))}
                </datalist>
                <button
                  type="submit"
                  className="w-fit cursor-pointer px-4 sm:px-5 py-1.5 bg-[#292929] hover:bg-[#3a3a3a] rounded-lg sm:rounded-xl flex gap-2 items-center transition-colors shrink-0"
                >
                  <CornerDownRight className="h-3.5 w-3.5" />
                  <span className="text-xs sm:text-sm font-medium">Open</span>
                </button>
              </div>
              {statusMsg && <p className="mt-1.5 text-[11px] text-sky-300">{statusMsg}</p>}
            </form>
          </div>
        </div>
      </div>
    </section>
  );
}
