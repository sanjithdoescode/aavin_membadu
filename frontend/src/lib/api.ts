import type {
  ImportCommitResponse,
  ImportPreviewResponse,
  ImportRowCandidate,
  MemberRecord,
  RecordsListResponse,
  SchemaResponse,
  UpsertMemberPayload,
  VillageAnalytics,
  VillageUser,
} from "@/types/membadu";

const TOKEN_STORAGE_KEY = "aavin_membadu_token";
const USER_STORAGE_KEY = "aavin_membadu_user";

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

export async function fetchSchema(): Promise<SchemaResponse> {
  return request<SchemaResponse>("/api/schema");
}

export async function loginVillage(username: string, password: string): Promise<{ token: string; user: VillageUser }> {
  return request<{ token: string; user: VillageUser }>("/api/auth/login", {
    method: "POST",
    body: JSON.stringify({ username, password }),
  });
}

export async function fetchCurrentUser(): Promise<VillageUser> {
  return request<VillageUser>("/api/auth/me");
}

export async function changePassword(current_password: string, new_password: string): Promise<{ message: string }> {
  return request<{ message: string }>("/api/auth/change-password", {
    method: "POST",
    body: JSON.stringify({ current_password, new_password }),
  });
}

export type RecordFilters = {
  search?: string;
  service?: string;
  category?: string;
  source_sheet?: string;
  tab?: string;
  sort?: string;
  order?: "asc" | "desc";
};

export async function fetchRecords(filters: RecordFilters = {}): Promise<RecordsListResponse> {
  const params = new URLSearchParams();
  if (filters.search?.trim()) params.set("search", filters.search.trim());
  if (filters.service && filters.service !== "all") params.set("service", filters.service);
  if (filters.category && filters.category !== "all") params.set("category", filters.category);
  if (filters.source_sheet && filters.source_sheet !== "all") params.set("source_sheet", filters.source_sheet);
  if (filters.tab && filters.tab !== "all") params.set("tab", filters.tab);
  if (filters.sort) params.set("sort", filters.sort);
  if (filters.order) params.set("order", filters.order);
  const qs = params.toString();
  return request<RecordsListResponse>(`/api/records${qs ? `?${qs}` : ""}`);
}

export async function fetchRecord(id: string): Promise<MemberRecord> {
  return request<MemberRecord>(`/api/records/${encodeURIComponent(id)}`);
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

export async function deleteRecord(id: string): Promise<{ deleted: boolean }> {
  return request<{ deleted: boolean }>(`/api/records/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
}

export async function bulkDeleteRecords(ids: string[]): Promise<{ deleted_count: number }> {
  return request<{ deleted_count: number }>("/api/records/bulk-delete", {
    method: "POST",
    body: JSON.stringify({ ids }),
  });
}

export async function fetchAnalytics(): Promise<VillageAnalytics> {
  return request<VillageAnalytics>("/api/analytics");
}

export async function previewSpreadsheetImport(file: File): Promise<ImportPreviewResponse> {
  const form = new FormData();
  form.append("file", file);
  return request<ImportPreviewResponse>("/api/records/import/preview", {
    method: "POST",
    body: form,
  });
}

export async function commitSpreadsheetImport(
  mode: "upsert" | "skip_existing",
  rows: ImportRowCandidate[],
): Promise<ImportCommitResponse> {
  return request<ImportCommitResponse>("/api/records/import/commit", {
    method: "POST",
    body: JSON.stringify({ mode, rows }),
  });
}

export async function downloadExportFile(format: "csv" | "xlsx", ids?: string[], template = false) {
  const token = getStoredToken();
  const params = new URLSearchParams();
  if (ids && ids.length > 0) params.set("ids", ids.join(","));
  if (template) params.set("template", "true");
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
