import { expect, test } from "./fixtures";

test("read an installation guide and return to the documentation overview", async ({ page }) => {
  await page.goto("/docs");
  const overview = page.getByRole("heading", { level: 1, name: "Get started with ROK Battles" });
  await expect(overview).toBeVisible();

  const navigation = page.getByRole("navigation", { name: "Documentation" });
  const windows = navigation.getByRole("link", { name: "Windows" });
  await windows.click();
  await expect(page).toHaveURL("/docs/installation/windows");
  await expect(page.getByRole("heading", { level: 1, name: "Install on Windows" })).toBeVisible();
  await expect(windows).toHaveAttribute("aria-current", "page");

  await page.goBack();
  await expect(page).toHaveURL("/docs");
  await expect(overview).toBeVisible();
  await expect(navigation.getByRole("link", { name: "Overview" })).toHaveAttribute(
    "aria-current",
    "page"
  );
});

test("an unknown installation guide shows the not-found page", async ({ page }) => {
  const response = await page.goto("/docs/installation/unknown-platform");
  expect(response?.status()).toBe(404);
  await expect(page.getByRole("heading", { name: "404" })).toBeVisible();
});
