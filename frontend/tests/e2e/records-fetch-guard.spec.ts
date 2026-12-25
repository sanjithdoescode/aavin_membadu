import { expect, test } from "@playwright/test";
import { attachErrorMonitor, E2E_ADMIN_PASSWORD, loginViaUi } from "./helpers";

test.describe("Records fetch guard across non-records workspace views", () => {
  test("fires 0 GET /api/records requests across all 7 non-records views and account menu transitions", async ({
    page,
  }) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);
    await page.waitForLoadState("networkidle");

    const recordsRequests: string[] = [];
    const analyticsRequests: string[] = [];

    page.on("request", (req) => {
      if (req.method() !== "GET") return;
      const url = new URL(req.url());
      if (url.pathname === "/api/records") {
        recordsRequests.push(url.pathname + url.search);
      } else if (url.pathname === "/api/analytics") {
        analyticsRequests.push(url.pathname + url.search);
      }
    });

    // Navigate sequentially through all 7 non-records views via the sidebar
    const sidebarTransitions: Array<{ buttonName: RegExp; expectedHeading: RegExp }> = [
      { buttonName: /^Visualizations/i, expectedHeading: /Visualizations/i },
      { buttonName: /^Org & Milk Societies/i, expectedHeading: /Cooperative Hierarchy & Milk Societies/i },
      { buttonName: /^Dynamic Schemes/i, expectedHeading: /Standard & Dynamic Welfare Schemes/i },
      { buttonName: /^Users & RBAC/i, expectedHeading: /Users, Roles & Access Control/i },
      { buttonName: /^30\+ Column Schema/i, expectedHeading: /Cooperative Schema & Societies/i },
      { buttonName: /^New Record Form/i, expectedHeading: /New Member Record/i },
      { buttonName: /^Import Excel/i, expectedHeading: /Consolidate Excel Sheets/i },
    ];

    for (const step of sidebarTransitions) {
      await page.getByRole("button", { name: step.buttonName }).first().click();
      await expect(page.getByRole("heading", { name: step.expectedHeading }).first()).toBeVisible({
        timeout: 10_000,
      });
      await page.waitForTimeout(150);
    }

    expect(analyticsRequests.length, "Expected exactly 1 GET /api/analytics request when opening Visualizations").toBe(
      1,
    );
    expect(
      recordsRequests,
      `Expected 0 GET /api/records requests across 7 non-records sidebar transitions, got ${recordsRequests.length}`,
    ).toEqual([]);

    // Switch between non-records views via the account menu
    const accountTransitions: Array<{ menuLabel: RegExp; expectedHeading: RegExp }> = [
      { menuLabel: /Org & Milk Societies/i, expectedHeading: /Cooperative Hierarchy & Milk Societies/i },
      { menuLabel: /Dynamic Schemes/i, expectedHeading: /Standard & Dynamic Welfare Schemes/i },
      { menuLabel: /Users & RBAC/i, expectedHeading: /Users, Roles & Access Control/i },
      { menuLabel: /30\+ Column Reference/i, expectedHeading: /Cooperative Schema & Societies/i },
    ];

    for (const step of accountTransitions) {
      await page.getByRole("button", { name: /Open account menu for admin/i }).click();
      await page.getByRole("menuitem", { name: step.menuLabel }).click();
      await expect(page.getByRole("heading", { name: step.expectedHeading }).first()).toBeVisible({
        timeout: 10_000,
      });
      await page.waitForTimeout(150);
    }

    expect(
      recordsRequests,
      `Expected 0 GET /api/records requests across account menu transitions, got ${recordsRequests.length}`,
    ).toEqual([]);

    // Return to All Records -> exactly 1 GET /api/records request
    const recordsRespPromise = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: /^All Records/i }).first().click();
    await recordsRespPromise;
    await expect(page.getByText(/Members in scope|Member in scope/i)).toBeVisible({ timeout: 10_000 });
    await page.waitForTimeout(150);
    expect(recordsRequests.length, "Returning to All Records should fire exactly 1 GET /api/records request").toBe(1);

    // Go to a non-records view, then return to a VIEW_CATEGORY_MAP view (Loans & Bonus)
    await page.getByRole("button", { name: /^Visualizations/i }).first().click();
    await expect(page.getByRole("heading", { name: /Visualizations/i }).first()).toBeVisible({ timeout: 10_000 });
    await page.waitForTimeout(150);
    expect(recordsRequests.length, "Switching to Visualizations should not fire GET /api/records").toBe(1);

    const loansRespPromise = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: /^Loans & Bonus/i }).first().click();
    await loansRespPromise;
    await expect(page.getByRole("heading", { name: /Loans & Financial Services/i }).first()).toBeVisible({
      timeout: 10_000,
    });
    await page.waitForTimeout(150);

    expect(recordsRequests.length, "Returning to Loans & Bonus should fire exactly 1 GET /api/records request").toBe(2);
    const loansUrl = new URL(`http://127.0.0.1${recordsRequests[1]}`);
    expect(loansUrl.searchParams.get("category")).toBe("Loans & Financial");

    // Leaving a category records view (activeCategory !== undefined) to a non-records view
    // must also fire 0 GET /api/records requests (guards against reverting isRecordsTableView)
    await page.getByRole("button", { name: /^Visualizations/i }).first().click();
    await expect(page.getByRole("heading", { name: /Visualizations/i }).first()).toBeVisible({ timeout: 10_000 });
    await page.waitForTimeout(150);
    expect(
      recordsRequests.length,
      "Leaving Loans & Bonus for Visualizations should fire 0 GET /api/records requests",
    ).toBe(2);
    await expect(page.getByText(/Lactating Herd/i)).toBeVisible();

    monitor.assertClean();
  });

  test("aborts in-flight GET /api/records when leaving a records view without error toast or stuck loading", async ({
    page,
  }) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);
    await page.waitForLoadState("networkidle");

    let delayNextRecords = true;
    let releaseDelayedFetch: (() => void) | null = null;
    let abortedRequestCount = 0;

    page.on("requestfailed", (req) => {
      if (req.method() === "GET" && new URL(req.url()).pathname === "/api/records") {
        abortedRequestCount += 1;
      }
    });

    await page.route("**/api/records*", async (route) => {
      if (route.request().method() === "GET" && delayNextRecords) {
        delayNextRecords = false;
        await new Promise<void>((resolve) => {
          releaseDelayedFetch = resolve;
          setTimeout(resolve, 4_000);
        });
      }
      try {
        await route.continue();
      } catch {
        // Request may already be aborted by client navigation
      }
    });

    // Trigger an in-flight GET /api/records by switching to a category view
    const delayedRequestPromise = page.waitForRequest(
      (req) => req.method() === "GET" && new URL(req.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: /^Feed & Fodder/i }).first().click();
    await delayedRequestPromise;

    // Immediately leave the records view before the request resolves
    let requestsAfterLeave = 0;
    const onRequestAfterLeave = (req: { method: () => string; url: () => string }) => {
      if (req.method() === "GET" && new URL(req.url()).pathname === "/api/records") {
        requestsAfterLeave += 1;
      }
    };
    page.on("request", onRequestAfterLeave);

    await page.getByRole("button", { name: /^30\+ Column Schema/i }).first().click();
    await expect(page.getByRole("heading", { name: /Cooperative Schema & Societies/i }).first()).toBeVisible({
      timeout: 10_000,
    });

    releaseDelayedFetch?.();
    await page.waitForTimeout(200);
    page.off("request", onRequestAfterLeave);

    expect(abortedRequestCount).toBeGreaterThanOrEqual(1);
    expect(requestsAfterLeave, "Leaving a records view should not fire a replacement GET /api/records").toBe(0);
    await expect(page.getByRole("status")).not.toContainText(/Failed to load records|Abort/i);

    // Returning to All Records should load cleanly with no stuck loading state
    const returnResp = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: /^All Records/i }).first().click();
    await returnResp;
    await expect(page.getByText(/Members in scope|Member in scope/i)).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText(/Loading .* records from MongoDB/i)).toHaveCount(0);
    await expect(page.getByText(/Refreshing\.\.\./i)).toHaveCount(0);

    monitor.assertClean();
  });

  test("sends include_summary=false on table navigation and include_summary=true on scope change and mutation", async ({
    page,
  }) => {
    const monitor = attachErrorMonitor(page);

    const recordCalls: Array<{ search: string; includeSummary: string | null; hasSummaryInBody: boolean }> = [];
    page.on("response", async (res) => {
      if (res.request().method() !== "GET") return;
      const url = new URL(res.url());
      if (url.pathname !== "/api/records") return;
      try {
        const body = (await res.json()) as Record<string, unknown>;
        recordCalls.push({
          search: url.search,
          includeSummary: url.searchParams.get("include_summary"),
          hasSummaryInBody: "summary" in body,
        });
      } catch {
        // Ignore aborted or non-JSON responses
      }
    });

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);
    await page.waitForLoadState("networkidle");

    expect(recordCalls.length).toBeGreaterThanOrEqual(1);
    const initialCall = recordCalls[recordCalls.length - 1];
    expect(initialCall.includeSummary).toBe("true");
    expect(initialCall.hasSummaryInBody).toBe(true);

    const beforeNavCount = recordCalls.length;

    // 1. Page size / pagination change -> include_summary=false
    const limitResp = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: /Rows/i }).click();
    await page.getByRole("menuitemradio", { name: "10 / page" }).click();
    await limitResp;

    const nextPageResp = page.waitForResponse(
      (res) => res.request().method() === "GET" && new URL(res.url()).pathname === "/api/records",
    );
    await page.getByRole("button", { name: "Next page" }).click();
    await nextPageResp;

    // 2. Search change -> include_summary=false
    const searchResp = page.waitForResponse(
      (res) =>
        res.request().method() === "GET" &&
        new URL(res.url()).pathname === "/api/records" &&
        new URL(res.url()).searchParams.get("search") === "Karuppasamy",
    );
    const searchInput = page.getByPlaceholder("Filter name, ID, society...");
    await searchInput.fill("Karuppasamy");
    await searchResp;

    // 3. Clear search -> include_summary=false
    const clearResp = page.waitForResponse(
      (res) =>
        res.request().method() === "GET" &&
        new URL(res.url()).pathname === "/api/records" &&
        !new URL(res.url()).searchParams.has("search"),
    );
    await searchInput.fill("");
    await clearResp;

    // All navigation calls within the same scope should omit summary
    const navCalls = recordCalls.slice(beforeNavCount);
    expect(navCalls.length).toBeGreaterThanOrEqual(4);
    for (const call of navCalls) {
      expect(call.includeSummary, `Expected include_summary=false for ${call.search}`).toBe("false");
      expect(call.hasSummaryInBody, `Expected omitted summary body for ${call.search}`).toBe(false);
    }

    // KPI summary tiles and society switcher remain intact
    await expect(page.getByRole("button", { name: /All Societies \(15\)/i })).toBeVisible();

    // 4. Create record mutation -> include_summary=true
    await page.getByRole("button", { name: "New record", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await dialog.getByLabel(/Member Number/i).fill("E2E-SUM-01");
    await dialog.getByLabel(/Member Name/i).fill("E2E Summary Check");
    await dialog.getByLabel(/Quantity of Milk Poured/i).fill("18.5");

    const postMutationResp = page.waitForResponse(
      (res) =>
        res.request().method() === "GET" &&
        new URL(res.url()).pathname === "/api/records" &&
        new URL(res.url()).searchParams.get("include_summary") === "true",
    );
    await dialog.getByRole("button", { name: /^Save Record$/i }).first().click();
    await postMutationResp;
    await expect(dialog).toBeHidden({ timeout: 10_000 });

    const lastCall = recordCalls[recordCalls.length - 1];
    expect(lastCall.includeSummary).toBe("true");
    expect(lastCall.hasSummaryInBody).toBe(true);

    monitor.assertClean();
  });
});
