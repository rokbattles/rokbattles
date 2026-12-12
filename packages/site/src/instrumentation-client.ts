import { reportUrlKeys } from "@/lib/report-url-keys";

try {
  if (window.localStorage.getItem("__rokb_landing") === null) {
    window.localStorage.setItem("__rokb_landing", "true");

    // Shared report lists must keep their filters and cursors on a first visit.
    const search = new URLSearchParams(window.location.search);
    if (
      window.location.pathname === "/" &&
      !Object.values(reportUrlKeys).some((key) => search.has(key))
    ) {
      window.location.replace("/home");
    }
  }
} catch {}
