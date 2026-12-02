export type VillageInfo = {
  id: string;
  name: string;
  tamil_name: string;
  society_code: string;
  district: string;
  default_username: string;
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
  villages: VillageInfo[];
  core_columns: ColumnMeta[];
  service_columns: ColumnMeta[];
};

export type VillageUser = {
  id: string;
  username: string;
  village_id: string;
  village_name: string;
  village_name_tamil: string;
  society_code: string;
};

export type ServiceEntry = {
  received: boolean;
  detail?: string | null;
};

export type MemberRecord = {
  id: string;
  village_id: string;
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

export type RecordsSummary = {
  total_records: number;
  total_milk_liters: number;
  total_in_milk: number;
  total_dry: number;
  total_services_availed: number;
  next_sl_no: number;
  source_sheets: string[];
};

export type RecordsListResponse = {
  records: MemberRecord[];
  summary: RecordsSummary;
};

export type UpsertMemberPayload = {
  sl_no: number;
  member_number: string;
  member_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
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
};

export type ImportRowCandidate = {
  row_number: number;
  sheet_name: string;
  sl_no: number;
  member_number: string;
  member_name: string;
  milk_quantity_liters: number;
  milch_animals_in_milk: number;
  milch_animals_dry: number;
  services: Record<string, ServiceEntry>;
  status: "new" | "existing";
  warnings: string[];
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
