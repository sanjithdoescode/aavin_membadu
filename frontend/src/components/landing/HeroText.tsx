import { useRef } from "react";
import { motion } from "motion/react";
import { useGSAP } from "@gsap/react";
import gsap from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";

gsap.registerPlugin(ScrollTrigger);

export function HeroText({ text }: { text: string }) {
  const words = text.split(" ");
  const heroTextRef = useRef<HTMLHeadingElement>(null);

  useGSAP(
    () => {
      if (!heroTextRef.current) return;

      gsap.to(heroTextRef.current, {
        opacity: 0,
        scale: 0.86,
        y: -24,
        scrollTrigger: {
          trigger: heroTextRef.current,
          start: "top 120px",
          end: "top -140px",
          scrub: 1.2,
        },
      });
    },
    { scope: heroTextRef },
  );

  return (
    <h1
      ref={heroTextRef}
      className="w-full px-4 text-[2.25rem] sm:text-6xl md:text-7xl lg:text-8xl max-w-4xl mx-auto text-center font-bold flex flex-wrap justify-center content-center gap-x-2.5 sm:gap-x-3.5 gap-y-1 sm:gap-y-2 text-zinc-950 tracking-tight leading-[1.04]"
    >
      {words.map((word, index) => (
        <motion.span
          key={`${word}-${index}`}
          initial={{ opacity: 0, y: 20 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{
            duration: 0.42,
            delay: index * 0.05,
            ease: [0.23, 1, 0.32, 1],
          }}
          className="inline-block"
        >
          {word}
        </motion.span>
      ))}
    </h1>
  );
}
