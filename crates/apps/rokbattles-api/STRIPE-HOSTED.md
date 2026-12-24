# Hosted Pro sessions

This is a test-only integration. No production router, credential loader, live mode switch, catalog, or Stripe writes. The client uses loopback, disables redirects and proxies, limits response bytes, and sends the proposed `2026-12-16.endive` version to a synthetic HTTP fixture. Verify compatibility with the selected account and webhook version in a separate authorized test before launch.

Run `cargo test -p rokbattles-api --lib routes::auth::billing`. With a disposable MongoDB on 127.0.0.1 port 37018, append `-- --include-ignored` to exercise authenticated Axum requests, two independent API instances and a fake provider. The test creates and drops a uniquely named database.

## Browser contract

- GET `/v1/billing` returns `state` (inactive, pending, active or review), effective `pro`, `portal` availability, and `resume` (monthly, annual or null). Ignore redirect query parameters. Only the separate billing worker may change access.
- POST `/v1/billing/session` accepts JSON with exactly one `action` (monthly, annual or portal). Use a session cookie and an exact configured Origin. The server owns both recurring Price IDs, the quantity and all return URLs. It returns a no-store JSON object containing only the hosted URL. Never log the response.
- Persist the customer on the authenticated account with a unique sparse index. Never attach by email. The account document identity keys customer creation. Persist a distinct reservation before calling Checkout. Store the Session ID, never its hosted URL. Re-read Checkout and its expanded subscription before resuming. Only an open session for the expected test customer can supply a URL. If creation timed out, retry the reserved key and expiry, then retrieve current state even when the create response was cached.
- A completed session awaiting confirmation shows pending. An expired session or a completed session with a matching canceled or incomplete-expired subscription permits a new key. Replace only the reservation that was checked, so late cancellation responses cannot discard a newer session. Any nonterminal subscription or incomplete list blocks another purchase. A fresh portal session is created for each explicit management action.

## Launch decisions

Review [SaaS subscriptions](https://docs.stripe.com/get-started/use-cases/saas-subscriptions), [idempotency](https://docs.stripe.com/api/idempotent_requests), [hosted portal](https://docs.stripe.com/customer-management/integrate-customer-portal) and [Managed Payments](https://docs.stripe.com/payments/managed-payments).

Choose a merchant model before connecting Stripe. Standard Billing leaves the business responsible for assessing tax obligations, registration, collection, filing and remittance. For Managed Payments confirm eligibility, seller coverage, supported products, taxes handled by the merchant of record, and remaining business obligations. No tax automation or payment-method list is sent here. Verify plan currency, interval, tax treatment, portal cancellation and switching settings against an approved catalog. Planning prices are not API inputs.

Before any rollout, align allowed origins and redirects, enforce rate limits and protected credentials, reconcile ambiguous customer writes outside Stripe's idempotency window, and define how account deletion interacts with active subscriptions. Validate the full signed webhook and retry path before accepting checkouts. Never enable the hosted routes alone.
