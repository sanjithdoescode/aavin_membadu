import { useState } from "react";
import { ArrowRight } from "lucide-react";
import { motion, AnimatePresence } from "motion/react";
import { FAQ_ITEMS } from "@/data/membaduLandingData";
import type { LandingRoute } from "./Navbar";

interface FAQProps {
  onNavigate: (route: LandingRoute) => void;
}

export function FAQ({ onNavigate }: FAQProps) {
  const [open, setOpen] = useState(0);

  return (
    <section
      id="faq"
      className="w-full h-fit px-6 lg:px-8 xl:px-10 2xl:px-20 my-16 sm:my-20 lg:my-24 xl:my-32 2xl:my-40 overflow-x-hidden"
    >
      {/* Top Row */}
      <div className="flex flex-col lg:flex-row justify-between w-full gap-8 lg:gap-12">
        <h3 className="text-3xl sm:text-4xl lg:text-5xl xl:text-6xl font-medium text-zinc-900 leading-tight">
          Got questions?
          <br className="hidden sm:block" />
          <span className="sm:hidden"> </span>We&apos;ve got answers.
        </h3>

        <div className="flex flex-col gap-6 sm:gap-8 lg:gap-10 max-w-full lg:max-w-md text-left lg:text-right">
          <p className="text-base sm:text-lg lg:text-xl text-zinc-600 leading-relaxed">
            Here&apos;s everything society secretaries and union coordinators need to know before signing in.
          </p>

          <button
            type="button"
            onClick={() => onNavigate("/contact")}
            className="text-[#278ecd] text-base sm:text-lg font-semibold flex gap-3 items-center justify-start lg:justify-end w-fit lg:ml-auto cursor-pointer hover:opacity-80 transition-opacity"
          >
            <span>Contact union desk</span>
            <ArrowRight className="h-4 w-4 sm:h-5 sm:w-5 -rotate-45 shrink-0" />
          </button>
        </div>
      </div>

      {/* FAQ Accordion List */}
      <div className="mt-12 sm:mt-16 lg:mt-20 space-y-3 sm:space-y-4 lg:space-y-5 w-full">
        {FAQ_ITEMS.map((item, index) => {
          const isOpen = open === index;

          return (
            <div
              key={item.id}
              className="border border-sky-200 rounded-lg sm:rounded-xl lg:rounded-2xl p-4 sm:p-5 lg:p-6 transition-all bg-white shadow-sm hover:shadow-md"
            >
              <button
                type="button"
                className="w-full flex items-center justify-between cursor-pointer text-left"
                onClick={() => setOpen(isOpen ? -1 : index)}
              >
                <div className="flex items-center gap-3 sm:gap-4 lg:gap-5 flex-1 min-w-0">
                  <span className="h-8 w-8 sm:h-9 sm:w-9 lg:h-10 lg:w-10 flex items-center justify-center bg-sky-100 text-[#1d6fa5] rounded-full font-medium text-xs sm:text-sm shrink-0">
                    {item.id}
                  </span>
                  <span className="text-base sm:text-lg lg:text-xl font-medium text-zinc-900 leading-tight pr-2">
                    {item.question}
                  </span>
                </div>

                <motion.span
                  key={isOpen ? "minus" : "plus"}
                  initial={{ rotate: -90, opacity: 0 }}
                  animate={{ rotate: 0, opacity: 1 }}
                  exit={{ rotate: 90, opacity: 0 }}
                  transition={{ duration: 0.25 }}
                  className="text-[#278ecd] text-xl sm:text-2xl lg:text-3xl leading-none select-none shrink-0 ml-2"
                >
                  {isOpen ? "−" : "+"}
                </motion.span>
              </button>

              <AnimatePresence>
                {isOpen && (
                  <motion.div
                    initial={{ height: 0, opacity: 0, y: -4 }}
                    animate={{ height: "auto", opacity: 1, y: 0 }}
                    exit={{ height: 0, opacity: 0, y: -4 }}
                    transition={{ duration: 0.35, ease: "easeInOut" }}
                    className="overflow-hidden"
                  >
                    <p className="mt-3 sm:mt-4 text-sm sm:text-base lg:text-lg text-zinc-600 leading-relaxed pb-2 sm:pb-3 pl-11 sm:pl-13 lg:pl-15">
                      {item.answer}
                    </p>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          );
        })}
      </div>
    </section>
  );
}
