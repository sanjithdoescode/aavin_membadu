import type {
  ColumnMeta,
  CustomScheme,
  ImportCommitResponse,
  ImportPreviewResponse,
  MemberRecord,
  MilkSocietyInfo,
  OrgHierarchyResponse,
  RecordsListResponse,
  SchemaResponse,
  UpsertMemberPayload,
  UserRole,
  VillageAnalytics,
  VillageUser,
} from "@/types/membadu";

const TOKEN_STORAGE_KEY = "aavin_membadu_token";
const USER_STORAGE_KEY = "aavin_membadu_user";

export function isAbortError(err: unknown): boolean {
  return (
    (err instanceof DOMException && err.name === "AbortError") ||
    (err instanceof Error && err.name === "AbortError")
  );
}

export class ApiError extends Error {
  status: number;

  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

export function getStoredToken(): string | null {
  return localStorage.getItem(TOKEN_STORAGE_KEY);
}

export function getStoredUser(): VillageUser | null {
  const raw = localStorage.getItem(USER_STORAGE_KEY);
  if (!raw) return null;
  try {
    return JSON.parse(raw) as VillageUser;
  } catch {
    return null;
  }
}

export function setAuthSession(token: string, user: VillageUser) {
  localStorage.setItem(TOKEN_STORAGE_KEY, token);
  localStorage.setItem(USER_STORAGE_KEY, JSON.stringify(user));
}

export function clearAuthSession() {
  localStorage.removeItem(TOKEN_STORAGE_KEY);
  localStorage.removeItem(USER_STORAGE_KEY);
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const token = getStoredToken();
  const headers = new Headers(init.headers);
  if (token) {
    headers.set("Authorization", `Bearer ${token}`);
  }
  if (!(init.body instanceof FormData) && !headers.has("Content-Type") && init.body !== undefined) {
    headers.set("Content-Type", "application/json");
  }

  const res = await fetch(path, { ...init, headers });
  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    try {
      const data = (await res.json()) as { error?: string };
      if (data?.error) message = data.error;
    } catch {
      // ignore non-json body
    }
    if (res.status === 401) {
      clearAuthSession();
    }
    throw new ApiError(message, res.status);
  }
  return (await res.json()) as T;
}

export async function fetchSchema(signal?: AbortSignal): Promise<SchemaResponse> {
  return request<SchemaResponse>("/api/schema", signal ? { signal } : undefined);
}

export async function loginVillage(username: string, password: string): Promise<{ token: string; user: VillageUser }> {
  return request<{ token: string; user: VillageUser }>("/api/auth/login", {
    method: "POST",
    body: JSON.stringify({ username, password }),
  });
}

export async function fetchCurrentUser(signal?: AbortSignal): Promise<VillageUser> {
  return request<VillageUser>("/api/auth/me", signal ? { signal } : undefined);
}

export async function changePassword(
  current_password: string,
  new_password: string,
): Promise<{ message: string; token: string }> {
  const res = await request<{ message: string; token: string }>("/api/auth/change-password", {
    method: "POST",
    body: JSON.stringify({ current_password, new_password }),
  });
  if (res.token) {
    const curUser = getStoredUser();
    if (curUser) {
      setAuthSession(res.token, curUser);
    } else {
      localStorage.setItem(TOKEN_STORAGE_KEY, res.token);
    }
  }
  return res;
}

export type RecordFilters = {
  village_id?: string;
  society_id?: string;
  search?: string;
  service?: string;
  category?: string;
  source_sheet?: string;
  tab?: string;
  sort?: string;
  order?: "asc" | "desc";
  page?: number;
  limit?: number;
  include_summary?: boolean;
};

export async function fetchRecords(filters: RecordFilters = {}, signal?: AbortSignal): Promise<RecordsListResponse> {
  const params = new URLSearchParams();
  if (filters.village_id && filters.village_id !== "all") params.set("village_id", filters.village_id);
  if (filters.society_id && filters.society_id !== "all") params.set("society_id", filters.society_id);
  if (filters.search?.trim()) params.set("search", filters.search.trim());
  if (filters.service && filters.service !== "all") params.set("service", filters.service);
  if (filters.category && filters.category !== "all") params.set("category", filters.category);
  if (filters.source_sheet && filters.source_sheet !== "all") params.set("source_sheet", filters.source_sheet);
  if (filters.tab && filters.tab !== "all") params.set("tab", filters.tab);
  if (filters.sort) params.set("sort", filters.sort);
  if (filters.order) params.set("order", filters.order);
  if (filters.page) params.set("page", String(filters.page));
  if (filters.limit) params.set("limit", String(filters.limit));
  if (filters.include_summary !== undefined) params.set("include_summary", String(filters.include_summary));
  const qs = params.toString();
  return request<RecordsListResponse>(`/api/records${qs ? `?${qs}` : ""}`, signal ? { signal } : undefined);
}

export async function fetchRecord(id: string, villageId?: string): Promise<MemberRecord> {
  const qs = villageId && villageId !== "all" ? `?village_id=${encodeURIComponent(villageId)}` : "";
  return request<MemberRecord>(`/api/records/${encodeURIComponent(id)}${qs}`);
}

export async function createRecord(payload: UpsertMemberPayload): Promise<MemberRecord> {
  return request<MemberRecord>("/api/records", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function updateRecord(id: string, payload: UpsertMemberPayload): Promise<MemberRecord> {
  return request<MemberRecord>(`/api/records/${encodeURIComponent(id)}`, {
    method: "PUT",
    body: JSON.stringify(payload),
  });
}

export async function deleteRecord(id: string, villageId?: string): Promise<{ deleted: boolean }> {
  const qs = villageId && villageId !== "all" ? `?village_id=${encodeURIComponent(villageId)}` : "";
  return request<{ deleted: boolean }>(`/api/records/${encodeURIComponent(id)}${qs}`, {
    method: "DELETE",
  });
}

export interface BulkDeleteBatch {
  village_id: string;
  ids: string[];
}

export async function bulkDeleteRecords(batches: BulkDeleteBatch[]): Promise<{ deleted_count: number }>;
export async function bulkDeleteRecords(ids: string[], village_id?: string): Promise<{ deleted_count: number }>;
export async function bulkDeleteRecords(
  batchesOrIds: BulkDeleteBatch[] | string[],
  village_id?: string,
): Promise<{ deleted_count: number }> {
  const payload =
    batchesOrIds.length > 0 && typeof batchesOrIds[0] !== "string"
      ? { batches: batchesOrIds as BulkDeleteBatch[] }
      : { ids: batchesOrIds as string[], village_id };
  return request<{ deleted_count: number }>("/api/records/bulk-delete", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function fetchAnalytics(
  villageId?: string,
  societyId?: string,
  signal?: AbortSignal,
): Promise<VillageAnalytics> {
  const params = new URLSearchParams();
  if (villageId && villageId !== "all") params.set("village_id", villageId);
  if (societyId && societyId !== "all") params.set("society_id", societyId);
  const qs = params.toString();
  return request<VillageAnalytics>(`/api/analytics${qs ? `?${qs}` : ""}`, signal ? { signal } : undefined);
}

export async function previewSpreadsheetImport(
  file: File,
  villageId?: string,
  societyId?: string,
): Promise<ImportPreviewResponse> {
  const form = new FormData();
  form.append("file", file);
  const params = new URLSearchParams();
  if (villageId && villageId !== "all") params.set("village_id", villageId);
  if (societyId && societyId !== "all") params.set("society_id", societyId);
  const qs = params.toString();
  return request<ImportPreviewResponse>(`/api/records/import/preview${qs ? `?${qs}` : ""}`, {
    method: "POST",
    body: form,
  });
}

export async function commitSpreadsheetImport(
  file: File,
  mode: "upsert" | "skip_existing",
  village_id?: string,
  default_society_id?: string,
): Promise<ImportCommitResponse> {
  const form = new FormData();
  form.append("file", file);
  form.append("mode", mode);
  if (village_id && village_id !== "all") form.append("village_id", village_id);
  if (default_society_id && default_society_id !== "all") {
    form.append("default_society_id", default_society_id);
  }
  return request<ImportCommitResponse>("/api/records/import/commit", {
    method: "POST",
    body: form,
  });
}

export async function downloadExportFile(
  format: "csv" | "xlsx" | "pdf",
  ids?: string[],
  template = false,
  filters?: Omit<RecordFilters, "page" | "limit" | "sort" | "order">,
) {
  const token = getStoredToken();
  const params = new URLSearchParams();
  if (ids && ids.length > 0) params.set("ids", ids.join(","));
  if (template) params.set("template", "true");
  if (filters?.village_id && filters.village_id !== "all") params.set("village_id", filters.village_id);
  if (filters?.society_id && filters.society_id !== "all") params.set("society_id", filters.society_id);
  if (filters?.search?.trim()) params.set("search", filters.search.trim());
  if (filters?.service && filters.service !== "all") params.set("service", filters.service);
  if (filters?.category && filters.category !== "all") params.set("category", filters.category);
  if (filters?.source_sheet && filters.source_sheet !== "all") params.set("source_sheet", filters.source_sheet);
  if (filters?.tab && filters.tab !== "all") params.set("tab", filters.tab);

  const qs = params.toString();
  const res = await fetch(`/api/records/export/${format}${qs ? `?${qs}` : ""}`, {
    headers: token ? { Authorization: `Bearer ${token}` } : {},
  });
  if (!res.ok) {
    throw new ApiError(`Export failed (${res.status})`, res.status);
  }
  const blob = await res.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  const cd = res.headers.get("content-disposition");
  const match = cd?.match(/filename="([^"]+)"/);
  a.download = match?.[1] ?? `aavin-membadu.${format}`;
  a.click();
  URL.revokeObjectURL(url);
}

// --- Organization Hierarchy & Milk Societies ---

export async function fetchOrgHierarchy(): Promise<OrgHierarchyResponse> {
  return request<OrgHierarchyResponse>("/api/org/hierarchy");
}

export async function createDistrict(payload: { code: string; name: string; tamil_name: string }) {
  return request("/api/org/districts", { method: "POST", body: JSON.stringify(payload) });
}

export async function deleteDistrict(code: string) {
  return request(`/api/org/districts/${encodeURIComponent(code)}`, { method: "DELETE" });
}

export async function createUnion(payload: { code: string; name: string; district_codes: string[] }) {
  return request("/api/org/unions", { method: "POST", body: JSON.stringify(payload) });
}

export async function deleteUnion(code: string) {
  return request(`/api/org/unions/${encodeURIComponent(code)}`, { method: "DELETE" });
}

export async function createBmc(payload: {
  code: string;
  name: string;
  district_code: string;
  union_code: string;
}) {
  return request("/api/org/bmcs", { method: "POST", body: JSON.stringify(payload) });
}

export async function deleteBmc(code: string) {
  return request(`/api/org/bmcs/${encodeURIComponent(code)}`, { method: "DELETE" });
}

export async function createVillage(payload: {
  id?: string;
  name: string;
  tamil_name: string;
  society_code: string;
  district_code: string;
  union_code: string;
  bmc_code: string;
}) {
  return request("/api/org/villages", { method: "POST", body: JSON.stringify(payload) });
}

export async function fetchSocieties(villageId?: string): Promise<MilkSocietyInfo[]> {
  const qs = villageId && villageId !== "all" ? `?village_id=${encodeURIComponent(villageId)}` : "";
  return request<MilkSocietyInfo[]>(`/api/org/societies${qs}`);
}

export async function createSociety(payload: {
  village_id?: string;
  code: string;
  name: string;
  tamil_name: string;
}): Promise<MilkSocietyInfo> {
  return request<MilkSocietyInfo>("/api/org/societies", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function deleteSociety(societyId: string) {
  return request(`/api/org/societies/${encodeURIComponent(societyId)}`, { method: "DELETE" });
}

// --- Dynamic Custom Schemes ---

export async function fetchSchemes(): Promise<{
  core_services: ColumnMeta[];
  custom_schemes: CustomScheme[];
}> {
  return request("/api/schemes");
}

export async function createScheme(payload: {
  code: string;
  label: string;
  tamil_label: string;
  category: string;
  description: string;
  effective_from: string;
}): Promise<CustomScheme> {
  return request<CustomScheme>("/api/schemes", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function updateScheme(
  id: string,
  payload: {
    label: string;
    tamil_label: string;
    category: string;
    description: string;
    effective_from: string;
    active: boolean;
  },
): Promise<CustomScheme> {
  return request<CustomScheme>(`/api/schemes/${encodeURIComponent(id)}`, {
    method: "PUT",
    body: JSON.stringify(payload),
  });
}

export async function deleteScheme(id: string) {
  return request(`/api/schemes/${encodeURIComponent(id)}`, { method: "DELETE" });
}

// --- User Management (Admin) ---

export async function fetchUsers(): Promise<VillageUser[]> {
  return request<VillageUser[]>("/api/users");
}

export async function createUser(payload: {
  username: string;
  password: string;
  role: UserRole;
  village_id?: string;
  society_id?: string;
}): Promise<VillageUser> {
  return request<VillageUser>("/api/users", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function updateUserStatus(id: string, active: boolean): Promise<VillageUser> {
  return request<VillageUser>(`/api/users/${encodeURIComponent(id)}/status`, {
    method: "PUT",
    body: JSON.stringify({ active }),
  });
}

export async function deleteUser(id: string) {
  return request(`/api/users/${encodeURIComponent(id)}`, { method: "DELETE" });
}
