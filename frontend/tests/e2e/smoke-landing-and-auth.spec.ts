import { expect, test } from "@playwright/test";
import {
  attachErrorMonitor,
  E2E_ADMIN_PASSWORD,
  E2E_VILLAGE_PASSWORD,
  loginViaUi,
} from "./helpers";

test.describe("Landing pages, security hygiene & authentication", () => {
  test("renders public landing routes with zero console/page errors and no password leaks", async ({ page }) => {
    const monitor = attachErrorMonitor(page);

    for (const route of ["/", "/about", "/contact", "/login"]) {
      await page.goto(route);
      await page.waitForLoadState("networkidle");

      const bodyText = await page.locator("body").innerText();
      const html = await page.content();

      expect(bodyText.length).toBeGreaterThan(40);
      expect(bodyText).not.toContain(E2E_ADMIN_PASSWORD);
      expect(bodyText).not.toContain(E2E_VILLAGE_PASSWORD);
      expect(html).not.toContain(E2E_ADMIN_PASSWORD);
      expect(html).not.toContain(E2E_VILLAGE_PASSWORD);
    }

    await expect(page.getByRole("heading", { name: /Portal Sign In/i })).toBeVisible();
    monitor.assertClean();
  });

  test("enforces login rate limiting after repeated invalid attempts", async ({ page }) => {
    const monitor = attachErrorMonitor(page, { ignoreHttpStatuses: [401, 429] });

    await page.goto("/login");
    await page.locator("#village-login-id").fill("melur");
    await page.locator("#village-password").fill("WrongPassword#999");

    const submitBtn = page.getByRole("button", { name: /Sign In to Workspace/i });
    const alertBox = page.getByRole("alert");

    for (let i = 0; i < 5; i += 1) {
      await submitBtn.click();
      await expect(alertBox).toContainText(/Invalid login ID or password/i);
    }

    await submitBtn.click();
    await expect(alertBox).toContainText(/Too many failed login attempts/i);

    monitor.assertClean();
  });

  test("supports valid village user login, sign-out, and admin login", async ({ page }) => {
    const monitor = attachErrorMonitor(page);

    await loginViaUi(page, "thirumanagalam", E2E_VILLAGE_PASSWORD);
    await expect(page.getByText(/Thirumanagalam/i).first()).toBeVisible();

    await page.getByRole("button", { name: /Open account menu for thirumanagalam/i }).click();
    await page.getByRole("menuitem", { name: /Sign out/i }).click();
    await expect(page.getByRole("heading", { name: /Portal Sign In/i })).toBeVisible();

    await loginViaUi(page, "admin", E2E_ADMIN_PASSWORD);
    await expect(page.getByRole("button", { name: "All 5 Villages", exact: true })).toBeVisible();

    monitor.assertClean();
  });
});
