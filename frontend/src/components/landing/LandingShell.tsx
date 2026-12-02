import type { SchemaResponse, VillageUser } from "@/types/membadu";
import { UNION_TOTALS } from "@/data/membaduLandingData";
import { AboutPage } from "./AboutPage";
import { ContactPage } from "./ContactPage";
import { FAQ } from "./FAQ";
import { Features } from "./Features";
import { Footer } from "./Footer";
import { Hero } from "./Hero";
import { HowItWorks } from "./HowItWorks";
import { Navbar, type LandingRoute } from "./Navbar";

interface LandingShellProps {
  route: "/" | "/about" | "/contact";
  schema: SchemaResponse | null;
  user: VillageUser | null;
  onNavigate: (route: LandingRoute, villageId?: string) => void;
}

export function LandingShell({ route, schema, user, onNavigate }: LandingShellProps) {
  const parameterCount =
    schema && schema.core_columns.length + schema.service_columns.length > 0
      ? schema.core_columns.length + schema.service_columns.length
      : UNION_TOTALS.parameters;

  const handleLaunchVillage = (villageId?: string) => {
    onNavigate("/login", villageId);
  };

  return (
    <div className="landing-surface min-h-screen w-full selection:bg-[#278ecd] selection:text-white">
      <Navbar
        currentRoute={route}
        onNavigate={onNavigate}
        isAuthenticated={user !== null}
        activeVillageName={user?.village_name}
      />

      {route === "/" && (
        <>
          <Hero
            villages={schema?.villages ?? []}
            parameterCount={parameterCount}
            onLaunchVillage={handleLaunchVillage}
            onNavigate={onNavigate}
          />
          <Features onLaunchLogin={() => handleLaunchVillage()} />
          <HowItWorks />
          <FAQ onNavigate={onNavigate} />
        </>
      )}

      {route === "/about" && <AboutPage onNavigate={onNavigate} />}

      {route === "/contact" && <ContactPage onNavigate={onNavigate} />}

      <Footer onNavigate={onNavigate} />
    </div>
  );
}
