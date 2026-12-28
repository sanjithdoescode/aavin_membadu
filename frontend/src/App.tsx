import {
  AddCircle,
  AppDots,
  ChartPie,
  Clipboard,
  File as DuoFile,
  FolderUpload,
} from "@duo-icons/react";
import {
  Building2,
  ChevronLeft,
  ChevronRight,
  Columns3,
  Download,
  FileSpreadsheet,
  FileText,
  Globe,
  KeyRound,
  LayoutList,
  LogOut,
  MapPin,
  Moon,
  Plus,
  Search,
  Sparkles,
  Sun,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { AnimatePresence } from "motion/react";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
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
import type { LandingRoute } from "@/components/landing/Navbar";
import { RecordsTable, type RecordSortKey, type RecordSortState } from "@/components/RecordsTable";
import { ErrorBoundary } from "@/components/shared/ErrorBoundary";
import {
  BarDivider,
  EmptyState,
  FloatingBar,
  RollingCount,
  ShellDialog,
  StatTile,
  WorkspacePaneLoader,
} from "@/components/shared/ObsidianPrimitives";

const LandingShell = lazy(() =>
  import("@/components/landing/LandingShell").then((m) => ({ default: m.LandingShell })),
);
const LoginView = lazy(() =>
  import("@/components/LoginView").then((m) => ({ default: m.LoginView })),
);
const AccountDialog = lazy(() =>
  import("@/components/AccountDialog").then((m) => ({ default: m.AccountDialog })),
);
const AnalyticsView = lazy(() =>
  import("@/components/AnalyticsView").then((m) => ({ default: m.AnalyticsView })),
);
const ExcelImportView = lazy(() =>
  import("@/components/ExcelImportView").then((m) => ({ default: m.ExcelImportView })),
);
const OrgHierarchyView = lazy(() =>
  import("@/components/OrgHierarchyView").then((m) => ({ default: m.OrgHierarchyView })),
);
const RecordDetailPanel = lazy(() =>
  import("@/components/RecordDetailPanel").then((m) => ({ default: m.RecordDetailPanel })),
);
const RecordFormView = lazy(() =>
  import("@/components/RecordFormView").then((m) => ({ default: m.RecordFormView })),
);
const SchemaGuideView = lazy(() =>
  import("@/components/SchemaGuideView").then((m) => ({ default: m.SchemaGuideView })),
);
const SchemesManagerView = lazy(() =>
  import("@/components/SchemesManagerView").then((m) => ({ default: m.SchemesManagerView })),
);
const UsersManagerView = lazy(() =>
  import("@/components/UsersManagerView").then((m) => ({ default: m.UsersManagerView })),
);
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
  isAbortError,
  setAuthSession,
} from "@/lib/api";
import { cn } from "@/lib/utils";
import type {
  MemberRecord,
  PaginationMeta,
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
  | "org-hierarchy"
  | "schemes-manager"
  | "users-manager"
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
  { value: "society", label: "Milk Society" },
  { value: "name", label: "Member Name" },
  { value: "member_number", label: "Member No." },
  { value: "milk", label: "Milk Poured" },
  { value: "in_milk", label: "In Milk Animals" },
  { value: "dry", label: "Dry Animals" },
  { value: "services", label: "Services Count" },
  { value: "updated", label: "Recently Updated" },
];

const PAGE_LIMIT_OPTIONS = [
  { value: "10", label: "10 / page" },
  { value: "25", label: "25 / page" },
  { value: "50", label: "50 / page" },
  { value: "100", label: "100 / page" },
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

const EMPTY_SUMMARY: RecordsSummary = {
  total_records: 0,
  total_milk_liters: 0,
  total_in_milk: 0,
  total_dry: 0,
  total_services_availed: 0,
  next_sl_no: 1,
  source_sheets: [],
  societies: [],
};

const EMPTY_PAGINATION: PaginationMeta = {
  page: 1,
  limit: 25,
  total_items: 0,
  total_pages: 1,
  has_prev: false,
  has_next: false,
};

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
  const [villageFilter, setVillageFilter] = useState<string>(() => {
    const u = getStoredUser();
    return u?.role === "admin" ? "all" : u?.village_id ?? "all";
  });
  const [societyFilter, setSocietyFilter] = useState<string>(() => {
    const u = getStoredUser();
    return u?.role === "society_user" && u.society_id ? u.society_id : "all";
  });
  const [serviceFilter, setServiceFilter] = useState<string>("all");
  const [sheetFilter, setSheetFilter] = useState<string>("all");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [debouncedSearch, setDebouncedSearch] = useState<string>("");
  const [page, setPage] = useState<number>(1);
  const [limit, setLimit] = useState<number>(25);
  const [matrixMode, setMatrixMode] = useState<boolean>(false);

  const [records, setRecords] = useState<MemberRecord[]>([]);
  const [summary, setSummary] = useState<RecordsSummary>(EMPTY_SUMMARY);
  const [pagination, setPagination] = useState<PaginationMeta>(EMPTY_PAGINATION);
  const [loadingRecords, setLoadingRecords] = useState<boolean>(false);

  const [analytics, setAnalytics] = useState<VillageAnalytics | null>(null);
  const [loadingAnalytics, setLoadingAnalytics] = useState<boolean>(false);

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [detailRecord, setDetailRecord] = useState<MemberRecord | null>(null);
  const [editingRecord, setEditingRecord] = useState<MemberRecord | null>(null);
  const [formDialogOpen, setFormDialogOpen] = useState<boolean>(false);
  const [formModalSeed, setFormModalSeed] = useState<number>(0);
  const [accountOpen, setAccountOpen] = useState<boolean>(false);

  const [pendingDelete, setPendingDelete] = useState<{ open: boolean; items: MemberRecord[] }>({
    open: false,
    items: [],
  });
  const [toast, setToast] = useState<{ id: number; message: string } | null>(null);

  const isLandingRoute = route === "/" || route === "/about" || route === "/contact";
  const isAdmin = user?.role === "admin";
  const isSocietyUser = user?.role === "society_user";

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

  // Debounce free-text search before triggering server queries
  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedSearch(searchQuery);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [searchQuery]);

  const reloadSchema = useCallback(async () => {
    try {
      const schemaData = await fetchSchema();
      setSchema(schemaData);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to refresh schema");
    }
  }, [showToast]);

  // Bootstrap schema & validate existing token
  useEffect(() => {
    const controller = new AbortController();
    async function boot() {
      try {
        const schemaPromise = fetchSchema(controller.signal);
        const mePromise = getStoredToken()
          ? fetchCurrentUser(controller.signal).catch((err) => {
              if (!isAbortError(err) && !controller.signal.aborted) {
                clearAuthSession();
              }
              return null;
            })
          : Promise.resolve(null);

        const [schemaData, me] = await Promise.all([schemaPromise, mePromise]);
        if (controller.signal.aborted) return;
        setSchema(schemaData);
        if (me) {
          setUser(me);
          setVillageFilter(me.role === "admin" ? "all" : me.village_id);
          setSocietyFilter(me.role === "society_user" && me.society_id ? me.society_id : "all");
        } else if (!getStoredToken()) {
          setUser(null);
        }
      } catch (err) {
        if (!isAbortError(err) && !controller.signal.aborted) {
          console.error("Bootstrap error:", err);
        }
      } finally {
        if (!controller.signal.aborted) {
          setBooting(false);
        }
      }
    }
    void boot();
    return () => {
      controller.abort();
    };
  }, []);

  const isRecordsTableView = view === "records" || view in VIEW_CATEGORY_MAP;
  const activeCategory = VIEW_CATEGORY_MAP[view];

  const activeFilterParams = useMemo(() => {
    const effectiveVillage = isAdmin ? villageFilter : user?.village_id ?? "all";
    const effectiveSociety = isSocietyUser && user?.society_id ? user.society_id : societyFilter;
    return {
      village_id: effectiveVillage,
      society_id: effectiveSociety,
      search: debouncedSearch,
      service: serviceFilter,
      category: activeCategory,
      source_sheet: sheetFilter,
      tab,
    };
  }, [
    activeCategory,
    debouncedSearch,
    isAdmin,
    isSocietyUser,
    serviceFilter,
    sheetFilter,
    societyFilter,
    tab,
    user?.society_id,
    user?.village_id,
    villageFilter,
  ]);

  const recordsAbortRef = useRef<AbortController | null>(null);
  const analyticsAbortRef = useRef<AbortController | null>(null);
  const loadedSummaryScopeRef = useRef<string | null>(null);

  const summaryScopeKey = user
    ? `${user.username}|${user.role}|${user.society_id ?? ""}|${activeFilterParams.village_id}`
    : null;

  const refreshRecords = useCallback(
    async (options?: { forceSummary?: boolean }) => {
      if (!user) return;
      if (options?.forceSummary) {
        loadedSummaryScopeRef.current = null;
      }
      recordsAbortRef.current?.abort();
      const controller = new AbortController();
      recordsAbortRef.current = controller;
      await Promise.resolve();
      if (controller.signal.aborted) return;
      setLoadingRecords(true);
      const includeSummary =
        Boolean(options?.forceSummary) || loadedSummaryScopeRef.current !== summaryScopeKey;
      try {
        const res = await fetchRecords(
          {
            ...activeFilterParams,
            sort: sort.key,
            order: sort.order,
            page,
            limit,
            include_summary: includeSummary,
          },
          controller.signal,
        );
        if (controller.signal.aborted) return;
        setRecords(res.records);
        if (res.summary !== undefined) {
          setSummary(res.summary);
          loadedSummaryScopeRef.current = summaryScopeKey;
        }
        setPagination(res.pagination);
      } catch (err) {
        if (isAbortError(err) || controller.signal.aborted) return;
        showToast(err instanceof Error ? err.message : "Failed to load records");
      } finally {
        if (recordsAbortRef.current === controller) {
          recordsAbortRef.current = null;
          setLoadingRecords(false);
        }
      }
    },
    [activeFilterParams, limit, page, showToast, sort.key, sort.order, summaryScopeKey, user],
  );

  const refreshAnalytics = useCallback(async () => {
    if (!user) return;
    analyticsAbortRef.current?.abort();
    const controller = new AbortController();
    analyticsAbortRef.current = controller;
    await Promise.resolve();
    if (controller.signal.aborted) return;
    setLoadingAnalytics(true);
    try {
      const effectiveVillage = isAdmin ? villageFilter : user.village_id;
      const effectiveSociety = isSocietyUser && user.society_id ? user.society_id : societyFilter;
      const data = await fetchAnalytics(effectiveVillage, effectiveSociety, controller.signal);
      if (controller.signal.aborted) return;
      setAnalytics(data);
    } catch (err) {
      if (isAbortError(err) || controller.signal.aborted) return;
      showToast(err instanceof Error ? err.message : "Failed to load analytics");
    } finally {
      if (analyticsAbortRef.current === controller) {
        setLoadingAnalytics(false);
      }
    }
  }, [isAdmin, isSocietyUser, showToast, societyFilter, user, villageFilter]);

  useEffect(() => {
    if (!user || !isRecordsTableView) return;
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (!cancelled) void refreshRecords();
    });
    return () => {
      cancelled = true;
      recordsAbortRef.current?.abort();
    };
  }, [isRecordsTableView, refreshRecords, user]);

  useEffect(() => {
    if (!user || view !== "analytics") return;
    let cancelled = false;
    void Promise.resolve().then(() => {
      if (!cancelled) void refreshAnalytics();
    });
    return () => {
      cancelled = true;
      analyticsAbortRef.current?.abort();
    };
  }, [refreshAnalytics, user, view]);

  const handleLoginSuccess = (token: string, loggedInUser: VillageUser) => {
    loadedSummaryScopeRef.current = null;
    setAuthSession(token, loggedInUser);
    setUser(loggedInUser);
    setView("records");
    setTab("all");
    setVillageFilter(loggedInUser.role === "admin" ? "all" : loggedInUser.village_id);
    setSocietyFilter(
      loggedInUser.role === "society_user" && loggedInUser.society_id ? loggedInUser.society_id : "all",
    );
    setServiceFilter("all");
    setSheetFilter("all");
    setSearchQuery("");
    setDebouncedSearch("");
    setPage(1);
    setSelectedIds([]);
    if (window.location.pathname !== "/app") {
      window.history.pushState(null, "", "/app");
    }
    setRoute("/app");
    void reloadSchema();
    showToast(`Signed in as ${loggedInUser.username} · ${loggedInUser.village_name}`);
  };

  const handleSignOut = () => {
    loadedSummaryScopeRef.current = null;
    clearAuthSession();
    setUser(null);
    setRecords([]);
    setSummary(EMPTY_SUMMARY);
    setPagination(EMPTY_PAGINATION);
    setAnalytics(null);
    setSelectedIds([]);
    setDetailRecord(null);
    setVillageFilter("all");
    setSocietyFilter("all");
    if (window.location.pathname !== "/login") {
      window.history.pushState(null, "", "/login");
    }
    setRoute("/login");
  };

  const handleSort = (key: RecordSortKey) => {
    setPage(1);
    setSort((prev) =>
      prev.key === key
        ? { key, order: prev.order === "asc" ? "desc" : "asc" }
        : {
            key,
            order: key === "milk" || key === "services" || key === "in_milk" || key === "dry" || key === "updated" ? "desc" : "asc",
          },
    );
  };

  const handleSearchChange = (value: string) => {
    setSearchQuery(value);
    setPage(1);
  };

  const handleSelectVillage = (vid: string) => {
    setVillageFilter(vid);
    if (!isSocietyUser) {
      setSocietyFilter("all");
    }
    setPage(1);
    setSelectedIds([]);
  };

  const handleSelectSociety = (sid: string) => {
    if (isSocietyUser) return;
    setSocietyFilter(sid);
    setPage(1);
    setSelectedIds([]);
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
        await deleteRecord(targets[0].id, targets[0].village_id);
        showToast(`Deleted ${targets[0].member_name}`);
      } else {
        // Group bulk deletions per village collection into a single request
        const byVillage = new Map<string, string[]>();
        for (const t of targets) {
          const list = byVillage.get(t.village_id) ?? [];
          list.push(t.id);
          byVillage.set(t.village_id, list);
        }
        const batches = Array.from(byVillage.entries(), ([village_id, ids]) => ({
          village_id,
          ids,
        }));
        const res = await bulkDeleteRecords(batches);
        showToast(`Deleted ${res.deleted_count} records`);
      }
      setSelectedIds((prev) => prev.filter((id) => !targets.some((t) => t.id === id)));
      await refreshRecords({ forceSummary: true });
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
    setFormModalSeed((s) => s + 1);
    setFormDialogOpen(true);
  };

  const inspectRecordById = async (recordId: string) => {
    const local = records.find((r) => r.id === recordId);
    if (local) {
      setDetailRecord(local);
      return;
    }
    const candidateVillage =
      analytics?.top_producers.find((p) => p.id === recordId)?.village_id ??
      (isAdmin ? (villageFilter !== "all" ? villageFilter : undefined) : user?.village_id);
    try {
      const rec = await fetchRecord(recordId, candidateVillage);
      setDetailRecord(rec);
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to load record details");
    }
  };

  const handleExport = async (format: "csv" | "xlsx" | "pdf", ids?: string[]) => {
    try {
      await downloadExportFile(format, ids, false, ids && ids.length > 0 ? undefined : activeFilterParams);
    } catch (err) {
      showToast(err instanceof Error ? err.message : `Failed to export ${format.toUpperCase()}`);
    }
  };

  const serviceOptions = useMemo(() => {
    const standard = (schema?.service_columns ?? []).map((c) => ({
      value: c.key,
      label: `${c.column_no}. ${c.column_no === 25 ? "Col 25 (Blank)" : c.label}`,
    }));
    const custom = (schema?.custom_schemes ?? [])
      .filter((cs) => cs.active)
      .map((cs, idx) => ({
        value: cs.key,
        label: `${31 + idx}. ${cs.label} (${cs.code})`,
      }));
    return [{ value: "all", label: `All ${standard.length + custom.length} services` }, ...standard, ...custom];
  }, [schema]);

  const sheetOptions = useMemo(
    () => [{ value: "all", label: "All sheets" }, ...summary.source_sheets.map((s) => ({ value: s, label: s }))],
    [summary.source_sheets],
  );

  const villageOptions = useMemo(
    () => [{ value: "all", label: "All 5 Villages" }, ...(schema?.villages ?? []).map((v) => ({ value: v.id, label: v.name }))],
    [schema?.villages],
  );

  const societiesInScope = useMemo(() => {
    if (summary.societies.length > 0) return summary.societies;
    if (!schema) return [];
    const effectiveVillage = isAdmin ? villageFilter : user?.village_id ?? "all";
    return schema.milk_societies
      .filter((s) => effectiveVillage === "all" || s.village_id === effectiveVillage)
      .map((s) => ({
        society_id: s.society_id,
        code: s.code,
        name: s.name,
        tamil_name: s.tamil_name,
        village_id: s.village_id,
        village_name: s.village_name,
        records: s.members_count ?? 0,
        total_milk_liters: s.total_milk_liters ?? 0,
        in_milk: s.in_milk_animals ?? 0,
        dry: s.dry_animals ?? 0,
        services_availed: s.services_availed ?? 0,
      }));
  }, [isAdmin, schema, summary.societies, user?.village_id, villageFilter]);

  const societyOptions = useMemo(
    () => [
      { value: "all", label: "All Milk Societies" },
      ...societiesInScope.map((s) => ({
        value: s.society_id,
        label: `${s.code} · ${s.name}`,
      })),
    ],
    [societiesInScope],
  );

  if (isLandingRoute) {
    return (
      <Suspense fallback={<WorkspacePaneLoader fullScreen label="Loading Aavin Membadu..." />}>
        <LandingShell
          route={route}
          schema={schema}
          user={user}
          onNavigate={(next, villageId) => navigate(next, villageId)}
        />
      </Suspense>
    );
  }

  if (booting) {
    return <WorkspacePaneLoader fullScreen isDark={isDark} label="Loading Aavin Membadu..." />;
  }

  if (!user || !schema || route === "/login") {
    return (
      <Suspense fallback={<WorkspacePaneLoader fullScreen isDark={isDark} label="Loading sign in..." />}>
        <LoginView
          key={selectedVillageForLogin ?? "default"}
          villages={schema?.villages ?? []}
          initialVillageId={selectedVillageForLogin}
          isDark={isDark}
          onToggleDark={() => setIsDark((d) => !d)}
          onBackToHome={() => navigate("/")}
          onSuccess={handleLoginSuccess}
        />
      </Suspense>
    );
  }

  const activeVillageName =
    isAdmin && villageFilter === "all"
      ? "All 5 Madurai Villages"
      : schema.villages.find((v) => v.id === (isAdmin ? villageFilter : user.village_id))?.name ?? user.village_name;

  const activeSocietyObj =
    societyFilter !== "all" ? societiesInScope.find((s) => s.society_id === societyFilter) : undefined;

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
      id: "cooperative",
      title: "Cooperative Masters",
      items: [
        {
          id: "org-hierarchy",
          label: "Org & Milk Societies",
          icon: Building2,
          count: schema.milk_societies.length,
        },
        {
          id: "schemes-manager",
          label: "Dynamic Schemes",
          icon: Sparkles,
          count: schema.custom_schemes.filter((s) => s.active).length,
        },
        ...(isAdmin ? [{ id: "users-manager", label: "Users & RBAC", icon: Users }] : []),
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
    { id: "schema-guide", label: "30+ Column Schema", icon: Clipboard },
  ];

  const viewTitleMap: Record<WorkspaceView, string> = {
    records: activeSocietyObj ? `${activeSocietyObj.name} · Members` : `${activeVillageName} Member Records`,
    analytics: `${activeVillageName} Visualizations`,
    "new-record": `New Member Record · ${activeVillageName}`,
    "import-excel": `Consolidate Excel Sheets · ${activeVillageName}`,
    "org-hierarchy": "Cooperative Hierarchy & Milk Societies",
    "schemes-manager": "Standard & Dynamic Welfare Schemes",
    "users-manager": "Users, Roles & Access Control",
    "cat-loans": "Loans & Financial Services",
    "cat-feed": "Feed & Fodder Services",
    "cat-vet": "Veterinary & Breeding",
    "cat-equipment": "Infrastructure & Equipment",
    "cat-insurance": "Insurance & Welfare",
    "schema-guide": "Cooperative Schema & Societies",
  };

  const totalAnimals = summary.total_in_milk + summary.total_dry;
  const lactatingPct = totalAnimals > 0 ? Math.round((summary.total_in_milk / totalAnimals) * 100) : 0;
  const villageAvgMilk = summary.total_records > 0 ? summary.total_milk_liters / summary.total_records : 0;
  const maxMilkInView = Math.max(1, ...records.map((r) => r.milk_quantity_liters));
  const isFiltered =
    tab !== "all" ||
    serviceFilter !== "all" ||
    sheetFilter !== "all" ||
    (!isSocietyUser && societyFilter !== "all") ||
    (isAdmin && villageFilter !== "all") ||
    searchQuery.trim() !== "";
  const initials = (isAdmin ? "AD" : user.village_name.slice(0, 2)).toUpperCase();

  const roleBadgeLabel =
    user.role === "admin"
      ? "Union Admin"
      : user.role === "society_user"
        ? `Society · ${user.society_name ?? user.society_code}`
        : user.society_code;

  const resetFilters = () => {
    setTab("all");
    setServiceFilter("all");
    setSheetFilter("all");
    if (!isSocietyUser) setSocietyFilter("all");
    if (isAdmin) setVillageFilter("all");
    setSearchQuery("");
    setDebouncedSearch("");
    setPage(1);
  };

  const startIndex = pagination.total_items === 0 ? 0 : (pagination.page - 1) * pagination.limit + 1;
  const endIndex = Math.min(pagination.total_items, (pagination.page - 1) * pagination.limit + records.length);

  return (
    <div className={cn("h-dvh w-full", isDark && "dark")}>
      <DashboardShell
        brand={{
          name: "Aavin Membadu",
          description: isAdmin ? "Madurai District Union" : `${user.village_name} · ${user.society_code}`,
          logo: (
            <span className="flex size-8 items-center justify-center overflow-hidden rounded-full">
              <img
                src="/branding/aavin-membadu-logo-ui.webp"
                alt="Aavin Membadu"
                width={32}
                height={32}
                decoding="async"
                className="h-full w-full object-contain"
              />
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
          setPage(1);
          if (id === "new-record") setEditingRecord(null);
        }}
        title={viewTitleMap[view]}
        status={roleBadgeLabel}
        statusTone={isAdmin ? "warning" : "success"}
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
                      onChange={(e) => handleSearchChange(e.target.value)}
                      placeholder="Search name, member #, society, Sl..."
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
                  aria-label={`Open account menu for ${user.username}`}
                  className="gap-1.5 pl-[5px] pr-[8px] font-normal"
                >
                  <span
                    aria-hidden
                    className="flex size-5 items-center justify-center rounded-[5px] bg-[#278ecd] text-[10px] font-semibold text-white"
                  >
                    {initials}
                  </span>
                  <span className="hidden @xl/dashboard-shell:inline">{isAdmin ? "Union Admin" : user.village_name}</span>
                </DashboardButton>
              </DashboardMenuTrigger>
              <DashboardMenuContent align="end" className="min-w-52">
                <DashboardMenuLabel>
                  {user.village_name_tamil} · {user.role.replace("_", " ")}
                </DashboardMenuLabel>
                <DashboardMenuItem onSelect={() => setAccountOpen(true)}>
                  <KeyRound aria-hidden />
                  Account &amp; Password
                </DashboardMenuItem>
                <DashboardMenuItem onSelect={() => setView("org-hierarchy")}>
                  <Building2 aria-hidden />
                  Org &amp; Milk Societies
                </DashboardMenuItem>
                <DashboardMenuItem onSelect={() => setView("schemes-manager")}>
                  <Sparkles aria-hidden />
                  Dynamic Schemes
                </DashboardMenuItem>
                {isAdmin && (
                  <DashboardMenuItem onSelect={() => setView("users-manager")}>
                    <Users aria-hidden />
                    Users &amp; RBAC
                  </DashboardMenuItem>
                )}
                <DashboardMenuItem onSelect={() => setView("schema-guide")}>
                  <DuoFile aria-hidden />
                  30+ Column Reference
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
        onTabChange={(next) => {
          setTab(next);
          setPage(1);
        }}
        filters={
          isRecordsTableView ? (
            <>
              <div className="relative w-full sm:w-48">
                <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-(--obsidian-dashboard-shell-text-subtle)" />
                <input
                  type="search"
                  value={searchQuery}
                  onChange={(e) => handleSearchChange(e.target.value)}
                  placeholder="Filter name, ID, society..."
                  className="h-[30px] w-full rounded-md bg-(--obsidian-dashboard-shell-control) pl-8 pr-2.5 text-xs text-(--obsidian-dashboard-shell-foreground) shadow-(--obsidian-dashboard-shell-control-shadow) outline-none placeholder:text-(--obsidian-dashboard-shell-text-subtle) focus-visible:ring-2 focus-visible:ring-(--obsidian-dashboard-shell-ring)"
                />
              </div>
              {isAdmin && (
                <DashboardFilterMenu
                  label="Village"
                  value={villageFilter}
                  options={villageOptions}
                  onValueChange={handleSelectVillage}
                />
              )}
              {!isSocietyUser && societiesInScope.length > 0 && (
                <DashboardFilterMenu
                  label="Society"
                  value={societyFilter}
                  options={societyOptions}
                  onValueChange={handleSelectSociety}
                />
              )}
              <DashboardFilterMenu
                label="Sort"
                value={sort.key}
                options={SORT_OPTIONS}
                onValueChange={(v) => {
                  setPage(1);
                  setSort({
                    key: v as RecordSortKey,
                    order: v === "milk" || v === "services" || v === "in_milk" || v === "dry" || v === "updated" ? "desc" : "asc",
                  });
                }}
              />
              <DashboardFilterMenu
                label="Service"
                value={serviceFilter}
                options={serviceOptions}
                onValueChange={(v) => {
                  setServiceFilter(v);
                  setPage(1);
                }}
              />
              {summary.source_sheets.length > 1 && (
                <DashboardFilterMenu
                  label="Sheet"
                  value={sheetFilter}
                  options={sheetOptions}
                  onValueChange={(v) => {
                    setSheetFilter(v);
                    setPage(1);
                  }}
                />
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
                title="Switch between Compact view and All 30+ Columns Matrix"
              >
                {matrixMode ? <LayoutList aria-hidden /> : <Columns3 aria-hidden />}
                <span className="hidden @lg/dashboard-shell:inline">
                  {matrixMode ? "Compact" : `All ${30 + schema.custom_schemes.filter((s) => s.active).length} Cols`}
                </span>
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
                    {visibleSelected.length > 0
                      ? `Selected (${visibleSelected.length})`
                      : `Filtered (${summary.total_records} records)`}
                  </DashboardMenuLabel>
                  <DashboardMenuItem
                    onSelect={() =>
                      void handleExport("xlsx", visibleSelected.length > 0 ? visibleSelected.map((r) => r.id) : undefined)
                    }
                  >
                    <FileSpreadsheet aria-hidden />
                    Export Excel (.xlsx)
                  </DashboardMenuItem>
                  <DashboardMenuItem
                    onSelect={() =>
                      void handleExport("csv", visibleSelected.length > 0 ? visibleSelected.map((r) => r.id) : undefined)
                    }
                  >
                    <Download aria-hidden />
                    Export CSV (.csv)
                  </DashboardMenuItem>
                  <DashboardMenuItem
                    onSelect={() =>
                      void handleExport("pdf", visibleSelected.length > 0 ? visibleSelected.map((r) => r.id) : undefined)
                    }
                  >
                    <FileText aria-hidden />
                    Export PDF Report (.pdf)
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
        <ErrorBoundary key={view} scopeLabel="Workspace" onResetView={() => setView("records")}>
        <Suspense fallback={<WorkspacePaneLoader isDark={isDark} />}>
        {view === "analytics" ? (
          <AnalyticsView
            analytics={analytics}
            loading={loadingAnalytics}
            onFilterByService={(svcKey) => {
              setServiceFilter(svcKey);
              setView("records");
              setTab("all");
              setPage(1);
            }}
            onSelectSociety={(vid, sid) => {
              if (isAdmin) setVillageFilter(vid);
              if (!isSocietyUser) setSocietyFilter(sid);
              setView("records");
              setPage(1);
            }}
            onInspectRecord={(id) => void inspectRecordById(id)}
            onGoToRecords={() => setView("records")}
          />
        ) : view === "new-record" ? (
          <RecordFormView
            key="page-new-record"
            user={user}
            villages={schema.villages}
            milkSocieties={schema.milk_societies}
            serviceColumns={schema.service_columns}
            customSchemes={schema.custom_schemes}
            defaultVillageId={isAdmin ? villageFilter : user.village_id}
            defaultSocietyId={societyFilter}
            nextSlNo={summary.next_sl_no}
            editingRecord={null}
            onSaved={(saved, addAnother) => {
              showToast(`Saved ${saved.member_name} (#${saved.sl_no})`);
              if (addAnother) {
                void refreshRecords({ forceSummary: true });
              } else {
                loadedSummaryScopeRef.current = null;
                setView("records");
              }
            }}
            onCancel={() => setView("records")}
          />
        ) : view === "import-excel" ? (
          <ExcelImportView
            user={user}
            villages={schema.villages}
            milkSocieties={schema.milk_societies}
            customSchemes={schema.custom_schemes}
            defaultVillageId={isAdmin ? villageFilter : user.village_id}
            defaultSocietyId={societyFilter}
            onImported={(msg) => {
              showToast(msg);
              void refreshRecords({ forceSummary: true });
            }}
            onBackToRecords={() => setView("records")}
          />
        ) : view === "org-hierarchy" ? (
          <OrgHierarchyView
            user={user}
            onSelectSocietyRecords={(vid, sid) => {
              if (isAdmin) setVillageFilter(vid);
              if (!isSocietyUser) setSocietyFilter(sid);
              setPage(1);
              setView("records");
            }}
            onOrgChanged={() => {
              void reloadSchema();
              void refreshRecords({ forceSummary: true });
            }}
            onToast={showToast}
          />
        ) : view === "schemes-manager" ? (
          <SchemesManagerView
            user={user}
            onSchemesChanged={() => {
              void reloadSchema();
              void refreshRecords({ forceSummary: true });
            }}
            onToast={showToast}
          />
        ) : view === "users-manager" ? (
          <UsersManagerView
            currentUser={user}
            villages={schema.villages}
            societies={schema.milk_societies}
            onToast={showToast}
          />
        ) : view === "schema-guide" ? (
          <SchemaGuideView
            coreColumns={schema.core_columns}
            serviceColumns={schema.service_columns}
            customSchemes={schema.custom_schemes}
            villages={schema.villages}
            milkSocieties={schema.milk_societies}
            currentVillageId={isAdmin && villageFilter !== "all" ? villageFilter : user.village_id}
          />
        ) : (
          <div className="@container/table flex min-h-full flex-col">
            {/* Cooperative Organization & Milk Societies Navigator */}
            <div className="border-b border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-muted)/25 px-3 py-2.5 sm:px-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-(--obsidian-dashboard-shell-text-subtle)">
                  <MapPin className="size-3.5 text-[#278ecd]" />
                  <span className="font-medium text-(--obsidian-dashboard-shell-foreground)">
                    Madurai District ({schema.districts[0]?.code ?? "MDU"})
                  </span>
                  <span>→</span>
                  <span>Union ({schema.unions[0]?.code ?? "MDMPU"})</span>
                  <span>→</span>
                  <span>{activeVillageName}</span>
                  {activeSocietyObj && (
                    <>
                      <span>→</span>
                      <span className="font-medium text-[#278ecd]">
                        {activeSocietyObj.code} · {activeSocietyObj.name}
                      </span>
                    </>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  {societyFilter === "all" && sort.key === "sl_no" && societiesInScope.length > 1 && (
                    <span className="rounded bg-[#278ecd]/10 px-1.5 py-0.5 text-[10px] font-medium text-[#278ecd]">
                      Grouped by Milk Society
                    </span>
                  )}
                  {!isSocietyUser && (
                    <DashboardButton variant="ghost" size="sm" onClick={() => setView("org-hierarchy")}>
                      <Building2 aria-hidden />
                      Manage Societies
                    </DashboardButton>
                  )}
                </div>
              </div>

              {isAdmin && schema.villages.length > 0 && (
                <div className="mt-2 flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => handleSelectVillage("all")}
                    className={cn(
                      "rounded-md border px-2 py-1 text-[11px] font-medium transition-colors",
                      villageFilter === "all"
                        ? "border-[#278ecd] bg-[#278ecd] text-white"
                        : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) hover:bg-(--obsidian-dashboard-shell-muted)",
                    )}
                  >
                    All 5 Villages
                  </button>
                  {schema.villages.map((v) => (
                    <button
                      key={v.id}
                      type="button"
                      onClick={() => handleSelectVillage(v.id)}
                      className={cn(
                        "rounded-md border px-2 py-1 text-[11px] font-medium transition-colors",
                        villageFilter === v.id
                          ? "border-[#278ecd] bg-[#278ecd] text-white"
                          : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) hover:bg-(--obsidian-dashboard-shell-muted)",
                      )}
                    >
                      {v.name} ({v.society_code})
                    </button>
                  ))}
                </div>
              )}

              {societiesInScope.length > 0 && (
                <div className="mt-2 flex items-center gap-2 overflow-x-auto pb-1">
                  {!isSocietyUser && (
                    <button
                      type="button"
                      onClick={() => handleSelectSociety("all")}
                      className={cn(
                        "flex shrink-0 flex-col items-start rounded-lg border px-2.5 py-1.5 text-left transition-colors",
                        societyFilter === "all"
                          ? "border-[#278ecd] bg-[#278ecd]/10 text-(--obsidian-dashboard-shell-foreground)"
                          : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) hover:bg-(--obsidian-dashboard-shell-muted)/50",
                      )}
                    >
                      <span className="text-[10px] font-semibold uppercase tracking-wider text-[#278ecd]">
                        All Societies ({societiesInScope.length})
                      </span>
                      <span className="text-[11px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                        {summary.total_records} members · {numFmt.format(summary.total_milk_liters)} L
                      </span>
                    </button>
                  )}

                  {societiesInScope.map((soc) => {
                    const selected = societyFilter === soc.society_id;
                    return (
                      <button
                        key={soc.society_id}
                        type="button"
                        disabled={isSocietyUser}
                        onClick={() => handleSelectSociety(soc.society_id)}
                        className={cn(
                          "flex shrink-0 flex-col items-start rounded-lg border px-2.5 py-1.5 text-left transition-colors",
                          selected
                            ? "border-[#81bf41] bg-[#81bf41]/12 text-(--obsidian-dashboard-shell-foreground)"
                            : "border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) hover:bg-(--obsidian-dashboard-shell-muted)/50",
                          isSocietyUser && "cursor-default",
                        )}
                      >
                        <div className="flex items-center gap-1.5">
                          <span className="font-mono text-[10px] font-semibold text-[#278ecd]">{soc.code}</span>
                          <span className="max-w-[175px] truncate text-[11px] font-medium">{soc.name}</span>
                        </div>
                        <span className="mt-0.5 text-[10px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                          {soc.records} members · {numFmt.format(soc.total_milk_liters)} L
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            {loadingRecords && records.length === 0 ? (
              <div className="flex flex-1 items-center justify-center py-20 text-xs text-(--obsidian-dashboard-shell-text-subtle)">
                Loading {activeVillageName} records from MongoDB...
              </div>
            ) : records.length === 0 ? (
              <EmptyState
                title="No matching member records"
                detail={
                  isFiltered || view in VIEW_CATEGORY_MAP
                    ? "Try clearing filters or switching back to All Records."
                    : `No records in ${activeVillageName} yet. Create a record or import existing Excel sheets.`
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
                customSchemes={schema.custom_schemes}
                groupBySociety={societyFilter === "all" && sort.key === "sl_no"}
                matrixMode={matrixMode}
                selectedIds={selectedIds}
                maxMilkInView={maxMilkInView}
                sort={sort}
                onSort={handleSort}
                onSelectSociety={isSocietyUser ? undefined : handleSelectSociety}
                onToggle={toggleSelected}
                onToggleAll={toggleAllVisible}
                onViewDetail={(rec) => setDetailRecord(rec)}
                onEdit={openEditModal}
                onDelete={(rec) => setPendingDelete({ open: true, items: [rec] })}
              />
            )}

            {/* Server-side Pagination Controls */}
            {pagination.total_items > 0 && (
              <div className="flex flex-wrap items-center justify-between gap-3 border-t border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-background) px-3 py-2.5 text-xs sm:px-4">
                <div className="flex items-center gap-2 text-(--obsidian-dashboard-shell-text-subtle)">
                  <span className="tabular-nums">
                    Showing <strong className="font-medium text-(--obsidian-dashboard-shell-foreground)">{startIndex}</strong>–
                    <strong className="font-medium text-(--obsidian-dashboard-shell-foreground)">{endIndex}</strong> of{" "}
                    <strong className="font-medium text-(--obsidian-dashboard-shell-foreground)">{pagination.total_items}</strong>{" "}
                    records
                  </span>
                  {loadingRecords && <span className="text-[11px] opacity-70">Refreshing...</span>}
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <DashboardFilterMenu
                    label="Rows"
                    value={String(limit)}
                    options={PAGE_LIMIT_OPTIONS}
                    onValueChange={(val) => {
                      const nextLimit = Number.parseInt(val, 10) || 25;
                      setLimit(nextLimit);
                      setPage(1);
                    }}
                  />

                  <div className="flex items-center gap-1">
                    <DashboardButton
                      variant="secondary"
                      size="sm"
                      disabled={!pagination.has_prev}
                      onClick={() => setPage((p) => Math.max(1, p - 1))}
                      aria-label="Previous page"
                    >
                      <ChevronLeft aria-hidden />
                      Prev
                    </DashboardButton>

                    <span className="px-2 text-[11px] tabular-nums text-(--obsidian-dashboard-shell-text-subtle)">
                      Page {pagination.page} of {pagination.total_pages}
                    </span>

                    <DashboardButton
                      variant="secondary"
                      size="sm"
                      disabled={!pagination.has_next}
                      onClick={() => setPage((p) => p + 1)}
                      aria-label="Next page"
                    >
                      Next
                      <ChevronRight aria-hidden />
                    </DashboardButton>
                  </div>
                </div>
              </div>
            )}

            {/* Bottom Summary Strip matching ObsidianUI gap-px Stat Strip */}
            <dl className="mt-auto grid grid-cols-2 gap-px border-y border-(--obsidian-dashboard-shell-border) bg-(--obsidian-dashboard-shell-border) text-xs leading-none @xl/table:grid-cols-4">
              <StatTile
                value={String(summary.total_records)}
                label={summary.total_records === 1 ? "Member in scope" : "Members in scope"}
              />
              <StatTile value={`${numFmt.format(summary.total_milk_liters)} L`} label="Total milk poured" />
              <StatTile value={`${summary.total_in_milk} / ${summary.total_dry}`} label="In Milk / Dry" />
              <StatTile value={String(summary.total_services_availed)} label="Total services availed" />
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
                      onClick={() => void handleExport("xlsx", visibleSelected.map((r) => r.id))}
                    >
                      <FileSpreadsheet aria-hidden />
                      .xlsx
                    </DashboardButton>
                    <DashboardButton
                      variant="ghost"
                      size="sm"
                      onClick={() => void handleExport("pdf", visibleSelected.map((r) => r.id))}
                    >
                      <FileText aria-hidden />
                      .pdf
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
        </Suspense>
        </ErrorBoundary>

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
        <Suspense fallback={null}>
          {detailRecord !== null && (
            <RecordDetailPanel
              record={detailRecord}
              open={detailRecord !== null}
              isDark={isDark}
              serviceColumns={schema.service_columns}
              customSchemes={schema.custom_schemes}
              villageAvgMilk={villageAvgMilk}
              onClose={() => setDetailRecord(null)}
              onEdit={openEditModal}
              onDelete={(rec) => setPendingDelete({ open: true, items: [rec] })}
            />
          )}
        </Suspense>

        {/* Create / Edit Modal Dialog */}
        <ShellDialog
          open={formDialogOpen}
          onClose={() => {
            setFormDialogOpen(false);
            setEditingRecord(null);
          }}
          isDark={isDark}
          maxWidth="max-w-5xl"
          title={editingRecord ? `Edit Record · ${editingRecord.member_name}` : `New Record · ${activeVillageName}`}
          subtitle="All 30 parameters + dynamic schemes · Aavin Madurai"
        >
          <Suspense fallback={<WorkspacePaneLoader isDark={isDark} label="Loading form..." />}>
            <RecordFormView
              key={editingRecord ? `edit-${editingRecord.id}` : `modal-new-${formModalSeed}`}
              user={user}
              villages={schema.villages}
              milkSocieties={schema.milk_societies}
              serviceColumns={schema.service_columns}
              customSchemes={schema.custom_schemes}
              defaultVillageId={isAdmin ? villageFilter : user.village_id}
              defaultSocietyId={societyFilter}
              nextSlNo={summary.next_sl_no}
              editingRecord={editingRecord}
              onSaved={(saved, addAnother) => {
                showToast(editingRecord ? `Updated ${saved.member_name}` : `Added ${saved.member_name} (#${saved.sl_no})`);
                void refreshRecords({ forceSummary: true });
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
          </Suspense>
        </ShellDialog>

        {/* Account & Password Modal */}
        <Suspense fallback={null}>
          {accountOpen && (
            <AccountDialog
              open={accountOpen}
              onClose={() => setAccountOpen(false)}
              isDark={isDark}
              user={user}
              onSuccessMessage={showToast}
            />
          )}
        </Suspense>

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
          } from MongoDB.`}
          confirmLabel="Delete"
          onConfirm={() => void confirmDelete()}
        />
      </DashboardShell>
    </div>
  );
}

export default App;
