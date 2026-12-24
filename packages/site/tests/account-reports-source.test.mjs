import assert from "node:assert/strict";
import { test } from "node:test";
import { accountReportLinkFrom, battleReportLinks } from "../src/lib/account-reports-source.ts";

test("a report link keeps the current account list, filters and pagination", () => {
  const reportHref = battleReportLinks("/account/rallies", "?type=kvk&after=a%2Bb&from=reports");
  const url = new URL(reportHref("mail/1"), "https://example.test");

  assert.equal(url.pathname, "/report/mail%2F1");
  assert.equal(url.searchParams.get("type"), "kvk");
  assert.equal(url.searchParams.get("after"), "a+b");
  assert.equal(accountReportLinkFrom(url.searchParams.get("from"))?.href, "/account/rallies");
});
