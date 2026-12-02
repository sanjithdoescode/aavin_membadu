import { useEffect, useState } from "react";
import { motion, AnimatePresence } from "motion/react";

export type LandingRoute = "/" | "/about" | "/contact" | "/login";

interface NavbarProps {
  currentRoute: LandingRoute;
  onNavigate: (route: LandingRoute, villageId?: string) => void;
  isAuthenticated?: boolean;
  activeVillageName?: string;
}

const NAV_ITEMS: { title: string; route: LandingRoute }[] = [
  { title: "About", route: "/about" },
  { title: "Contact", route: "/contact" },
];

const navItemVariants = {
  hidden: (isMobile: boolean) => ({
    opacity: isMobile ? 0 : 1,
    y: isMobile ? 10 : 0,
  }),
  visible: {
    opacity: 1,
    y: 0,
  },
};

const underlineVariants = {
  hidden: { width: 0 },
  visible: { width: 0 },
  hover: { width: "100%" },
};

function NavLinks({
  isMobile = false,
  currentRoute,
  onNavigate,
  onAfterClick,
}: {
  isMobile?: boolean;
  currentRoute: LandingRoute;
  onNavigate: (route: LandingRoute) => void;
  onAfterClick?: () => void;
}) {
  return (
    <div className={`${isMobile ? "flex flex-col gap-5 items-center" : "flex gap-5 items-center"} font-semibold`}>
      {NAV_ITEMS.map((item, idx) => {
        const active = currentRoute === item.route;
        return (
          <motion.div
            key={item.route}
            className={`relative ${isMobile ? "group" : ""}`}
            variants={navItemVariants}
            custom={isMobile}
            initial="hidden"
            animate="visible"
            whileHover={!isMobile ? "hover" : undefined}
            transition={{ duration: 0.28, delay: isMobile ? 0.3 + idx * 0.06 : 0 }}
          >
            <button
              type="button"
              onClick={() => {
                onNavigate(item.route);
                onAfterClick?.();
              }}
              className="block cursor-pointer bg-transparent p-0"
            >
              <span className={`cursor-pointer transition-colors ${active ? "text-[#38bdf8]" : "text-white"}`}>
                {item.title}
              </span>
              {isMobile && (
                <span className="absolute bottom-0 left-0 h-[2px] bg-white rounded-full w-0 group-hover:w-full transition-all duration-500 ease-[cubic-bezier(0.23,1,0.32,1)]" />
              )}
            </button>

            {!isMobile && (
              <motion.div
                className="absolute bottom-0 left-0 h-[2px] bg-white rounded-full"
                variants={underlineVariants}
                transition={{ duration: 0.45, ease: [0.23, 1, 0.32, 1] }}
              />
            )}
          </motion.div>
        );
      })}
    </div>
  );
}

function BurgerButton({ isOpen, toggle }: { isOpen: boolean; toggle: () => void }) {
  return (
    <button
      type="button"
      onClick={toggle}
      className="flex cursor-pointer flex-col gap-1 p-2 hover:bg-zinc-800 rounded-lg transition-colors duration-200"
      aria-label="Toggle mobile menu"
    >
      <div className={`w-5 h-0.5 bg-white transition-all duration-300 ${isOpen ? "rotate-45 translate-y-1.5" : ""}`} />
      <div className={`w-5 h-0.5 bg-white transition-all duration-300 ${isOpen ? "opacity-0" : ""}`} />
      <div className={`w-5 h-0.5 bg-white transition-all duration-300 ${isOpen ? "-rotate-45 -translate-y-1.5" : ""}`} />
    </button>
  );
}

export function Navbar({ currentRoute, onNavigate, isAuthenticated, activeVillageName }: NavbarProps) {
  const [isVisible, setIsVisible] = useState(true);
  const [lastScrollY, setLastScrollY] = useState(0);
  const [scrollDelta, setScrollDelta] = useState(0);
  const [isMobileMenuOpen, setIsMobileMenuOpen] = useState(false);

  const scrollThreshold = 120;

  useEffect(() => {
    const handleScroll = () => {
      const current = window.scrollY;
      const diff = current - lastScrollY;
      const newDelta = Math.sign(scrollDelta) === Math.sign(diff) ? scrollDelta + diff : diff;

      setScrollDelta(newDelta);

      if (current < 50) {
        setIsVisible(true);
        setScrollDelta(0);
      } else if (newDelta > scrollThreshold && current > 150) {
        setIsVisible(false);
      } else if (newDelta < -50 || diff < 0) {
        setIsVisible(true);
        setScrollDelta(0);
      }

      setLastScrollY(current);
    };

    window.addEventListener("scroll", handleScroll, { passive: true });
    return () => window.removeEventListener("scroll", handleScroll);
  }, [lastScrollY, scrollDelta]);

  useEffect(() => {
    const handleClick = (e: MouseEvent) => {
      const target = e.target as Element;
      if (isMobileMenuOpen && !target.closest(".mobile-menu-container")) {
        setIsMobileMenuOpen(false);
      }
    };
    if (isMobileMenuOpen) document.addEventListener("mousedown", handleClick);
    return () => document.removeEventListener("mousedown", handleClick);
  }, [isMobileMenuOpen]);

  const ctaLabel = isAuthenticated ? `Open ${activeVillageName ?? "Workspace"}` : "Village Sign In";

  return (
    <div className="mobile-menu-container fixed top-0 left-0 w-full h-[100px] flex items-center justify-center z-50 pointer-events-none">
      <motion.div
        initial={{ scaleX: 0, scaleY: 0, opacity: 0 }}
        animate={{
          scaleX: isVisible ? 1 : 0,
          scaleY: isVisible ? 1 : 0,
          opacity: isVisible ? 1 : 0,
        }}
        transition={{ duration: 0.45, ease: [0.23, 1, 0.32, 1] }}
        className="pointer-events-auto border border-zinc-700 bg-black py-2 md:py-3 px-5 md:px-7 rounded-full flex items-center justify-between w-[92%] md:w-auto md:gap-20 lg:gap-28 shadow-2xl shadow-zinc-800 origin-center"
      >
        {/* Brand Logo */}
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          transition={{ duration: 0.4, ease: [0.23, 1, 0.32, 1] }}
          className="flex gap-3 items-center"
        >
          <button
            type="button"
            onClick={() => {
              onNavigate("/");
              window.scrollTo({ top: 0, behavior: "smooth" });
            }}
            className="flex items-center gap-3 cursor-pointer"
          >
            <span className="flex h-10 w-10 items-center justify-center">
              <img src="/branding/aavin-membadu-logo.png" alt="Aavin Membadu Madurai Logo" className="h-10 w-10 object-contain" />
            </span>
            <span className="text-white font-semibold text-lg sm:text-xl tracking-tight whitespace-nowrap">
              Aavin Membadu
            </span>
          </button>
        </motion.div>

        {/* Mobile Burger */}
        <div className="md:hidden">
          <BurgerButton isOpen={isMobileMenuOpen} toggle={() => setIsMobileMenuOpen((v) => !v)} />
        </div>

        {/* Desktop Nav */}
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: isVisible ? 1 : 0 }}
          transition={{ duration: 0.25, delay: 0.08 }}
          className="hidden md:flex gap-5 items-center"
        >
          <NavLinks currentRoute={currentRoute} onNavigate={onNavigate} />

          <button
            type="button"
            onClick={() => onNavigate("/login")}
            className="cursor-pointer px-5 bg-linear-to-t from-zinc-800 to-zinc-700 border border-zinc-700 hover:from-zinc-900 hover:to-zinc-800 font-semibold text-white py-2 rounded-full transition-all duration-300 whitespace-nowrap"
          >
            {ctaLabel}
          </button>

          <a
            href={currentRoute === "/" ? "#village-portal" : "/"}
            onClick={(e) => {
              if (currentRoute !== "/") {
                e.preventDefault();
                onNavigate("/");
              }
            }}
            className="flex items-center gap-2 bg-white/10 hover:bg-white/20 border border-zinc-600 rounded-full px-4 py-2 transition-all duration-300 whitespace-nowrap"
            title="30 Register Columns across 5 Madurai Societies"
          >
            <span className="h-2 w-2 rounded-full bg-[#81bf41]" />
            <span className="text-white font-medium text-sm">30 Cols · 5</span>
          </a>
        </motion.div>
      </motion.div>

      {/* Mobile Dropdown */}
      <AnimatePresence>
        {isMobileMenuOpen && (
          <motion.div
            style={{ transformOrigin: "top center" }}
            initial={{ opacity: 0, scale: 0.95, y: -20 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.95, y: -10 }}
            transition={{ type: "spring", bounce: 0, duration: 0.4 }}
            className="md:hidden absolute top-full left-1/2 -translate-x-1/2 mt-4 w-80 max-w-[calc(100vw-2rem)] border border-zinc-700 rounded-3xl bg-black shadow-2xl shadow-zinc-800 overflow-hidden pointer-events-auto"
          >
            <div className="p-6 pb-8 flex flex-col items-center">
              <NavLinks
                isMobile
                currentRoute={currentRoute}
                onNavigate={onNavigate}
                onAfterClick={() => setIsMobileMenuOpen(false)}
              />
              <div className="mt-6 w-full">
                <button
                  type="button"
                  onClick={() => {
                    setIsMobileMenuOpen(false);
                    onNavigate("/login");
                  }}
                  className="w-full cursor-pointer text-center bg-linear-to-t from-zinc-800 to-zinc-700 border border-zinc-700 hover:from-zinc-900 hover:to-zinc-800 font-semibold text-white py-2.5 rounded-full transition-all duration-300"
                >
                  {ctaLabel}
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
