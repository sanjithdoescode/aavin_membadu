import { expect, test } from "@playwright/test";
import { attachErrorMonitor, E2E_ADMIN_PASSWORD, loginViaUi } from "./helpers";

test.describe("Milk societies, server pagination, search, CRUD & analytics drill-down", () => {
  test("verifies societies, pagination (10/25/50/100), search, CRUD round-trip and analytics drill-down", async ({
    page,
  }) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);

    // 1. Milk society switcher cards & grouped society rows
    await expect(page.getByRole("button", { name: /All Societies \(15\)/i })).toBeVisible();
    await expect(page.getByText(/Grouped by Milk Society/i)).toBeVisible();

    // 2. Server-side pagination options (10 / 25 / 50 / 100)
    await page.getByRole("button", { name: /Rows/i }).click();
    for (const label of ["10 / page", "25 / page", "50 / page", "100 / page"]) {
      await expect(page.getByRole("menuitemradio", { name: label })).toBeVisible();
    }
    await page.getByRole("menuitemradio", { name: "10 / page" }).click();
    await expect(page.getByText(/Page 1 of 6/i)).toBeVisible();

    await page.getByRole("button", { name: "Next page" }).click();
    await expect(page.getByText(/Page 2 of 6/i)).toBeVisible();
    await page.getByRole("button", { name: "Previous page" }).click();
    await expect(page.getByText(/Page 1 of 6/i)).toBeVisible();

    // 3. Debounced search
    const searchInput = page.getByPlaceholder("Filter name, ID, society...");
    await searchInput.fill("Karuppasamy");
    await expect(page.getByText("M. Karuppasamy").first()).toBeVisible({ timeout: 10_000 });
    await searchInput.fill("");
    await expect(page.getByText(/Page 1 of/i)).toBeVisible();

    // 4. Create -> Edit -> Delete modal round-trip
    await page.getByRole("button", { name: "New record", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();

    await dialog.getByLabel(/Member Number/i).fill("E2E-9001");
    await dialog.getByLabel(/Member Name/i).fill("E2E Test Producer");
    await dialog.getByLabel(/Quantity of Milk Poured/i).fill("42.5");
    await dialog.getByRole("button", { name: /^Save Record$/i }).first().click();

    await expect(dialog).toBeHidden({ timeout: 10_000 });
    await searchInput.fill("E2E-9001");
    await expect(page.getByText("E2E Test Producer").first()).toBeVisible({ timeout: 10_000 });

    // Open detail modal & edit
    await page.getByRole("button", { name: "View full details for E2E Test Producer" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await page.getByRole("dialog").getByRole("button", { name: /^Edit$/i }).click();

    const editDialog = page.getByRole("dialog");
    await editDialog.getByLabel(/Member Name/i).fill("E2E Producer Updated");
    await editDialog.getByRole("button", { name: /Save Changes|Update Record/i }).first().click();

    await expect(editDialog).toBeHidden({ timeout: 10_000 });
    await expect(page.getByText("E2E Producer Updated").first()).toBeVisible({ timeout: 10_000 });

    // Open detail modal & delete
    await page.getByRole("button", { name: "View full details for E2E Producer Updated" }).click();
    await page.getByRole("dialog").getByRole("button", { name: "Delete record" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: /^Delete$/i }).click();

    await expect(page.getByText("E2E Producer Updated")).toHaveCount(0, { timeout: 10_000 });
    await searchInput.fill("");

    // 5. Analytics drill-down back into Records scoped to society
    await page.getByRole("button", { name: /Visualizations/i }).first().click();
    await expect(page.getByText(/Milk Society Performance Breakdown/i)).toBeVisible({ timeout: 10_000 });
    await page.locator("button", { hasText: "THM-SOC-01" }).first().click();

    await expect(page.getByText(/Members in scope|Member in scope/i)).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText(/THM-SOC-01/i).first()).toBeVisible();

    monitor.assertClean();
  });
});
