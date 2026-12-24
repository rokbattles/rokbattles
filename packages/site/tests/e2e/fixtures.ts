import { test as base } from "@playwright/test";

export { expect } from "@playwright/test";

export const test = base.extend({
  context: async ({ context, baseURL }, use) => {
    // Block third-party images, API rewrites and prefetches outside the docs.
    await context.route("**/*", (route) => {
      const { origin, pathname } = new URL(route.request().url());
      if (origin === baseURL && /^\/(docs(\/|$)|_next\/static\/|icon\.svg$)/.test(pathname)) {
        return route.continue();
      }
      return route.abort();
    });
    await use(context);
  },
});
