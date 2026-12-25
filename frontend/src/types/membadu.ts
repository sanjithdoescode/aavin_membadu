export type DistrictInfo = {
  id?: string;
  code: string;
  name: string;
  tamil_name: string;
};

export type UnionInfo = {
  id?: string;
  code: string;
  name: string;
  district_codes: string[];
};

export type BmcInfo = {
  id?: string;
  code: string;
  name: string;
  district_code: string;
  union_code: string;
};

export type VillageInfo = {
  id: string;
  name: string;
  tamil_name: string;
  society_code: string;
  district: string;
  district_code: string;
  union_code: string;
  bmc_code: string;
  default_username: string;
};

export type MilkSocietyInfo = {
  id?: string;
  society_id: string;
  code: string;
  name: string;
  tamil_name: string;
  village_id: string;
  village_name: string;
  bmc_code: string;
  union_code: string;
  district_code: string;
  active: boolean;
  members_count?: number;
  total_milk_liters?: number;
  in_milk_animals?: number;
  dry_animals?: number;
  services_availed?: number;
};

export type CustomScheme = {
  id: string;
  key: string;
  code: string;
  label: string;
  tamil_label: string;
  category: string;
  description: string;
  effective_from: string;
  active: boolean;
  created_by: string;
  created_at: string;
  updated_at: string;
};

export type ColumnMeta = {
  column_no: number;
  key: string;
  label: string;
  tamil_label: string;
  section: "core" | "services";
  category: string;
  description: string;
};

export type SchemaResponse = {
  districts: DistrictInfo[];
  unions: UnionInfo[];
  bmcs: BmcInfo[];
  villages: VillageInfo[];
  milk_societies: MilkSocietyInfo[];
  core_columns: ColumnMeta[];
  service_columns: ColumnMeta[];
  custom_schemes: CustomScheme[];
};

export type UserRole = "admin" | "village_user" | "society_user";

export type VillageUser = {
  id: string;
  username: string;
  role: UserRole;
  village_id: string;
  village_name: string;
  village_name_tamil: string;
  society_code: string;
  society_id?: string | null;
  society_name?: string | null;
  district_code?: string | null;
  union_code?: string | null;
  active: boolean;
  created_at?: string;
};

export type ServiceEntry = {
  received: boolean;
  detail?: string | null;
};

export type MemberRecord = {
  id: string;
  village_id: string;
  society_id: string;
  society_name: string;
  society_code: string;
  sl_no: number;
  member_number: string;
  member_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
  total_milch_animals: number;
  services_count: number;
  services: Record<string, ServiceEntry>;
  source_sheet: string;
  remarks?: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
};

export type SocietySummaryItem = {
  society_id: string;
  code: string;
  name: string;
  tamil_name: string;
  village_id: string;
  village_name: string;
  records: number;
  total_milk_liters: number;
  in_milk: number;
  dry: number;
  services_availed: number;
};

export type RecordsSummary = {
  total_records: number;
  total_milk_liters: number;
  total_in_milk: number;
  total_dry: number;
  total_services_availed: number;
  next_sl_no: number;
  source_sheets: string[];
  societies: SocietySummaryItem[];
};

export type PaginationMeta = {
  page: number;
  limit: number;
  total_items: number;
  total_pages: number;
  has_prev: boolean;
  has_next: boolean;
};

export type RecordsListResponse = {
  records: MemberRecord[];
  summary?: RecordsSummary;
  pagination: PaginationMeta;
};

export type UpsertMemberPayload = {
  sl_no: number;
  member_number: string;
  member_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
  village_id?: string;
  society_id?: string;
  services: Record<string, ServiceEntry>;
  source_sheet?: string;
  remarks?: string | null;
};

export type ServiceAdoptionStat = {
  column_no: number;
  key: string;
  label: string;
  tamil_label: string;
  category: string;
  is_custom: boolean;
  count: number;
  percentage: number;
};

export type CategoryBreakdownStat = {
  category: string;
  service_count: number;
  total_allocations: number;
  coverage_pct: number;
};

export type DistributionBucket = {
  label: string;
  members: number;
  total_milk: number;
};

export type HerdBucketStat = {
  label: string;
  members: number;
  avg_milk_liters: number;
  total_animals: number;
};

export type ProducerStat = {
  id: string;
  sl_no: number;
  member_number: string;
  member_name: string;
  village_id: string;
  society_id: string;
  society_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
  services_count: number;
};

export type SourceSheetStat = {
  sheet_name: string;
  records: number;
  total_milk: number;
};

export type SocietyBreakdownStat = {
  society_id: string;
  code: string;
  name: string;
  tamil_name: string;
  village_id: string;
  village_name: string;
  members: number;
  total_milk: number;
  in_milk: number;
  dry: number;
  services_count: number;
};

export type VillageBreakdownStat = {
  village_id: string;
  village_name: string;
  societies: number;
  members: number;
  total_milk: number;
  in_milk: number;
  dry: number;
  services_count: number;
};

export type VillageAnalytics = {
  village_id: string;
  village_name: string;
  society_code: string;
  total_members: number;
  total_milk_liters: number;
  avg_milk_liters: number;
  max_milk_liters: number;
  total_in_milk: number;
  total_dry: number;
  total_animals: number;
  lactating_ratio_pct: number;
  total_service_allocations: number;
  avg_services_per_member: number;
  service_adoption: ServiceAdoptionStat[];
  category_breakdown: CategoryBreakdownStat[];
  milk_distribution: DistributionBucket[];
  herd_buckets: HerdBucketStat[];
  top_producers: ProducerStat[];
  source_sheets: SourceSheetStat[];
  society_breakdown: SocietyBreakdownStat[];
  village_breakdown: VillageBreakdownStat[];
};

export type OrgHierarchyResponse = {
  districts: {
    id: string;
    code: string;
    name: string;
    tamil_name: string;
    unions_count: number;
    bmcs_count: number;
    villages_count: number;
    societies_count: number;
  }[];
  unions: {
    id: string;
    code: string;
    name: string;
    district_codes: string[];
    bmcs_count: number;
    societies_count: number;
  }[];
  bmcs: {
    id: string;
    code: string;
    name: string;
    district_code: string;
    union_code: string;
    villages_count: number;
    societies_count: number;
  }[];
  villages: {
    id: string;
    name: string;
    tamil_name: string;
    society_code: string;
    district: string;
    district_code: string;
    union_code: string;
    bmc_code: string;
    societies_count: number;
    members_count: number;
    total_milk_liters: number;
  }[];
  milk_societies: MilkSocietyInfo[];
};

export type ImportRowCandidate = {
  row_number: number;
  sheet_name: string;
  society_id?: string | null;
  society_name?: string | null;
  sl_no: number;
  member_number: string;
  member_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
  services: Record<string, ServiceEntry>;
  status: "new" | "existing";
  warnings?: string[];
};

export type MatchedColumnInfo = {
  sheet_name: string;
  source_header: string;
  source_col_index: number;
  mapped_key: string;
  mapped_label: string;
  column_no: number;
};

export type ImportPreviewResponse = {
  filename: string;
  sheets_detected: string[];
  matched_columns: MatchedColumnInfo[];
  rows: ImportRowCandidate[];
  total_rows: number;
  preview_limit: number;
  new_count: number;
  existing_count: number;
  skipped_rows: number;
};

export type ImportCommitResponse = {
  inserted: number;
  updated: number;
  skipped: number;
};

export const CATEGORY_COLORS: Record<string, string> = {
  "Loans & Financial": "#2563eb",
  "Procurement & Quality": "#0891b2",
  "Feed & Fodder": "#81bf41",
  "Veterinary & Breeding": "#d97706",
  "Infrastructure & Equipment": "#6366f1",
  "Insurance & Welfare": "#db2777",
  "Training & Programs": "#0d9488",
  "Other / Custom": "#737373",
};
