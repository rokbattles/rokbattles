# Incremental instant navigation

At `3d069981`, Next 16.5.2 already runs with Cache Components and partial prefetching.
Keep both settings unchanged. The next step is to remove blocking work one segment at a time.
No React Compiler changes are needed.

In this version, `instant = false` allows a segment to block. It neither forces dynamic
rendering nor disables prefetching. Removing it restores default page validation in
development. Use `instant = true` on layouts to explicitly check them. A successful
build alone cannot establish instant navigation. See the installed Next docs under
`dist/docs/app`, especially `guides/migrating-to-cache-components.md` and
`api-reference/config/next-config-js/partialPrefetching.md`.

Default links prefetch a reusable route shell. URL-specific data normally waits for
navigation. Cookies and headers can contribute **session-specific** shell data in the
client. Never assume a prefetch response is public. Keep existing disabled prefetches
(including auth and high-fanout links). No explicit full prefetches or segment prefetch
overrides were found. Avoid requesting extra URL-specific work per link without measuring it.

## Inventory under src/app

56 of 57 pages and seven of eight layouts export `instant = false`. Only the rewind pair
omits it. No explicit runtime, dynamic, fetchCache or revalidate overrides were found.

| Group and page count | Reads and boundaries |
| --- | --- |
| Marketing (8) | Public root and docs layouts. `/home`, `/legal`, `/docs`, quick-start and migrating-report-managers use local content. Installation and legal slug pages generate static params and await params in metadata and content. Preserve unknown-slug 404s. DNS check awaits `connection()` for runtime availability. |
| Legacy public-facing (16) | All inherit the personalized root below. Report list and detail, Olympian Arena list and detail, Territory Lab, seven Loot Explorer pages and four Combat Lab pages. Detail IDs and six loot filter pages need URL boundaries. Strange Incidents skips the server filter parser. Combat previews read search params and forward the client IP for rate limiting. Keep previews uncached. Rankings and report client requests need separate loading and freshness tests. |
| Legacy restricted (29) | 23 account pages including 18 governor-gated pages and five settings pages, four developer app pages, admin applications and creator overlay. Settings and developer detail layouts also gate access. Keep authorization, redirects, app ownership, pagination and governor selection request-specific. |
| OAuth (1) and overlay (2) | Separate root layouts. Consent depends on request query, browser cookie, sid and client IP. Overlay ID is a capability, including on the test page that fetches settings. Preserve no-store, referrer and framing protections. Exclude from speculative warming. |
| Rewind (1) | Independent layout and 2026 page. Use as a regression check. |

The legacy layout awaits `getCurrentUser()` before rendering HTML. It forwards sid to
`/v1/auth/me` with no-store and supplies user and claimed governors to client providers.
Even anonymous-looking pages share that path. Keep the entire provider initialization
request-scoped. React `cache` in `lib/(app)/authorized-apps.ts` deduplicates within a render.
Never move these reads, headers, credentials or user-derived props into a shared cache.

Outside pages, geolocation GET reads CF-IPCountry and lacks an explicit no-store header.
Verify consent isolation across countries and add private no-store separately. DNS POST
uses a nonce and server secret with no-store. Bypass shared caching for both, proxy and
discovery rewrites pending separate response audits. Check sitemap generation independently
because it reads the current date. Robots and icons have no session dependency.

## Pilot evidence

An isolated production build copied the DNS page, marketing and docs layouts and their
components, omitting Google font loading and unrelated routes. It used the locked dependencies
and the same two cache settings without React Compiler. Moving only the availability check
(`connection()` and the secret presence test) into an async child under Suspense and removing
the page opt-out changed dynamic output to partial prerendering. The shell contained the
instructions and a neutral fallback. Keep the actual probe behind a user action.

With the secret absent and then synthetic, replay signed out → A → B → signed out against
`next start`. Verify both sessions separately via `getCurrentUser` against a loopback stub.
The page made zero auth calls. HTML and full RSC stayed private/no-store. Tree and page
segment prefetches returned `s-maxage=31536000`. The page segment was identical across
sessions within each run, with neither resolved state. No response exposed fixture markers
or set cookies. Uncompressed HTML grew by 2,878 bytes in both states. This tests origin
responses, not browser reuse, proxy behavior or a latency win.

## Proposed independent PRs

1. Validate static marketing pages first, then shared layouts separately. Check dev insights,
   production build output and navigations within docs. Test hard loads across root layouts.
2. Try the DNS boundary above in its own PR. Separately test slug boundaries around the
   smallest URL-dependent subtree, checking metadata, direct links and invalid slugs.
3. Before migrating legacy pages, test a neutral shell with the personalized providers
   inside Suspense. Keep protected children behind their guards. Reject any change that
   streams protected content or changes required redirect/status behavior. Verify sign-out,
   account switch, governor switch, back navigation and refresh with synthetic identities.
4. Move one public filter or detail read at a time behind a useful fallback. Keep restricted
   routes opted out until independently reviewed. There is no explicit ISR interval, shared
   `use cache` scope or application tag invalidation today. Keep bundled content build-bound.
   Only consider `cacheLife` and `cacheTag` for proven public data with bounded keys, a
   freshness budget and tested invalidation across replicas. Never cache failures or sessions.

For each PR compare cold and warm production-mode runs with identical network conditions.
Record p50/p95 click-to-shell and click-to-ready, first byte, RSC bytes, unused prefetches
and backend calls per navigation. Check that the shell arrives before a delayed child.
Verify the proxy honors `X-Accel-Buffering: no`, preserves Next's Vary headers, RSC and
router headers and the `_rsc` query. Default to bypassing shared HTML and Flight caching
until variant separation is demonstrated. Never log raw cookies, IDs or query strings.

After review, canary one change at a time. Halt for any identity mix-up, incorrect status,
stale consent, buffering or material latency/request regression. Revert that PR to restore
the previous boundary and opt-out. For a cache leak, bypass and purge affected variants
immediately and invalidate stale client state before resuming.
