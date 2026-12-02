import {
  AddCircle,
  AppDots,
  ChartPie,
  Clipboard,
  File as DuoFile,
  FolderUpload,
} from "@duo-icons/react";
import {
  Columns3,
  Download,
  FileSpreadsheet,
  Globe,
  KeyRound,
  LayoutList,
  LogOut,
  Moon,
  Plus,
  Search,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import { AnimatePresence } from "motion/react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { AccountDialog } from "@/components/AccountDialog";
import { AnalyticsView } from "@/components/AnalyticsView";
import {
  DashboardButton,
  DashboardConfirmDialog,
  DashboardFilterMenu,
  DashboardMenu,
  DashboardMenuContent,
  DashboardMenuItem,
  DashboardMenuLabel,
  DashboardMenuSeparator,
  DashboardMenuTrigger,
  DashboardPopover,
  DashboardPopoverContent,
  DashboardPopoverTrigger,
  DashboardShell,
  type DashboardShellNavItem,
  type DashboardShellNavSection,
} from "@/components/block/dashboard-shell";
import { ExcelImportView } from "@/components/ExcelImportView";
import { LandingShell } from "@/components/landing/LandingShell";
import type { LandingRoute } from "@/components/landing/Navbar";
import { LoginView } from "@/components/LoginView";
import { RecordDetailPanel } from "@/components/RecordDetailPanel";
import { RecordFormView } from "@/components/RecordFormView";
import { RecordsTable, type RecordSortKey, type RecordSortState } from "@/components/RecordsTable";
import { SchemaGuideView } from "@/components/SchemaGuideView";
import {
  BarDivider,
  EmptyState,
  FloatingBar,
  RollingCount,
  ShellDialog,
  StatTile,
} from "@/components/shared/ObsidianPrimitives";
import {
  bulkDeleteRecords,
  clearAuthSession,
  deleteRecord,
  downloadExportFile,
  fetchAnalytics,
  fetchCurrentUser,
  fetchRecord,
  fetchRecords,
  fetchSchema,
  getStoredToken,
  getStoredUser,
  setAuthSession,
} from "@/lib/api";
import { cn } from "@/lib/utils";
import type {
  MemberRecord,
  RecordsSummary,
  SchemaResponse,
  VillageAnalytics,
  VillageUser,
} from "@/types/membadu";

type WorkspaceView =
  | "records"
  | "analytics"
  | "new-record"
  | "import-excel"
  | "cat-loans"
  | "cat-feed"
  | "cat-vet"
  | "cat-equipment"
  | "cat-insurance"
  | "schema-guide";

const VIEW_CATEGORY_MAP: Partial<Record<WorkspaceView, string>> = {
  "cat-loans": "Loans & Financial",
  "cat-feed": "Feed & Fodder",
  "cat-vet": "Veterinary & Breeding",
  "cat-equipment": "Infrastructure & Equipment",
  "cat-insurance": "Insurance & Welfare",
};

const RECORDS_TABS = [
  { value: "all", label: "All records" },
  { value: "high_yield", label: "High milk (80+ L)" },
  { value: "in_milk", label: "Active milch herd" },
  { value: "multi_service", label: "5+ services" },
];

const SORT_OPTIONS: { value: RecordSortKey; label: string }[] = [
  { value: "sl_no", label: "Sl. No." },
  { value: "name", label: "Member Name" },
  { value: "milk", label: "Milk Poured" },
  { value: "in_milk", label: "In Milk Animals" },
  { value: "services", label: "Services Count" },
  { value: "updated", label: "Recently Updated" },
];

type AppRoute = LandingRoute | "/app";

function parsePathname(pathname: string): AppRoute {
  if (pathname === "/about") return "/about";
  if (pathname === "/contact") return "/contact";
  if (pathname === "/login") return "/login";
  if (pathname === "/app") return "/app";
  return "/";
}

const numFmt = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 1 });

export function App() {
  const [route, setRoute] = useState<AppRoute>(() => parsePathname(window.location.pathname));
  const [selectedVillageForLogin, setSelectedVillageForLogin] = useState<string | undefined>(undefined);
  const [isDark, setIsDark] = useState<boolean>(() => localStorage.getItem("aavin_theme") === "dark");
  const [schema, setSchema] = useState<SchemaResponse | null>(null);
  const [user, setUser] = useState<VillageUser | null>(() => getStoredUser());
  const [booting, setBooting] = useState<boolean>(true);

  const [view, setView] = useState<WorkspaceView>("records");
  const [tab, setTab] = useState<string>("all");
  const [sort, setSort] = useState<RecordSortState>({ key: "sl_no", order: "asc" });
  const [serviceFilter, setServiceFilter] = useState<string>("all");
  const [sheetFilter, setSheetFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [matrixMode, setMatrixMode] = useState<boolean>(false);

  const [records, setRecords] = useState<MemberRecord[]>([]);
  const [summary, setSummary] = useState<RecordsSummary>({
    total_records: 0,
    total_milk_liters: 0,
    total_in_milk: 0,
    total_dry: 0,
    total_services_availed: 0,
    next_sl_no: 1,
    source_sheets: [],
  });
  const [loadingRecords, setLoadingRecords] = useState<boolean>(false);

  const [analytics, setAnalytics] = useState<VillageAnalytics | null>(null);
  const [loadingAnalytics, setLoadingAnalytics] = useState<boolean>(false);

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [detailRecord, setDetailRecord] = useState<MemberRecord | null>(null);
  const [editingRecord, setEditingRecord] = useState<MemberRecord | null>(null);
  const [formDialogOpen, setFormDialogOpen] = useState<boolean>(false);
  const [accountOpen, setAccountOpen] = useState<boolean>(false);

  const [pendingDelete, setPendingDelete] = useState<{ open: boolean; items: MemberRecord[] }>({
    open: false,
    items: [],
  });
  const [toast, setToast] = useState<{ id: number; message: string } | null>(null);

  const isLandingRoute = route === "/" || route === "/about" || route === "/contact";

  useEffect(() => {
    const onPopState = () => {
      setRoute(parsePathname(window.location.pathname));
    };
    window.addEventListener("popstate", onPopState);
    return () => window.removeEventListener("popstate", onPopState);
  }, []);

  const navigate = useCallback(
    (target: AppRoute, villageId?: string) => {
      if (villageId) {
        setSelectedVillageForLogin(villageId);
      }
      let nextRoute = target;
      if (target === "/login" && user) {
        nextRoute = "/app";
      }
      if (window.location.pathname !== nextRoute) {
        window.history.pushState(null, "", nextRoute);
      }
      setRoute(nextRoute);
      window.scrollTo({ top: 0, behavior: "instant" });
    },
    [user],
  );

  useEffect(() => {
    document.documentElement.classList.toggle("dark", isDark && !isLandingRoute);
    localStorage.setItem("aavin_theme", isDark ? "dark" : "light");
  }, [isDark, isLandingRoute]);

  const showToast = useCallback((message: string) => {
    setToast({ id: Date.now(), message });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 4500);
    return () => window.clearTimeout(timer);
  }, [toast]);

  // Bootstrap schema & validate existing token
  useEffect(() => {
    let cancelled = false;
    async function boot() {
      try {
        const schemaData = await fetchSchema();
        if (!cancelled) setSchema(schemaData);

        if (getStoredToken()) {
          try {
            const me = await fetchCurrentUser();
            if (!cancelled) setUser(me);
          } catch {
            clearAuthSession();
            if (!cancelled) setUser(null);
          }
        }
      } catch (err) {
        console.error("Bootstrap error:", err);
      } finally {
        if (!cancelled) setBooting(false);
      }
    }
    void boot();
    return () => {
      cancelled = true;
    };
  }, []);

  const isRecordsTableView = view === "records" || view in VIEW_CATEGORY_MAP;

  const refreshRecords = useCallback(async () => {
    if (!user) return;
    setLoadingRecords(true);
    try {
      const cat = VIEW_CATEGORY_MAP[view];
      const res = await fetchRecords({
        search: searchQuery,
        service: serviceFilter,
        category: cat,
        source_sheet: sheetFilter,
        tab,
        sort: sort.key,
        order: sort.order,
      });
      setRecords(res.records);
      setSummary(res.summary);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to load records");
    } finally {
      setLoadingRecords(false);
    }
  }, [searchQuery, serviceFilter, sheetFilter, showToast, sort.key, sort.order, tab, user, view]);

  const refreshAnalytics = useCallback(async () => {
    if (!user) return;
    setLoadingAnalytics(true);
    try {
      const data = await fetchAnalytics();
      setAnalytics(data);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to load analytics");
    } finally {
      setLoadingAnalytics(false);
    }
  }, [showToast, user]);

  useEffect(() => {
    if (!user) return;
    void refreshRecords();
  }, [refreshRecords, user]);

  useEffect(() => {
    if (user && view === "analytics") {
      void refreshAnalytics();
    }
  }, [refreshAnalytics, user, view]);

  const handleLoginSuccess = (token: string, loggedInUser: VillageUser) => {
    setAuthSession(token, loggedInUser);
    setUser(loggedInUser);
    setView("records");
    setTab("all");
    setServiceFilter("all");
    setSheetFilter("all");
    setSearchQuery("");
    setSelectedIds([]);
    if (window.location.pathname !== "/app") {
      window.history.pushState(null, "", "/app");
    }
    setRoute("/app");
    showToast(`Signed in to ${loggedInUser.village_name} (${loggedInUser.society_code})`);
  };

  const handleSignOut = () => {
    clearAuthSession();
    setUser(null);
    setRecords([]);
    setAnalytics(null);
    setSelectedIds([]);
    setDetailRecord(null);
    if (window.location.pathname !== "/login") {
      window.history.pushState(null, "", "/login");
    }
    setRoute("/login");
  };

  const handleSort = (key: RecordSortKey) => {
    setSort((prev) =>
      prev.key === key
        ? { key, order: prev.order === "asc" ? "desc" : "asc" }
        : { key, order: key === "milk" || key === "services" || key === "in_milk" || key === "updated" ? "desc" : "asc" },
    );
  };

  const toggleSelected = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const visibleSelected = useMemo(
    () => records.filter((r) => selectedIds.includes(r.id)),
    [records, selectedIds],
  );

  const toggleAllVisible = () => {
    const visibleIds = records.map((r) => r.id);
    if (visibleSelected.length === records.length && records.length > 0) {
      setSelectedIds((prev) => prev.filter((id) => !visibleIds.includes(id)));
    } else {
      setSelectedIds((prev) => Array.from(new Set([...prev, ...visibleIds])));
    }
  };

  const confirmDelete = async () => {
    const targets = pendingDelete.items;
    if (targets.length === 0) return;
    try {
      if (targets.length === 1) {
        await deleteRecord(targets[0].id);
        showToast(`Deleted ${targets[0].member_name}`);
      } else {
        await bulkDeleteRecords(targets.map((t) => t.id));
        showToast(`Deleted ${targets.length} records`);
      }
      setSelectedIds((prev) => prev.filter((id) => !targets.some((t) => t.id === id)));
      await refreshRecords();
      if (view === "analytics") await refreshAnalytics();
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Delete failed");
    }
  };

  const openEditModal = (record: MemberRecord) => {
    setEditingRecord(record);
    setFormDialogOpen(true);
  };

  const openQuickNewModal = () => {
    setEditingRecord(null);
    setFormDialogOpen(true);
  };

  const inspectRecordById = async (recordId: string) => {
    const local = records.find((r) => r.id === recordId);
    if (local) {
      setDetailRecord(local);
      return;
    }
    try {
      const rec = await fetchRecord(recordId);
      setDetailRecord(rec);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to load record details");
    }
  };

  const serviceOptions = useMemo(() => {
    const list = schema?.service_columns ?? [];
    return [
      { value: "all", label: "All 24 services" },
      ...list.map((c) => ({
        value: c.key,
        label: `${c.column_no}. ${c.column_no === 25 ? "Col 25 (Blank)" : c.label}`,
      })),
    ];
  }, [schema]);

  const sheetOptions = useMemo(
    () => [{ value: "all", label: "All sheets" }, ...summary.source_sheets.map((s) => ({ value: s, label: s }))],
    [summary.source_sheets],
  );

  if (isLandingRoute) {
    return (
      <LandingShell
        route={route}
        schema={schema}
        user={user}
        onNavigate={(next, villageId) => navigate(next, villageId)}
      />
    );
  }

  if (booting) {
    return (
      <div
        className={cn(
          "obsidian-dashboard-shell flex h-dvh items-center justify-center bg-(--obsidian-dashboard-shell-background) text-xs text-(--obsidian-dashboard-shell-text-subtle)",
          isDark && "dark",
        )}
      >
        Loading Aavin Membadu...
      </div>
    );
  }

  if (!user || !schema || route === "/login") {
    return (
      <LoginView
        key={selectedVillageForLogin ?? "default"}
        villages={schema?.villages ?? []}
        initialVillageId={selectedVillageForLogin}
        isDark={isDark}
        onToggleDark={() => setIsDark((d) => !d)}
        onBackToHome={() => navigate("/")}
        onSuccess={handleLoginSuccess}
      />
    );
  }

  const navigation: DashboardShellNavSection[] = [
    {
      id: "database",
      title: "Database",
      items: [
        { id: "records", label: "All Records", icon: AppDots, count: summary.total_records },
        { id: "analytics", label: "Visualizations", icon: ChartPie },
        { id: "new-record", label: "New Record Form", icon: AddCircle },
        { id: "import-excel", label: "Import Excel", icon: FolderUpload, count: summary.source_sheets.length },
      ],
    },
    {
      id: "services",
      title: "Service Views",
      items: [
        { id: "cat-loans", label: "Loans & Bonus", color: "#2563eb" },
        { id: "cat-feed", label: "Feed & Fodder", color: "#81bf41" },
        { id: "cat-vet", label: "Vet & Breeding", color: "#d97706" },
        { id: "cat-equipment", label: "Equipment & Dairy", color: "#6366f1" },
        { id: "cat-insurance", label: "Insurance & Welfare", color: "#db2777" },
      ],
    },
  ];

  const secondaryNavigation: DashboardShellNavItem[] = [
    { id: "schema-guide", label: "30-Column Schema", icon: Clipboard },
  ];

  const viewTitleMap: Record<WorkspaceView, string> = {
    records: `${user.village_name} Member Records`,
    analytics: `${user.village_name} Visualizations`,
    "new-record": `New Member Record · ${user.village_name}`,
    "import-excel": `Consolidate Excel Sheets · ${user.village_name}`,
    "cat-loans": "Loans & Financial Services",
    "cat-feed": "Feed & Fodder Services",
    "cat-vet": "Veterinary & Breeding",
    "cat-equipment": "Infrastructure & Equipment",
    "cat-insurance": "Insurance & Welfare",
    "schema-guide": "30-Parameter Schema & Villages",
  };

  const totalAnimals = summary.total_in_milk + summary.total_dry;
  const lactatingPct = totalAnimals > 0 ? Math.round((summary.total_in_milk / totalAnimals) * 100) : 0;
  const villageAvgMilk = summary.total_records > 0 ? summary.total_milk_liters / summary.total_records : 0;
  const maxMilkInView = Math.max(1, ...records.map((r) => r.milk_quantity_liters));
  const isFiltered = tab !== "all" || serviceFilter !== "all" || sheetFilter !== "all" || searchQuery.trim() !== "";
  const initials = user.village_name.slice(0, 2).toUpperCase();

  const resetFilters = () => {
    setTab("all");
    setServiceFilter("all");
    setSheetFilter("all");
    setSearchQuery("");
  };

  return (
    <div className={cn("h-dvh w-full", isDark && "dark")}>
      <DashboardShell
        brand={{
          name: "Aavin Membadu",
          description: `${user.village_name} · ${user.society_code}`,
          logo: (
            <span className="flex size-8 items-center justify-center overflow-hidden rounded-full">
              <img src="/branding/aavin-membadu-logo.png" alt="Aavin Membadu" className="h-full w-full object-contain" />
            </span>
          ),
        }}
        navigation={navigation}
        secondaryNavigation={secondaryNavigation}
        sidebarFooter={
          <div className="flex flex-col gap-2">
            <div className="flex items-baseline justify-between gap-2 text-xs leading-none">
              <span className="font-medium">Lactating Herd</span>
              <span className="tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                {summary.total_in_milk} / {totalAnimals}
              </span>
            </div>
            <div
              role="progressbar"
              aria-label="Lactating animals percentage"
              aria-valuemin={0}
              aria-valuemax={Math.max(1, totalAnimals)}
              aria-valuenow={summary.total_in_milk}
              className="h-1.5 overflow-hidden rounded-full bg-(--obsidian-dashboard-shell-muted)"
            >
              <div
                className="h-full rounded-full bg-[#81bf41] transition-[width] duration-500"
                style={{ width: `${lactatingPct}%` }}
              />
            </div>
            <span className="text-[11px] leading-none text-(--obsidian-dashboard-shell-text-subtle)">
              {lactatingPct}% in milk · {numFmt.format(summary.total_milk_liters)} L total
            </span>
          </div>
        }
        activeItemId={view}
        onActiveItemChange={(id) => {
          setView(id as WorkspaceView);
          setSelectedIds([]);
          if (id === "new-record") setEditingRecord(null);
        }}
        title={viewTitleMap[view]}
        status={user.society_code}
        statusTone="success"
        headerActions={
          <>
            {isRecordsTableView && (
              <DashboardPopover>
                <DashboardPopoverTrigger asChild>
                  <DashboardButton variant="secondary" size="icon" aria-label="Search records" className="relative">
                    <Search aria-hidden />
                    {searchQuery && (
                      <span
                        aria-hidden
                        className="absolute right-[6px] top-[6px] size-1.5 rounded-full bg-(--obsidian-dashboard-shell-accent)"
                      />
                    )}
                  </DashboardButton>
                </DashboardPopoverTrigger>
                <DashboardPopoverContent align="end" className="w-72">
                  <div className="relative">
                    <Search
                      aria-hidden
                      className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)"
                    />
                    <input
                      type="search"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      placeholder="Search name, member #, Sl. no..."
                      aria-label="Search member records"
                      className="h-8 w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                    />
                  </div>
                </DashboardPopoverContent>
              </DashboardPopover>
            )}

            <DashboardButton
              variant="secondary"
              size="icon"
              aria-label="Toggle light or dark mode"
              onClick={() => setIsDark((d) => !d)}
            >
              {isDark ? <Sun aria-hidden /> : <Moon aria-hidden />}
            </DashboardButton>

            <DashboardMenu>
              <DashboardMenuTrigger asChild>
                <DashboardButton
                  variant="secondary"
                  size="sm"
                  aria-label={`Open account menu for ${user.village_name}`}
                  className="gap-1.5 pl-[5px] pr-[8px] font-normal"
                >
                  <span
                    aria-hidden
                    className="flex size-5 items-center justify-center rounded-[5px] bg-[#278ecd] text-[10px] font-semibold text-white"
                  >
                    {initials}
                  </span>
                  <span className="hidden @xl/dashboard-shell:inline">{user.village_name}</span>
                </DashboardButton>
              </DashboardMenuTrigger>
              <DashboardMenuContent align="end" className="min-w-48">
                <DashboardMenuLabel>{user.village_name_tamil} · Madurai</DashboardMenuLabel>
                <DashboardMenuItem onSelect={() => setAccountOpen(true)}>
                  <KeyRound aria-hidden />
                  Village Account &amp; Password
                </DashboardMenuItem>
                <DashboardMenuItem onSelect={() => setView("schema-guide")}>
                  <DuoFile aria-hidden />
                  30-Column Reference
                </DashboardMenuItem>
                <DashboardMenuItem onSelect={() => navigate("/")}>
                  <Globe aria-hidden />
                  Landing Overview
                </DashboardMenuItem>
                <DashboardMenuSeparator />
                <DashboardMenuItem
                  onSelect={handleSignOut}
                  className="text-(--obsidian-dashboard-shell-danger) data-[highlighted]:text-(--obsidian-dashboard-shell-danger)"
                >
                  <LogOut aria-hidden />
                  Sign out ({user.username})
                </DashboardMenuItem>
              </DashboardMenuContent>
            </DashboardMenu>
          </>
        }
        tabs={isRecordsTableView ? RECORDS_TABS : undefined}
        tab={tab}
        onTabChange={setTab}
        filters={
          isRecordsTableView ? (
            <>
              <div className="relative w-full sm:w-52">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)" />
                <input
                  type="search"
                  value={searchQuery}
                  onChange={(e) => setSearchQuery(e.target.value)}
                  placeholder="Filter name, ID, sheet..."
                  className="h-[30px] w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                />
              </div>
              <DashboardFilterMenu
                label="Sort"
                value={sort.key}
                options={SORT_OPTIONS}
                onValueChange={(v) => setSort({ key: v as RecordSortKey, order: v === "milk" || v === "services" ? "desc" : "asc" })}
              />
              <DashboardFilterMenu
                label="Service"
                value={serviceFilter}
                options={serviceOptions}
                onValueChange={setServiceFilter}
              />
              {summary.source_sheets.length > 1 && (
                <DashboardFilterMenu label="Sheet" value={sheetFilter} options={sheetOptions} onValueChange={setSheetFilter} />
              )}
            </>
          ) : undefined
        }
        toolbarActions={
          isRecordsTableView ? (
            <>
              <DashboardButton
                variant={matrixMode ? "muted" : "secondary"}
                size="sm"
                onClick={() => setMatrixMode((m) => !m)}
                title="Switch between Compact view and All 30 Columns Excel Grid"
              >
                {matrixMode ? <LayoutList aria-hidden /> : <Columns3 aria-hidden />}
                <span className="hidden @lg/dashboard-shell:inline">{matrixMode ? "Compact" : "All 30 Cols"}</span>
              </DashboardButton>

              <DashboardMenu>
                <DashboardMenuTrigger asChild>
                  <DashboardButton variant="secondary" size="sm">
                    <Download aria-hidden />
                    Export
                  </DashboardButton>
                </DashboardMenuTrigger>
                <DashboardMenuContent align="end" className="min-w-48">
                  <DashboardMenuLabel>
                    {visibleSelected.length > 0 ? `Selected (${visibleSelected.length})` : `All ${user.village_name} Records`}
                  </DashboardMenuLabel>
                  <DashboardMenuItem
                    onSelect={() =>
                      void downloadExportFile(
                        "xlsx",
                        visibleSelected.length > 0 ? visibleSelected.map((r) => r.id) : undefined,
                      )
                    }
                  >
                    <FileSpreadsheet aria-hidden />
                    Export Excel (.xlsx)
                  </DashboardMenuItem>
                  <DashboardMenuItem
                    onSelect={() =>
                      void downloadExportFile(
                        "csv",
                        visibleSelected.length > 0 ? visibleSelected.map((r) => r.id) : undefined,
                      )
                    }
                  >
                    <Download aria-hidden />
                    Export CSV (.csv)
                  </DashboardMenuItem>
                </DashboardMenuContent>
              </DashboardMenu>

              <DashboardButton variant="primary" size="sm" onClick={openQuickNewModal}>
                <Plus aria-hidden />
                New record
              </DashboardButton>
            </>
          ) : undefined
        }
      >
        {view === "analytics" ? (
          <AnalyticsView
            analytics={analytics}
            loading={loadingAnalytics}
            onFilterByService={(svcKey) => {
              setServiceFilter(svcKey);
              setView("records");
              setTab("all");
            }}
            onInspectRecord={(id) => void inspectRecordById(id)}
            onGoToRecords={() => setView("records")}
          />
        ) : view === "new-record" ? (
          <RecordFormView
            key={`page-new-${summary.next_sl_no}`}
            user={user}
            serviceColumns={schema.service_columns}
            nextSlNo={summary.next_sl_no}
            editingRecord={null}
            onSaved={(saved, addAnother) => {
              showToast(`Saved ${saved.member_name} (#${saved.sl_no})`);
              void refreshRecords();
              if (!addAnother) setView("records");
            }}
            onCancel={() => setView("records")}
          />
        ) : view === "import-excel" ? (
          <ExcelImportView
            user={user}
            onImported={(msg) => {
              showToast(msg);
              void refreshRecords();
            }}
            onBackToRecords={() => setView("records")}
          />
        ) : view === "schema-guide" ? (
          <SchemaGuideView
            coreColumns={schema.core_columns}
            serviceColumns={schema.service_columns}
            villages={schema.villages}
            currentVillageId={user.village_id}
          />
        ) : (
          <div className="@container/table flex min-h-full flex-col">
            {loadingRecords && records.length === 0 ? (
              <div className="flex flex-1 items-center justify-center py-20 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
                Loading {user.village_name} records from MongoDB...
              </div>
            ) : records.length === 0 ? (
              <EmptyState
                title="No matching member records"
                detail={
                  isFiltered || view in VIEW_CATEGORY_MAP
                    ? "Try clearing filters or switching back to All Records."
                    : `No records in ${user.village_name} yet. Create a record or import existing Excel sheets.`
                }
                action={isFiltered || view in VIEW_CATEGORY_MAP ? "Clear filters" : "Import Excel"}
                onAction={() => {
                  if (isFiltered || view in VIEW_CATEGORY_MAP) {
                    resetFilters();
                    setView("records");
                  } else {
                    setView("import-excel");
                  }
                }}
                secondaryAction="Create New Record"
                onSecondaryAction={openQuickNewModal}
              />
            ) : (
              <RecordsTable
                records={records}
                serviceColumns={schema.service_columns}
                matrixMode={matrixMode}
                selectedIds={selectedIds}
                maxMilkInView={maxMilkInView}
                sort={sort}
                onSort={handleSort}
                onToggle={toggleSelected}
                onToggleAll={toggleAllVisible}
                onViewDetail={(rec) => setDetailRecord(rec)}
                onEdit={openEditModal}
                onDelete={(rec) => setPendingDelete({ open: true, items: [rec] })}
              />
            )}

            {/* Bottom Summary Strip matching ObsidianUI gap-px Stat Strip */}
            <dl className="mt-auto grid grid-cols-2 gap-px border-y border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) text-xs leading-none @xl/table:grid-cols-4">
              <StatTile value={String(records.length)} label={records.length === 1 ? "Member in view" : "Members in view"} />
              <StatTile
                value={`${numFmt.format(records.reduce((s, r) => s + r.milk_quantity_liters, 0))} L`}
                label="Milk in view"
              />
              <StatTile
                value={`${records.reduce((s, r) => s + r.milch_animals_in_milk, 0)} / ${records.reduce((s, r) => s + r.milch_animals_dry, 0)}`}
                label="In Milk / Dry"
              />
              <StatTile
                value={String(records.reduce((s, r) => s + r.services_count, 0))}
                label="Services availed"
              />
            </dl>

            {/* Floating selection bar */}
            <div className="pointer-events-none sticky bottom-3 z-20 flex flex-col items-center gap-2 px-3 pt-3">
              <AnimatePresence>
                {visibleSelected.length > 0 && (
                  <FloatingBar key="selection">
                    <span className="px-2 text-xs tabular-nums">
                      <RollingCount value={visibleSelected.length} /> selected
                    </span>
                    <BarDivider />
                    <DashboardButton
                      variant="ghost"
                      size="sm"
                      onClick={() => void downloadExportFile("xlsx", visibleSelected.map((r) => r.id))}
                    >
                      <Download aria-hidden />
                      Export .xlsx
                    </DashboardButton>
                    <DashboardButton
                      variant="ghost"
                      size="sm"
                      className="text-(--obsidian-dashboard-shell-danger) hover:text-(--obsidian-dashboard-shell-danger)"
                      onClick={() => setPendingDelete({ open: true, items: visibleSelected })}
                    >
                      <Trash2 aria-hidden />
                      Delete
                    </DashboardButton>
                    <BarDivider />
                    <DashboardButton variant="ghost" size="icon" aria-label="Clear selection" onClick={() => setSelectedIds([])}>
                      <X aria-hidden />
                    </DashboardButton>
                  </FloatingBar>
                )}
              </AnimatePresence>
            </div>
          </div>
        )}

        {/* Global Floating Toast */}
        <div role="status" className="pointer-events-none fixed bottom-4 left-1/2 z-40 flex -translate-x-1/2 justify-center px-3">
          <AnimatePresence mode="popLayout">
            {toast && (
              <FloatingBar key={toast.id}>
                <span className="px-2.5 py-1 text-xs">{toast.message}</span>
              </FloatingBar>
            )}
          </AnimatePresence>
        </div>

        {/* Record Detail Modal */}
        <RecordDetailPanel
          record={detailRecord}
          open={detailRecord !== null}
          isDark={isDark}
          user={user}
          serviceColumns={schema.service_columns}
          villageAvgMilk={villageAvgMilk}
          onClose={() => setDetailRecord(null)}
          onEdit={openEditModal}
          onDelete={(rec) => setPendingDelete({ open: true, items: [rec] })}
        />

        {/* Create / Edit Modal Dialog */}
        <ShellDialog
          open={formDialogOpen}
          onClose={() => {
            setFormDialogOpen(false);
            setEditingRecord(null);
          }}
          isDark={isDark}
          maxWidth="max-w-5xl"
          title={editingRecord ? `Edit Record · ${editingRecord.member_name}` : `New Record · ${user.village_name}`}
          subtitle="All 30 parameters (Columns 1–30) · Aavin Madurai"
        >
          <RecordFormView
            key={editingRecord ? `edit-${editingRecord.id}` : `modal-new-${summary.next_sl_no}`}
            user={user}
            serviceColumns={schema.service_columns}
            nextSlNo={summary.next_sl_no}
            editingRecord={editingRecord}
            onSaved={(saved, addAnother) => {
              showToast(editingRecord ? `Updated ${saved.member_name}` : `Added ${saved.member_name} (#${saved.sl_no})`);
              void refreshRecords();
              if (!addAnother) {
                setFormDialogOpen(false);
                setEditingRecord(null);
              }
            }}
            onCancel={() => {
              setFormDialogOpen(false);
              setEditingRecord(null);
            }}
          />
        </ShellDialog>

        {/* Village Account & Password Modal */}
        <AccountDialog
          open={accountOpen}
          onClose={() => setAccountOpen(false)}
          isDark={isDark}
          user={user}
          onSuccessMessage={showToast}
        />

        {/* Confirm Delete Dialog */}
        <DashboardConfirmDialog
          open={pendingDelete.open}
          onOpenChange={(open) => setPendingDelete((cur) => ({ ...cur, open }))}
          tone="danger"
          title={
            pendingDelete.items.length === 1
              ? `Delete ${pendingDelete.items[0].member_name}?`
              : `Delete ${pendingDelete.items.length} member records?`
          }
          description={`This permanently removes ${
            pendingDelete.items.length === 1 ? "this record" : "these records"
          } from ${user.village_name}'s MongoDB database.`}
          confirmLabel="Delete"
          onConfirm={() => void confirmDelete()}
        />
      </DashboardShell>
    </div>
  );
}

export default App;
