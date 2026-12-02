import { useState, type ChangeEvent, type FormEvent } from "react";
import { motion } from "motion/react";
import { CheckCircle2 } from "lucide-react";
import { VILLAGE_SUMMARIES } from "@/data/membaduLandingData";
import type { LandingRoute } from "./Navbar";

interface ContactFormData {
  name: string;
  village: string;
  intent:
    | "Village Account & Password"
    | "Excel Consolidation Mapping"
    | "30-Parameter Schema Query"
    | "General Union Support";
  message: string;
}

interface ContactPageProps {
  onNavigate: (route: LandingRoute, villageId?: string) => void;
}

export function ContactPage({ onNavigate }: ContactPageProps) {
  const [formData, setFormData] = useState<ContactFormData>({
    name: "",
    village: "Thirumanagalam (MD-THM-01)",
    intent: "Village Account & Password",
    message: "",
  });
  const [submitted, setSubmitted] = useState(false);

  const handleChange = (
    e: ChangeEvent<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>,
  ) => {
    const { name, value } = e.target;
    setFormData((prev) => ({ ...prev, [name]: value }));
    setSubmitted(false);
  };

  const handleSubmit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    const subject = encodeURIComponent(`[Aavin Membadu · ${formData.village}] ${formData.intent}`);
    const body = encodeURIComponent(
      `Name: ${formData.name}\nVillage Society: ${formData.village}\nTopic: ${formData.intent}\n\nMessage:\n${formData.message}`,
    );
    setSubmitted(true);
    window.location.href = `mailto:membadu-support@aavinmadurai.coop?subject=${subject}&body=${body}`;
  };

  return (
    <main className="min-h-screen bg-[#f5f9fd] text-zinc-900 pt-32 pb-20 selection:bg-[#278ecd] selection:text-white">
      {/* Hero Header */}
      <section className="max-w-7xl mx-auto px-6 mb-20">
        <motion.div
          initial={{ opacity: 0, y: 16 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.45 }}
        >
          <span className="text-sm font-mono uppercase tracking-[0.3em] text-[#278ecd] mb-6 block font-bold">
            Madurai Union Coordination
          </span>
          <h1 className="text-5xl sm:text-6xl md:text-8xl font-medium tracking-tighter leading-[0.95] mb-8">
            Let&apos;s start a <br />
            <span className="italic font-serif text-zinc-500">
              society conversation.
            </span>
          </h1>
        </motion.div>
      </section>

      <section className="max-w-7xl mx-auto px-6 grid grid-cols-1 lg:grid-cols-2 gap-16 lg:gap-20 items-start mb-28">
        {/* LEFT: Union Desk & Quick Village Portals */}
        <motion.div
          initial={{ opacity: 0, x: -30 }}
          whileInView={{ opacity: 1, x: 0 }}
          viewport={{ once: true }}
          className="space-y-12"
        >
          <div>
            <h2 className="text-sm font-mono uppercase tracking-[0.2em] text-zinc-400 mb-6 flex items-center gap-4">
              <span className="w-8 h-[1px] bg-zinc-300" /> Support Desk
            </h2>
            <p className="text-xl leading-relaxed text-zinc-700 max-w-md">
              Need assistance mapping legacy Tamil Excel sheets, resetting a village society login, or
              reviewing Column 1–30 rules? Reach out to the Aavin Membadu team.
            </p>
          </div>

          <div className="space-y-4">
            <h2 className="text-sm font-mono uppercase tracking-[0.2em] text-zinc-400">
              Union Registry Desk
            </h2>
            <p className="text-xl font-medium underline underline-offset-4 decoration-zinc-300 hover:decoration-[#278ecd] transition-all">
              membadu-support@aavinmadurai.coop
            </p>
            <p className="text-sm text-zinc-500">
              Madurai District Co-operative Milk Producers&apos; Union Ltd., Madurai, Tamil Nadu
            </p>
          </div>

          <div className="space-y-4">
            <h2 className="text-sm font-mono uppercase tracking-[0.2em] text-zinc-400">
              Direct Society Sign-In Portals
            </h2>
            <div className="flex flex-wrap gap-2">
              {VILLAGE_SUMMARIES.map((v) => (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => onNavigate("/login", v.id)}
                  className="cursor-pointer rounded-full border border-zinc-300 bg-white px-4 py-2 text-xs font-medium text-zinc-800 hover:border-[#278ecd] hover:text-[#278ecd] transition-colors"
                >
                  {v.name} ({v.societyCode})
                </button>
              ))}
            </div>
          </div>
        </motion.div>

        {/* RIGHT: Stacked Paper Inquiry Form */}
        <motion.div
          initial={{ opacity: 0, scale: 0.98 }}
          whileInView={{ opacity: 1, scale: 1 }}
          viewport={{ once: true }}
          className="relative"
        >
          <div className="absolute inset-0 bg-zinc-200 translate-x-2 translate-y-2 rounded-sm -z-10" />

          <div className="bg-white border border-zinc-200 p-8 sm:p-10 md:p-14 shadow-sm rounded-sm">
            <form onSubmit={handleSubmit} className="space-y-9">
              <div className="grid grid-cols-1 md:grid-cols-2 gap-8">
                <div className="relative">
                  <label className="text-[10px] font-mono uppercase tracking-widest text-zinc-400 block mb-2">
                    Secretary / Officer Name
                  </label>
                  <input
                    required
                    type="text"
                    name="name"
                    value={formData.name}
                    onChange={handleChange}
                    placeholder="e.g. M. Karuppasamy"
                    className="w-full bg-transparent border-b border-zinc-200 py-2 focus:outline-none focus:border-[#278ecd] transition-colors placeholder:text-zinc-300"
                  />
                </div>
                <div className="relative">
                  <label className="text-[10px] font-mono uppercase tracking-widest text-zinc-400 block mb-2">
                    Village Society
                  </label>
                  <select
                    name="village"
                    value={formData.village}
                    onChange={handleChange}
                    className="w-full bg-transparent border-b border-zinc-200 py-2 focus:outline-none focus:border-[#278ecd] transition-colors cursor-pointer"
                  >
                    {VILLAGE_SUMMARIES.map((v) => (
                      <option key={v.id} value={`${v.name} (${v.societyCode})`}>
                        {v.name} ({v.societyCode})
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="relative">
                <label className="text-[10px] font-mono uppercase tracking-widest text-zinc-400 block mb-2">
                  Request Category
                </label>
                <select
                  name="intent"
                  value={formData.intent}
                  onChange={handleChange}
                  className="w-full bg-transparent border-b border-zinc-200 py-2 focus:outline-none focus:border-[#278ecd] transition-colors cursor-pointer"
                >
                  <option value="Village Account & Password">Village Account &amp; Password</option>
                  <option value="Excel Consolidation Mapping">Excel Consolidation Mapping</option>
                  <option value="30-Parameter Schema Query">30-Parameter Schema Query</option>
                  <option value="General Union Support">General Union Support</option>
                </select>
              </div>

              <div className="relative">
                <label className="text-[10px] font-mono uppercase tracking-widest text-zinc-400 block mb-2">
                  Details
                </label>
                <textarea
                  required
                  name="message"
                  value={formData.message}
                  onChange={handleChange}
                  rows={4}
                  placeholder="Describe the register sheet, member count, or assistance needed..."
                  className="w-full bg-transparent border-b border-zinc-200 py-2 focus:outline-none focus:border-[#278ecd] transition-colors placeholder:text-zinc-300 resize-none"
                />
              </div>

              <button
                type="submit"
                className="w-full cursor-pointer bg-zinc-900 text-white py-4 sm:py-5 rounded-full font-bold hover:bg-[#278ecd] transition-all duration-300 uppercase tracking-widest text-xs shadow-lg shadow-zinc-200 active:scale-[0.98]"
              >
                Open Mail &amp; Send
              </button>

              {submitted && (
                <div className="flex items-center justify-center gap-2 text-xs text-emerald-700 font-medium">
                  <CheckCircle2 className="h-4 w-4" />
                  Mail draft opened with your society details pre-filled.
                </div>
              )}

              <p className="text-[10px] font-mono text-zinc-400 text-center leading-relaxed italic">
                Clicking opens your default mail client with society metadata pre-filled.
              </p>
            </form>
          </div>
        </motion.div>
      </section>

      {/* Closing Quote */}
      <section className="max-w-7xl mx-auto px-6 border-t border-zinc-200 pt-16 text-center">
        <div className="font-serif italic text-2xl sm:text-3xl text-zinc-500 mb-4 max-w-2xl mx-auto leading-tight">
          &ldquo;Every cooperative society grows stronger when every producer&apos;s effort is clearly
          recorded.&rdquo;
        </div>
        <p className="font-mono text-[10px] uppercase tracking-[0.4em] text-zinc-400">
          — AAVIN MEMBADU · MADURAI
        </p>
      </section>
    </main>
  );
}
