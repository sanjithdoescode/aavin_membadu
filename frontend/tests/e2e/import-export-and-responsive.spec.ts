import { statSync, writeFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { MongoClient } from "mongodb";
import {
  attachErrorMonitor,
  buildSimpleXlsxBuffer,
  E2E_VILLAGE_PASSWORD,
  loginViaUi,
} from "./helpers";

test.describe("Excel import/export, theme toggle & responsive mobile viewport", () => {
  test("verifies xlsx preview/commit, xlsx/csv/pdf downloads, dark mode & 390x844 mobile layout", async ({
    page,
  }, testInfo) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "thirumanagalam", E2E_VILLAGE_PASSWORD);

    // 1. Export .xlsx, .csv, .pdf downloads cleanly
    for (const item of [
      { label: "Export Excel (.xlsx)", ext: ".xlsx" },
      { label: "Export CSV (.csv)", ext: ".csv" },
      { label: "Export PDF Report (.pdf)", ext: ".pdf" },
    ]) {
      await page.getByRole("button", { name: /^Export$/i }).click();
      const [download] = await Promise.all([
        page.waitForEvent("download"),
        page.getByRole("menuitem", { name: item.label }).click(),
      ]);
      expect(download.suggestedFilename().endsWith(item.ext)).toBe(true);
      const savedPath = await download.path();
      expect(savedPath).toBeTruthy();
      expect(statSync(savedPath!).size).toBeGreaterThan(0);
    }

    // 2. Excel .xlsx preview + commit
    const xlsxPath = testInfo.outputPath("e2e-import.xlsx");
    const xlsxBytes = buildSimpleXlsxBuffer([
      [
        "Sl. No",
        "Member Number",
        "Member Name",
        "Milk Quantity (Liters)",
        "Milch Animals In Milk",
        "Dry",
        "KCC Loan",
      ],
      [999, "E2E-XLSX-01", "E2E Imported Member", 18.5, 2, 1, "Yes - Rs 25000"],
    ]);
    writeFileSync(xlsxPath, xlsxBytes);

    await page.getByRole("button", { name: /Import Excel/i }).first().click();
    await expect(page.getByText(/Import & Unify Excel \/ CSV Registers/i)).toBeVisible();

    await page.locator('input[type="file"]').setInputFiles(xlsxPath);
    await expect(page.getByText(/Preview \(1 parsed rows\)/i)).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText("E2E Imported Member")).toBeVisible();

    await page.getByRole("button", { name: /Consolidate 1 Rows/i }).click();
    await expect(page.getByText(/Members in scope|Member in scope/i)).toBeVisible({ timeout: 10_000 });

    const searchInput = page.getByPlaceholder("Filter name, ID, society...");
    await searchInput.fill("E2E-XLSX-01");
    await expect(page.getByText("E2E Imported Member").first()).toBeVisible({ timeout: 10_000 });
    await searchInput.fill("");

    // 3. Toggle Dark / Light theme
    const darkCountBefore = await page.locator(".dark").count();
    await page.getByRole("button", { name: /Toggle light or dark mode/i }).click();
    const darkCountAfter = await page.locator(".dark").count();
    expect(darkCountAfter).not.toBe(darkCountBefore);

    // 4. Mobile 390x844 responsive check + basic accessibility checks
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(200);
    const appOverflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
    }));
    expect(appOverflow.scrollWidth).toBeLessThanOrEqual(appOverflow.innerWidth);
    await expect(page.getByRole("heading").first()).toBeVisible();
    await expect(page.getByRole("button", { name: /Toggle light or dark mode/i })).toBeVisible();

    await page.goto("/");
    await page.waitForLoadState("networkidle");
    const landingOverflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
    }));
    expect(landingOverflow.scrollWidth).toBeLessThanOrEqual(landingOverflow.innerWidth);
    await expect(page.getByRole("heading", { name: /Every Producer Counted/i })).toBeVisible();
    await expect(page.getByRole("button", { name: "Toggle mobile menu" })).toBeVisible();

    monitor.assertClean();
  });

  test("virtualizes multi-thousand-row import preview, keeps mode toggles fast, and commits all rows", async ({
    page,
  }, testInfo) => {
    const monitor = attachErrorMonitor(page);
    const totalRows = 2500;

    await loginViaUi(page, "thirumanagalam", E2E_VILLAGE_PASSWORD);

    const sheetRows: Array<Array<string | number>> = [
      [
        "Sl. No",
        "Member Number",
        "Member Name",
        "Milk Quantity (Liters)",
        "Milch Animals In Milk",
        "Dry",
        "KCC Loan",
      ],
    ];
    for (let i = 1; i <= totalRows; i += 1) {
      const padded = String(i).padStart(4, "0");
      sheetRows.push([
        10_000 + i,
        `VIRT-${padded}`,
        `Virtualized Producer Member ${padded} With Long Single Line Display Name`,
        12.5,
        2,
        1,
        i % 2 === 0 ? "Yes - Rs 15000" : "",
      ]);
    }

    const xlsxPath = testInfo.outputPath("e2e-import-2500.xlsx");
    writeFileSync(xlsxPath, buildSimpleXlsxBuffer(sheetRows));

    await page.getByRole("button", { name: /Import Excel/i }).first().click();
    await expect(page.getByText(/Import & Unify Excel \/ CSV Registers/i)).toBeVisible();

    // Fulfill preview with all 2,500 rows directly (avoiding route.fetch() on multipart
    // FormData, which Playwright drops) so ImportPreviewTable is stress-tested with a
    // multi-thousand-row payload before committing the real 2,500-row workbook to the backend.
    const previewRoutePattern = "**/api/records/import/preview**";
    await page.route(previewRoutePattern, async (route) => {
      const expandedRows = [];
      for (let i = 1; i <= totalRows; i += 1) {
        const padded = String(i).padStart(4, "0");
        expandedRows.push({
          row_number: i + 1,
          sheet_name: "Sheet1",
          society_id: "thm-soc-01",
          society_name: "Thirumanagalam Main MPCS",
          sl_no: 10_000 + i,
          member_number: `VIRT-${padded}`,
          member_name: `Virtualized Producer Member ${padded} With Long Single Line Display Name`,
          milk_quantity_liters: 12.5,
          milch_animals_in_milk: 2,
          milch_animals_dry: 1,
          services:
            i % 2 === 0
              ? { kcc_loan: { received: true, detail: "Rs 15000" } }
              : {},
          status: "new",
          warnings: [],
        });
      }
      await route.fulfill({
        status: 200,
        contentType: "application/json",
        body: JSON.stringify({
          filename: "e2e-import-2500.xlsx",
          sheets_detected: ["Sheet1"],
          matched_columns: [],
          rows: expandedRows,
          total_rows: totalRows,
          preview_limit: totalRows,
          new_count: totalRows,
          existing_count: 0,
          skipped_rows: 0,
        }),
      });
    });

    const uploadStart = Date.now();
    await page.locator('input[type="file"]').setInputFiles(xlsxPath);
    await expect(page.getByText(new RegExp(`Preview \\(${totalRows} parsed rows\\)`, "i"))).toBeVisible({
      timeout: 20_000,
    });
    const previewRenderMs = Date.now() - uploadStart;
    expect(previewRenderMs).toBeLessThan(15_000);

    const scrollContainer = page.locator(".obsidian-dashboard-shell-scroll.max-h-96");
    const tbodyRows = scrollContainer.locator("tbody tr");

    // Initial mount: DOM row count must stay tightly bounded (far below 2,500).
    const initialRowCount = await tbodyRows.count();
    expect(initialRowCount).toBeGreaterThan(0);
    expect(initialRowCount).toBeLessThanOrEqual(40);
    await expect(scrollContainer.getByText("VIRT-0001")).toBeVisible();

    // Scroll to the middle of the 2,500-row table.
    await scrollContainer.evaluate((el) => {
      el.scrollTop = 1000 * 36;
    });
    await expect(scrollContainer.getByText("VIRT-1001")).toBeVisible();
    await expect(scrollContainer.getByText("VIRT-0001")).toHaveCount(0);
    const middleRowCount = await tbodyRows.count();
    expect(middleRowCount).toBeLessThanOrEqual(40);

    // Scroll to the bottom of the 2,500-row table.
    await scrollContainer.evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    await expect(scrollContainer.getByText(`VIRT-${totalRows}`)).toBeVisible();
    const bottomRowCount = await tbodyRows.count();
    expect(bottomRowCount).toBeLessThanOrEqual(40);

    // Tag a currently mounted data row DOM node, toggle mode repeatedly, and confirm
    // low toggle latency, bounded row count, and stable DOM node identity.
    const tagged = await scrollContainer.evaluate((el) => {
      const dataRow = el.querySelector("tbody tr:not([data-virtual-spacer])");
      if (!dataRow) return false;
      (dataRow as HTMLElement & { __virtSentinel?: boolean }).__virtSentinel = true;
      return true;
    });
    expect(tagged).toBe(true);

    const skipExistingBtn = page.getByRole("button", { name: /Skip existing, insert new only/i });
    const upsertBtn = page.getByRole("button", { name: /Update existing & insert new/i });

    const toggleStart = Date.now();
    await skipExistingBtn.click();
    await upsertBtn.click();
    await skipExistingBtn.click();
    await upsertBtn.click();
    const avgToggleMs = (Date.now() - toggleStart) / 4;
    expect(avgToggleMs).toBeLessThan(500);

    const afterToggleCount = await tbodyRows.count();
    expect(afterToggleCount).toBeLessThanOrEqual(40);

    const sentinelStillMounted = await scrollContainer.evaluate((el) => {
      const dataRow = el.querySelector("tbody tr:not([data-virtual-spacer])");
      return Boolean((dataRow as (HTMLElement & { __virtSentinel?: boolean }) | null)?.__virtSentinel);
    });
    expect(sentinelStillMounted).toBe(true);

    await page.unroute(previewRoutePattern);

    // Commit all 2,500 parsed rows through handleCommit and verify the last row persisted.
    try {
      await page.getByRole("button", { name: new RegExp(`Consolidate ${totalRows} Rows`, "i") }).click();
      await expect(page.getByText(/Members in scope|Member in scope/i)).toBeVisible({ timeout: 25_000 });

      const searchInput = page.getByPlaceholder("Filter name, ID, society...");
      await searchInput.fill(`VIRT-${totalRows}`);
      await expect(page.getByText(`VIRT-${totalRows}`).first()).toBeVisible({ timeout: 10_000 });

      monitor.assertClean();
    } finally {
      const dbName = process.env.E2E_MONGODB_DB;
      if (dbName) {
        const client = new MongoClient(process.env.MONGODB_URI || "mongodb://127.0.0.1:27017", {
          connectTimeoutMS: 5000,
          serverSelectionTimeoutMS: 5000,
        });
        try {
          await client.connect();
          await client
            .db(dbName)
            .collection("records_thirumanagalam")
            .deleteMany({ member_number: { $regex: "^VIRT-" } });
        } finally {
          await client.close();
        }
      }
    }
  });
});
