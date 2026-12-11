import { statSync, writeFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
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
});
