import { expect, test, type Page } from "@playwright/test";

const API = process.env.E2E_API_URL ?? "http://localhost:8010/api/v1";
const ORIGIN = new URL(process.env.E2E_BASE_URL ?? "http://localhost:3010").origin;
const ADMIN_EMAIL = process.env.E2E_ADMIN_EMAIL ?? "admin@skyline.local";
const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD ?? "Admin123!";

async function signIn(page: Page, email = ADMIN_EMAIL, password = ADMIN_PASSWORD) {
  await page.goto("/login");
  await page.getByLabel(/email/i).fill(email);
  await page.getByLabel(/password/i).fill(password);
  await page.getByRole("button", { name: /sign in/i }).click();
}

test("anonymous visitor is sent to the login page", async ({ page }) => {
  await page.goto("/overview");
  await expect(page).toHaveURL(/\/login/, { timeout: 15_000 });
  await expect(page.getByRole("button", { name: /sign in/i })).toBeVisible();
});

test("login stores HttpOnly cookies, never tokens in JS storage", async ({ page, context }) => {
  const loginResponse = page.waitForResponse(
    (r) => r.url().endsWith("/auth/login") && r.request().method() === "POST",
  );
  await signIn(page);
  const body = await (await loginResponse).json();
  // Browser mode: tokens must not be in the JSON body.
  expect(body?.data?.access_token).toBeUndefined();
  expect(body?.data?.refresh_token).toBeUndefined();

  await expect(page).toHaveURL(/\/overview/, { timeout: 20_000 });
  await expect(page.getByRole("link", { name: /overview/i }).first()).toBeVisible();

  // Both session cookies are HttpOnly; document.cookie cannot see them.
  const cookies = await context.cookies();
  const access = cookies.find((c) => c.name === "aero_access");
  const refresh = cookies.find((c) => c.name === "aero_refresh");
  expect(access?.httpOnly).toBe(true);
  expect(refresh?.httpOnly).toBe(true);
  expect(access?.path).toBe("/");
  expect(refresh?.path).toBe("/api/v1/auth");

  const jsCookies = await page.evaluate(() => document.cookie);
  expect(jsCookies).not.toContain("aero_access");
  expect(jsCookies).not.toContain("aero_refresh");
  const local = await page.evaluate(() => ({ ...localStorage }));
  expect(JSON.stringify(local)).not.toMatch(/access_token|refresh_token/);
});

test("cookie session survives a full page reload", async ({ page }) => {
  await signIn(page);
  await expect(page).toHaveURL(/\/overview/, { timeout: 20_000 });
  await page.reload();
  await expect(page).toHaveURL(/\/overview/, { timeout: 20_000 });
  await expect(page.getByRole("link", { name: /overview/i }).first()).toBeVisible();
});

test("cookie-authenticated writes from a foreign origin are rejected", async ({ page }) => {
  await signIn(page);
  await expect(page).toHaveURL(/\/overview/, { timeout: 20_000 });

  // Same cookies (page.request shares the browser context), hostile Origin.
  const evil = await page.request.post(`${API}/missions`, {
    headers: { origin: "http://evil.example" },
    data: { name: "csrf-probe" },
  });
  expect(evil.status()).toBe(403);

  // And a normal same-site request is not blocked by the CSRF guard.
  const ok = await page.request.post(`${API}/auth/refresh`, {
    headers: { origin: ORIGIN },
  });
  expect(ok.status()).toBe(200);
});

test("sign-out clears the session and protects the app again", async ({ page }) => {
  await signIn(page);
  await expect(page).toHaveURL(/\/overview/, { timeout: 20_000 });

  const logout = await page.request.post(`${API}/auth/logout`, {
    headers: { origin: ORIGIN },
  });
  expect(logout.status()).toBe(200);

  await page.goto("/overview");
  await expect(page).toHaveURL(/\/login/, { timeout: 15_000 });
});

test("invalid credentials show an error and keep the visitor out", async ({ page }) => {
  await signIn(page, ADMIN_EMAIL, "definitely-not-the-password");
  await expect(page).toHaveURL(/\/login/, { timeout: 15_000 });
  await expect(page.getByText(/unauthorized|invalid|failed/i).first()).toBeVisible();
});
