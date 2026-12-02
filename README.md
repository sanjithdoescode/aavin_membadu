# Aavin Membadu · Madurai Village Database Maintainer

Unified 30-parameter milk producer and services database maintainer for **Aavin Madurai**, built with:

- **Frontend:** React + TypeScript + Vite + Tailwind CSS v4 + **ObsidianUI Dashboard Shell** (`bunx shadcn@latest add "https://www.obsidianui.dev/r/dashboard-shell.json"`), managed with **Bun**
- **Backend:** **Rust** (`axum` + `tokio` + `argon2` + `jsonwebtoken` + `calamine` + `rust_xlsxwriter`)
- **Database:** **MongoDB** (physically segregated per-village collections `records_<village_id>`)

---

## Covered Villages & Dedicated Credentials

Each village society signs in with its own isolated Login ID and password and accesses only its own records:

| Village | Tamil | Society Code | Login ID | Seeded Password |
| :--- | :--- | :--- | :--- | :--- |
| **Thirumanagalam** | திருமங்கலம் | `MD-THM-01` | `thirumanagalam` | `Aavin@Thm2026` |
| **Melur** | மேலூர் | `MD-MLR-02` | `melur` | `Aavin@Mlr2026` |
| **Usilampatti** | உசிலம்பட்டி | `MD-USL-03` | `usilampatti` | `Aavin@Usl2026` |
| **Chelampatti** | செல்லம்பட்டி | `MD-CLP-04` | `chelampatti` | `Aavin@Clp2026` |
| **Vadipati** | வாடிப்பட்டி | `MD-VDP-05` | `vadipati` | `Aavin@Vdp2026` |

> Passwords can be updated anytime inside the app via **Profile Menu → Village Account & Password**.

---

## 30-Parameter Register Coverage

- **Columns 1–6 (Core Member & Milk Details):**
  1. `Sl. No.` (வ.எண்)
  2. `Member Number` (உறுப்பினர் எண்)
  3. `Member Name` (உறுப்பினர் பெயர்)
  4. `Quantity of Milk Poured` (Liters)
  5. `Number of Milch Animals – In Milk` (கறவைகளின் எண்ணிக்கை - கறவையில் உள்ளது)
  6. `Number of Milch Animals – Dry` (கறவைகளின் எண்ணிக்கை - வற்றது)
- **Columns 7–30 (Services Provided / Received — உறுப்பினர்களுக்கு வழங்கப்படும் / பெறப்பட்ட சேவைகளின் விவரம்):**
  7. KCC Loan · 8. Milk Testing · 9. Spot Acknowledgement · 10. Mini Dairy · 11. Milch Animal Loan · 12. FMA · 13. Fodder Slip · 14. Cattle Feed · 15. Mineral Mixture · 16. Silage · 17. Cattle Insurance · 18. Artificial Insemination · 19. Veterinary Door Step Service Medicines · 20. Bonus · 21. TANII Infertility Treatment · 22. Farmers Training · 23. NDDB · 24. Best Producers Award · 25. Blank / Unlabeled Column · 26. Chaff Cutter · 27. Cattle Shed · 28. Milking Machine · 29. Anna Insurance · 30. Animal Health Camp.

---

## Running Locally

### Prerequisites
- `mongod` running on `127.0.0.1:27017`
- Rust toolchain (`cargo` / `rustc`)
- `bun`

### Quick Start (Recommended)
```bash
chmod +x scripts/dev.sh scripts/stop.sh
./scripts/dev.sh
```
- **Frontend UI:** http://127.0.0.1:5173
- **Rust API:** http://127.0.0.1:8090/api/health

### Manual Commands

Backend:
```bash
cd backend
cp .env.example .env   # optional; sensible defaults are built in
cargo run --release
```

Frontend (using Bun):
```bash
cd frontend
bun install
bun run dev
```

### Tests & Build Verification
```bash
cd backend && cargo test
cd ../frontend && bun run build && bun run lint
```
