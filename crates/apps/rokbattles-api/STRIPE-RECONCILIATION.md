# Pro reconciliation experiment

Test-only Rust worker and auth projection. Run `cargo test -p rokbattles-api --lib stripe_reconcile`. Append `-- --include-ignored` with disposable MongoDB on 127.0.0.1 port 37018. The fixture creates and drops a uniquely named database, serves synthetic Stripe REST responses on loopback and exercises the real auth repository.

## Invariants

- Resolve only a pre-existing unique `users.stripeCustomer` link. Require a unique sparse index before connecting the consumer. Missing links retry, then park. Never create a user, match email or update `users.roles`.
- Every `stripeEvents` job is a signal to read the customer's subscriptions, including the latest invoice. Neither event type, event timestamp, Checkout redirect nor an isolated subscription object grants Pro. Use the same two server-approved recurring Price IDs as Checkout. Verify the proposed `2026-12-16.endive` response shape before connecting a provider.
- Claim due work with an atomic lease. Increment the account revision before reading Stripe. Only that revision can write the result. A newer read fences stale writes even when two events arrive in the same second. Retrying after a crash between account update and job completion safely repeats the read.
- Read the effective Premium role from the union of stored roles and `stripePro` at authentication time. Removing the billing source never removes a manual grant.

## State decisions under test

| Current snapshot | Treatment |
| --- | --- |
| Active, paid latest invoice, positive payment, matching customer, subscription, price and current line period | Grant the Stripe source, including a scheduled end-of-period cancellation until it takes effect |
| Incomplete or active without confirmed matching payment | Pending, no Stripe grant |
| Canceled, unpaid, expired incomplete or no qualifying subscription | Remove only the Stripe source |
| Past due, paused, trialing, unknown state or truncated subscription list | Preserve prior access and mark for review. No new grant from this state |
| Refund or dispute | Resolve a charge if needed. Persist a review flag that blocks new grants across subsequent events. Never automatically reverse access solely because of a financial event. Terminal cancellation still removes the Stripe source |

One qualifying paid subscription suffices if another ends. [Stripe subscription webhooks](https://docs.stripe.com/billing/subscriptions/webhooks) and [subscription lifecycle](https://docs.stripe.com/billing/subscriptions/overview) describe the external signals. Decide dunning, trials, zero-value invoices, discounts, refunds, disputes and reinstatement before launch. Review is an operational stop in this experiment, not an approved grace period.

## Operations before rollout

Schedule the worker and periodic customer reconciliation for missed events. Provision durable writes and a due-time index. Monitor oldest due date, attempt count and review backlog without logging payloads or identifiers. The loopback client bounds response size and latency. A process crash releases work after 30 seconds. Processing failures back off exponentially and park at ten attempts. Investigate parked records, reconcile account ownership and current provider state, then requeue by resetting attempts and setting nextAttempt to the current BSON date. Clear financial review only with an approved decision and increment the revision to fence outstanding work. Retain completed event IDs for deduplication. Add full pagination and validate recovery in a separately authorized environment before deployment.
