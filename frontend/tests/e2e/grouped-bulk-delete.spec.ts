import { expect, test } from "@playwright/test";
import { attachErrorMonitor, E2E_ADMIN_PASSWORD, loginViaUi } from "./helpers";

test.describe("Grouped multi-village bulk delete", () => {
  test("sends a single grouped POST /api/records/bulk-delete request across villages, clears selection, and refreshes", async ({
    page,
  }) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);
    await page.waitForLoadState("networkidle");

    // Create two test records in two different villages via the authenticated API
    const token = await page.evaluate(() => window.localStorage.getItem("aavin_membadu_token"));
    expect(token, "Expected auth token in localStorage after login").toBeTruthy();

    const schemaRes = await page.request.get("/api/schema");
    expect(schemaRes.ok()).toBeTruthy();
    const schema = (await schemaRes.json()) as {
      villages: Array<{ id: string }>;
    };
    expect(schema.villages.length).toBeGreaterThanOrEqual(2);
    const v1 = schema.villages[0].id;
    const v2 = schema.villages[1].id;

    const createOne = async (villageId: string, num: string, name: string) => {
      const res = await page.request.post("/api/records", {
        headers: { Authorization: `Bearer ${token}` },
        data: {
          village_id: villageId,
          sl_no: 9501,
          member_number: num,
          member_name: name,
          milk_quantity_liters: 15.5,
          milch_animals_in_milk: 2,
          milch_animals_dry: 0,
        },
      });
      expect(res.status(), `Failed to create test record in ${villageId}`).toBe(201);
      return (await res.json()) as { id: string; village_id: string };
    };

    const rec1 = await createOne(v1, "GRP-DEL-E2E-1", "GRP-DEL-E2E One");
    const rec2 = await createOne(v2, "GRP-DEL-E2E-2", "GRP-DEL-E2E Two");

    // Search so both cross-village records are visible together in All Villages view
    const searchInput = page.getByPlaceholder("Filter name, ID, society...");
    await searchInput.fill("GRP-DEL-E2E");
    await expect(page.getByText("GRP-DEL-E2E One").first()).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText("GRP-DEL-E2E Two").first()).toBeVisible({ timeout: 10_000 });

    // Select both records across the two villages
    await page.getByLabel("Select GRP-DEL-E2E One").click();
    await page.getByLabel("Select GRP-DEL-E2E Two").click();

    // Verify floating selection bar appears
    const clearSelectionBtn = page.getByRole("button", { name: "Clear selection" });
    await expect(clearSelectionBtn).toBeVisible();

    // Open bulk delete confirmation dialog
    await page.getByRole("button", { name: /^Delete$/i }).click();
    const alertDialog = page.getByRole("alertdialog");
    await expect(alertDialog).toBeVisible();
    await expect(alertDialog.getByText(/Delete 2 member records\?/i)).toBeVisible();

    if (process.env.CAPTURE_E2E_SCREENSHOT) {
      await page.screenshot({ path: process.env.CAPTURE_E2E_SCREENSHOT, fullPage: false });
    }

    // Track all POST /api/records/bulk-delete requests and subsequent GET /api/records refresh
    const bulkDeletePayloads: Array<{ batches?: Array<{ village_id: string; ids: string[] }> }> = [];
    let refreshSeen = false;

    page.on("request", (req) => {
      const url = new URL(req.url());
      if (req.method() === "POST" && url.pathname === "/api/records/bulk-delete") {
        bulkDeletePayloads.push(req.postDataJSON() as { batches?: Array<{ village_id: string; ids: string[] }> });
      } else if (req.method() === "GET" && url.pathname === "/api/records" && bulkDeletePayloads.length > 0) {
        refreshSeen = true;
      }
    });

    const bulkRespPromise = page.waitForResponse(
      (res) => res.request().method() === "POST" && new URL(res.url()).pathname === "/api/records/bulk-delete",
    );
    const refreshRespPromise = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );

    await alertDialog.getByRole("button", { name: /^Delete$/i }).click();

    const bulkResp = await bulkRespPromise;
    expect(bulkResp.status()).toBe(200);
    const bulkJson = (await bulkResp.json()) as { deleted_count: number };
    expect(bulkJson.deleted_count).toBe(2);

    await refreshRespPromise;

    // Assert exactly 1 grouped HTTP request was sent with both villages
    expect(bulkDeletePayloads.length, "Expected exactly 1 grouped POST /api/records/bulk-delete request").toBe(1);
    const batches = bulkDeletePayloads[0].batches ?? [];
    expect(batches).toHaveLength(2);
    const batchMap = new Map(batches.map((b) => [b.village_id, b.ids]));
    expect(batchMap.get(v1)).toEqual([rec1.id]);
    expect(batchMap.get(v2)).toEqual([rec2.id]);

    // Selection cleared and records removed after refresh
    await expect(clearSelectionBtn).toBeHidden({ timeout: 10_000 });
    await expect(page.getByText("GRP-DEL-E2E One")).toHaveCount(0, { timeout: 10_000 });
    await expect(page.getByText("GRP-DEL-E2E Two")).toHaveCount(0, { timeout: 10_000 });
    expect(refreshSeen).toBe(true);

    monitor.assertClean();
  });
});
