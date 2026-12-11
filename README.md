# Aavin Membadu · Madurai Cooperative & Village Database Maintainer

Unified 30+ parameter milk producer, cooperative hierarchy, and dynamic welfare scheme database maintainer for **Aavin Madurai**, built with:

- **Frontend:** React + TypeScript + Vite + Tailwind CSS v4 + **ObsidianUI Dashboard Shell**, managed with **Bun**
- **Backend:** **Rust** (`axum` + `tokio` + `argon2` + `jsonwebtoken` + `calamine` + `rust_xlsxwriter` + `pdf-writer`)
- **Database:** **MongoDB** (physically segregated per-village collections `records_<village_id>`, plus cooperative hierarchy `districts`, `unions`, `bmcs`, `villages`, `milk_societies`, `custom_schemes`, and `village_users`)

---

## Cooperative Hierarchy & Role-Based Access

Aavin Membadu models the 5-tier cooperative structure:

```text
District (Madurai · MDU)
  └── Union (Madurai District Milk Producers Union · MDMPU)
        └── BMC (5 Village Bulk Milk Coolers)
              └── Village (5 Seeded Villages, records_<village_id>)
                    └── Milk Societies (3 Seeded Societies per Village = 15 Societies, expandable to n)
                          └── Member Producers & Scheme Allocations
```

Member listings are organized directly under each village's **Milk Societies** (with society cards, server-side society filtering, and grouped society sections).

### Seeded Accounts & RBAC

| Role | Scope | Login ID | Notes |
| :--- | :--- | :--- | :--- |
| **Union Admin (`admin`)** | All 5 villages, org hierarchy, dynamic schemes, users/RBAC | `admin` | Default password via `ADMIN_DEFAULT_PASSWORD` env (backend seed fallback `Aavin@Admin2026`; never shipped in frontend bundle) |
| **Village User (`village_user`)** | Dedicated village & its Milk Societies | `thirumanagalam`, `melur`, `usilampatti`, `chelampatti`, `vadipati` | Segregated per village (`MD-THM-01`..`MD-VDP-05`); can manage societies under own village |
| **Society User (`society_user`)** | Single Milk Society | Created via **Users & RBAC** (`admin` only) | Restricted to assigned `village_id` + `society_id` |

Seeded village credentials (`Village` / Tamil / Society Code / Login ID / Seeded Password):
- **Thirumanagalam** (திருமங்கலம்) · `MD-THM-01` · `thirumanagalam` · `Aavin@Thm2026`
- **Melur** (மேலூர்) · `MD-MLR-02` · `melur` · `Aavin@Mlr2026`
- **Usilampatti** (உசிலம்பட்டி) · `MD-USL-03` · `usilampatti` · `Aavin@Usl2026`
- **Chelampatti** (செல்லம்பட்டி) · `MD-CLP-04` · `chelampatti` · `Aavin@Clp2026`
- **Vadipati** (வாடிப்பட்டி) · `MD-VDP-05` · `vadipati` · `Aavin@Vdp2026`

> Default passwords are never included in the client bundle. Update any account password anytime inside the workspace via **Profile Menu → Account & Password**.

---

## Key Capabilities

- **30-Parameter Core Register + Dynamic Custom Schemes (Col 31+):**
  - **Columns 1–6:** `Sl. No.`, `Member Number`, `Member Name`, `Quantity of Milk Poured (Liters)`, `Milch Animals – In Milk`, `Milch Animals – Dry`
  - **Columns 7–30:** KCC Loan, Milk Testing, Spot Acknowledgement, Mini Dairy, Milch Animal Loan, FMA, Fodder Slip, Cattle Feed, Mineral Mixture, Silage, Cattle Insurance, Artificial Insemination, Veterinary Door Step Service Medicines, Bonus, TANII Infertility Treatment, Farmers Training, NDDB, Best Producers Award, Blank / Unlabeled Column, Chaff Cutter, Cattle Shed, Milking Machine, Anna Insurance, Animal Health Camp
  - **Dynamic Custom Schemes (`/api/schemes`):** Admins can add, toggle active/inactive, or retire custom welfare schemes at runtime; active schemes appear automatically in member forms, matrix grids, detail panels, analytics, Excel imports, and exports.
- **Server-Side Pagination & Multi-Format Exports:**
  - `GET /api/records?page=1&limit=25` returns paginated records plus scoped totals and per-society summaries (`10 / 25 / 50 / 100` rows per page).
  - Exports filtered or selected records as **Excel (`.xlsx`)**, **CSV (`.csv` with UTF-8 BOM + formula-injection neutralization)**, and **PDF (`.pdf` multi-page A4 landscape cooperative report with society summary)**.
- **Security Hardening:**
  - Strict JWT verification against `token_version` & `active` status in MongoDB (password change & user deactivation revoke prior tokens immediately).
  - Login rate limiting (`LOGIN_MAX_ATTEMPTS`, `LOGIN_WINDOW_SECS` → HTTP `429 Too Many Requests` with `Retry-After` and `Cache-Control: no-store`).
  - Security headers (`X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, `Cross-Origin-Opener-Policy`, `Content-Security-Policy`, `Strict-Transport-Security`).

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
cp .env.example .env   # set JWT_SECRET & optional ADMIN_DEFAULT_PASSWORD
cargo run --release
```

Frontend (using Bun):
```bash
cd frontend
bun install
bun run dev
```

### Tests & Build Verification

Backend unit & HTTP-to-MongoDB integration tests (requires `mongod` running locally; integration tests create and clean up isolated temporary databases):
```bash
cd backend && cargo test --no-fail-fast
```

Frontend typecheck, production bundle, and linter:
```bash
cd frontend && bun run build && bun run lint
```
