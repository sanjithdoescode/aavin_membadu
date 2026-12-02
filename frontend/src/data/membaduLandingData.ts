export type VillagePreviewSummary = {
  id: string;
  name: string;
  tamilName: string;
  societyCode: string;
  username: string;
  members: number;
  milkLiters: number;
  inMilk: number;
  dry: number;
  lactatingPct: number;
  servicesAllocated: number;
  sheetsCount: number;
  sourceSheets: string[];
  topProducers: {
    memberNo: string;
    name: string;
    milk: number;
    inMilk: number;
    dry: number;
    servicesCount: number;
  }[];
  topServices: {
    colNo: number;
    label: string;
    pct: number;
    color: string;
  }[];
};

export const VILLAGE_SUMMARIES: VillagePreviewSummary[] = [
  {
    id: "thirumanagalam",
    name: "Thirumanagalam",
    tamilName: "திருமங்கலம்",
    societyCode: "MD-THM-01",
    username: "thirumanagalam",
    members: 12,
    milkLiters: 1045.7,
    inMilk: 40,
    dry: 11,
    lactatingPct: 78,
    servicesAllocated: 96,
    sheetsCount: 3,
    sourceSheets: ["Q1 Procurement Register.xlsx", "Scheme & Subsidy Sheet.xlsx", "Society Master Sheet.xlsx"],
    topProducers: [
      { memberNo: "THM-1003", name: "R. Muthulakshmi", milk: 168.4, inMilk: 6, dry: 2, servicesCount: 15 },
      { memberNo: "THM-1001", name: "M. Karuppasamy", milk: 142.5, inMilk: 5, dry: 1, servicesCount: 10 },
      { memberNo: "THM-1011", name: "D. Ramachandran", milk: 129.0, inMilk: 5, dry: 1, servicesCount: 9 },
    ],
    topServices: [
      { colNo: 8, label: "Milk Testing", pct: 100, color: "#0891b2" },
      { colNo: 9, label: "Spot Acknowledgement", pct: 83, color: "#0891b2" },
      { colNo: 14, label: "Cattle Feed", pct: 83, color: "#81bf41" },
      { colNo: 20, label: "Bonus", pct: 67, color: "#2563eb" },
    ],
  },
  {
    id: "melur",
    name: "Melur",
    tamilName: "மேலூர்",
    societyCode: "MD-MLR-02",
    username: "melur",
    members: 10,
    milkLiters: 854.2,
    inMilk: 33,
    dry: 10,
    lactatingPct: 77,
    servicesAllocated: 68,
    sheetsCount: 2,
    sourceSheets: ["Melur Society Register.xlsx", "Melur Subsidy Batch.xlsx"],
    topProducers: [
      { memberNo: "MLR-1001", name: "P. Chockalingam", milk: 156.0, inMilk: 6, dry: 1, servicesCount: 10 },
      { memberNo: "MLR-1004", name: "V. Thangamani", milk: 134.8, inMilk: 5, dry: 1, servicesCount: 9 },
      { memberNo: "MLR-1007", name: "M. Velmurugan", milk: 118.2, inMilk: 4, dry: 2, servicesCount: 9 },
    ],
    topServices: [
      { colNo: 8, label: "Milk Testing", pct: 100, color: "#0891b2" },
      { colNo: 14, label: "Cattle Feed", pct: 80, color: "#81bf41" },
      { colNo: 9, label: "Spot Acknowledgement", pct: 70, color: "#0891b2" },
      { colNo: 20, label: "Bonus", pct: 60, color: "#2563eb" },
    ],
  },
  {
    id: "usilampatti",
    name: "Usilampatti",
    tamilName: "உசிலம்பட்டி",
    societyCode: "MD-USL-03",
    username: "usilampatti",
    members: 10,
    milkLiters: 847.5,
    inMilk: 32,
    dry: 9,
    lactatingPct: 78,
    servicesAllocated: 67,
    sheetsCount: 2,
    sourceSheets: ["Usilampatti Master.xlsx", "Usilampatti Vet & Feed.xlsx"],
    topProducers: [
      { memberNo: "USL-1001", name: "K. Mokkasamy", milk: 149.5, inMilk: 5, dry: 2, servicesCount: 10 },
      { memberNo: "USL-1003", name: "V. Mayandi", milk: 126.0, inMilk: 5, dry: 1, servicesCount: 8 },
      { memberNo: "USL-1006", name: "M. Veerapandi", milk: 112.4, inMilk: 4, dry: 1, servicesCount: 8 },
    ],
    topServices: [
      { colNo: 8, label: "Milk Testing", pct: 100, color: "#0891b2" },
      { colNo: 18, label: "Artificial Insemination", pct: 70, color: "#d97706" },
      { colNo: 14, label: "Cattle Feed", pct: 70, color: "#81bf41" },
      { colNo: 17, label: "Cattle Insurance", pct: 60, color: "#db2777" },
    ],
  },
  {
    id: "chelampatti",
    name: "Chelampatti",
    tamilName: "செல்லம்பட்டி",
    societyCode: "MD-CLP-04",
    username: "chelampatti",
    members: 10,
    milkLiters: 818.2,
    inMilk: 31,
    dry: 9,
    lactatingPct: 78,
    servicesAllocated: 65,
    sheetsCount: 2,
    sourceSheets: ["Chelampatti Milk & Services.xlsx", "Chelampatti Schemes.xlsx"],
    topProducers: [
      { memberNo: "CLP-1001", name: "S. Andavar", milk: 138.0, inMilk: 5, dry: 1, servicesCount: 9 },
      { memberNo: "CLP-1004", name: "V. Muthuraj", milk: 119.5, inMilk: 4, dry: 1, servicesCount: 7 },
      { memberNo: "CLP-1008", name: "R. Boomiraj", milk: 105.2, inMilk: 4, dry: 1, servicesCount: 9 },
    ],
    topServices: [
      { colNo: 8, label: "Milk Testing", pct: 100, color: "#0891b2" },
      { colNo: 13, label: "Fodder Slip", pct: 70, color: "#81bf41" },
      { colNo: 19, label: "Veterinary Doorstep", pct: 60, color: "#d97706" },
      { colNo: 29, label: "Anna Insurance", pct: 60, color: "#db2777" },
    ],
  },
  {
    id: "vadipati",
    name: "Vadipati",
    tamilName: "வாடிப்பட்டி",
    societyCode: "MD-VDP-05",
    username: "vadipati",
    members: 10,
    milkLiters: 910.8,
    inMilk: 34,
    dry: 9,
    lactatingPct: 79,
    servicesAllocated: 67,
    sheetsCount: 2,
    sourceSheets: ["Vadipati Main Register.xlsx", "Vadipati Schemes 2026.xlsx"],
    topProducers: [
      { memberNo: "VDP-1001", name: "R. Sundararajan", milk: 162.0, inMilk: 6, dry: 1, servicesCount: 10 },
      { memberNo: "VDP-1003", name: "V. Sengottaiyan", milk: 136.4, inMilk: 5, dry: 1, servicesCount: 8 },
      { memberNo: "VDP-1007", name: "M. Gunasekaran", milk: 121.8, inMilk: 4, dry: 2, servicesCount: 9 },
    ],
    topServices: [
      { colNo: 8, label: "Milk Testing", pct: 100, color: "#0891b2" },
      { colNo: 14, label: "Cattle Feed", pct: 80, color: "#81bf41" },
      { colNo: 20, label: "Bonus", pct: 70, color: "#2563eb" },
      { colNo: 27, label: "Cattle Shed", pct: 50, color: "#6366f1" },
    ],
  },
];

export const UNION_TOTALS = {
  villages: 5,
  parameters: 30,
  coreColumns: 6,
  serviceColumns: 24,
  seededProducers: VILLAGE_SUMMARIES.reduce((s, v) => s + v.members, 0), // 52
  totalMilkLiters: Math.round(VILLAGE_SUMMARIES.reduce((s, v) => s + v.milkLiters, 0) * 10) / 10, // 4476.4
  totalInMilk: VILLAGE_SUMMARIES.reduce((s, v) => s + v.inMilk, 0), // 170
  totalDry: VILLAGE_SUMMARIES.reduce((s, v) => s + v.dry, 0), // 48
  totalServiceAllocations: VILLAGE_SUMMARIES.reduce((s, v) => s + v.servicesAllocated, 0), // 363
};

export const REGISTER_GROUPS = [
  {
    range: "Cols 1–6",
    title: "Core Member & Herd",
    tamil: "உறுப்பினர் & பால் விவரம்",
    color: "#278ecd",
    columns: [
      "1. Sl. No. (வ.எண்)",
      "2. Member Number (உறுப்பினர் எண்)",
      "3. Member Name (உறுப்பினர் பெயர்)",
      "4. Quantity of Milk Poured (Liters)",
      "5. Milch Animals – In Milk",
      "6. Milch Animals – Dry",
    ],
  },
  {
    range: "Cols 7–12",
    title: "Credit, Testing & Mini Dairy",
    tamil: "கடன், பரிசோதனை & பண்ணை",
    color: "#2563eb",
    columns: [
      "7. KCC Loan",
      "8. Milk Testing",
      "9. Spot Acknowledgement",
      "10. Mini Dairy",
      "11. Milch Animal Loan",
      "12. FMA Assistance",
    ],
  },
  {
    range: "Cols 13–18",
    title: "Feed, Fodder & Breeding",
    tamil: "தீவனம் & செயற்கை கருவூட்டல்",
    color: "#81bf41",
    columns: [
      "13. Fodder Slip",
      "14. Cattle Feed",
      "15. Mineral Mixture",
      "16. Silage",
      "17. Cattle Insurance",
      "18. Artificial Insemination",
    ],
  },
  {
    range: "Cols 19–24",
    title: "Veterinary, Training & NDDB",
    tamil: "மருத்துவம் & பயிற்சி",
    color: "#d97706",
    columns: [
      "19. Veterinary Door Step Medicines",
      "20. Bonus",
      "21. TANII Infertility Treatment",
      "22. Farmers Training",
      "23. NDDB Support",
      "24. Best Producers Award",
    ],
  },
  {
    range: "Cols 25–30",
    title: "Equipment & Welfare Camps",
    tamil: "இயந்திரம் & காப்பீடு",
    color: "#db2777",
    columns: [
      "25. Reserved / Custom Note",
      "26. Chaff Cutter",
      "27. Cattle Shed",
      "28. Milking Machine",
      "29. Anna Insurance",
      "30. Animal Health Camp",
    ],
  },
];

export const FAQ_ITEMS = [
  {
    id: "01",
    question: "How is producer data isolated between the 5 Madurai villages?",
    answer:
      "Every primary dairy cooperative society—Thirumanagalam (MD-THM-01), Melur (MD-MLR-02), Usilampatti (MD-USL-03), Chelampatti (MD-CLP-04), and Vadipati (MD-VDP-05)—authenticates with Argon2-hashed credentials and scoped JWT tokens into its own physically segregated MongoDB collection (records_<village_id>). Secretaries can never read or alter another village's register.",
  },
  {
    id: "02",
    question: "Does Aavin Membadu import existing Tamil and English Excel sheets?",
    answer:
      "Yes. Upload multi-sheet .xlsx, .xls, .ods, or .csv files directly to the Rust calamine parser. It automatically detects both English and Tamil register headers (such as வ.எண், உறுப்பினர் எண், உறுப்பினர் பெயர், and Columns 7–30 including reserved Column 25), previews new vs. updated members, and lets you upsert or skip duplicates before writing to MongoDB.",
  },
  {
    id: "03",
    question: "What are the 30 parameters maintained for each milk producer?",
    answer:
      "Columns 1–6 record core identity, milk poured (in liters), and in-milk vs. dry milch animals. Columns 7–30 capture all 24 cooperative schemes and technical inputs: KCC Loan, Milk Testing, Spot Acknowledgement, Mini Dairy, Milch Animal Loan, FMA, Fodder Slip, Cattle Feed, Mineral Mixture, Silage, Cattle Insurance, Artificial Insemination, Veterinary Doorstep Medicines, Bonus, TANII Infertility Treatment, Farmers Training, NDDB, Best Producers Award, Column 25, Chaff Cutter, Cattle Shed, Milking Machine, Anna Insurance, and Animal Health Camp.",
  },
  {
    id: "04",
    question: "Can societies manage records daily without spreadsheet uploads?",
    answer:
      "Yes. The ObsidianUI workspace includes a dedicated 30-parameter member entry & edit form with category tabs, quick service presets, live search, sorting, category filtering, and a one-click toggle between Compact table view and the full 30-Column Excel Matrix grid.",
  },
  {
    id: "05",
    question: "How do societies export consolidated registers and analytics?",
    answer:
      "From the workspace toolbar or selection bar, societies can export filtered selections, complete village registers, or blank 30-column templates as formatted .xlsx workbooks (generated by rust_xlsxwriter) or .csv files. The Visualizations view also provides live yield distributions, lactating herd ratios, and 24-service adoption breakdowns.",
  },
  {
    id: "06",
    question: "Can each village society update its seeded account password?",
    answer:
      "Yes. Once signed in, open the top-right village profile menu and select Village Account & Password. Passwords require at least 8 characters and are immediately re-hashed with Argon2 before updating MongoDB.",
  },
];
