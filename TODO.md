# SchoolOrbit Technical Backlog

This file is the single active backlog for verified, unfinished technical work that spans services. It records what remains to be improved without replacing [`.rules`](./.rules), executable contracts, migrations, tests, or operational procedures.

## Maintenance Rules

- Work in priority order unless an incident or user-facing failure requires otherwise.
- Re-read [`.rules`](./.rules) and revalidate the referenced implementation before starting an item; this backlog records findings, not immutable runtime truth.
- Split the selected item into the smallest coherent change with its own tests and review.
- Never edit an applied migration. Add a new sequential migration for every database change.
- Never copy secrets, credentials, national IDs, database URLs, production data, or raw private payloads into this file.
- Keep only unfinished work here. Remove an item after its pull request records the implementation, verification, rollout, and any follow-up work.
- Update [Testing](./docs/TESTING.md) or [Operations](./docs/OPERATIONS.md) only when a durable command or procedure changes.

## P0 — Security and Privacy Blockers

- [ ] **SEC-001: Remove plaintext national IDs from control-plane admin authentication.**
  - Replace plaintext storage and lookup introduced by [admin migration 002](./backend-admin/migrations/002_create_admin_users.sql) with a username/email identity or encrypted value plus a keyed blind index.
  - Use new forward migrations with dual-read/dual-write, audited backfill, count verification, and a later plaintext-column removal. Do not edit applied migrations.
  - Ensure JWT claims, API responses, errors, logs, fixtures, and CLI output contain no national ID.
  - Done when plaintext values and lookup paths are gone, migration/backfill tests pass, and existing admins can authenticate through the replacement flow.

- [ ] **SEC-002: Retire fixed bootstrap credentials and unsafe database utilities.**
  - Rotate or disable credentials introduced by [admin migration 005](./backend-admin/migrations/005_seed_admin_user.sql) without recording their values.
  - Replace fixed credentials with an expiring, single-use bootstrap or invite flow that forces the administrator to set a password.
  - Keep destructive repair/reset utilities out of production artifacts and require explicit safeguards for intentional use.
  - Done when no reusable credential is committed or printed and existing affected accounts have a documented reset path.

- [ ] **SEC-003: Remove tenant database credentials from API contracts and storage exposure.**
  - Replace serialization of the full [school model](./backend-admin/src/models/school.rs) with explicit public and internal DTOs that exclude `db_connection_string` by default.
  - Split internal endpoints by caller so deployment/status consumers receive only the fields they need.
  - Prefer a secret-provider reference or envelope-encrypted credential with rotation support over plaintext storage.
  - Add contract tests that fail if credential-like fields reach public responses, errors, or logs.

- [ ] **SEC-004: Protect privileged admin migration endpoints and internal secrets.**
  - Require an authenticated administrator and exact permission on the frontend-admin migration proxy routes under [frontend-admin migration APIs](./frontend-admin/src/routes/api/migration).
  - Add service identity, rate limiting, immutable audit events, and network restrictions for internal migration operations.
  - Move internal secrets out of tracked configuration and fail deployment when required values are missing or placeholders.
  - Done when anonymous callers cannot read migration status or trigger migrations in direct and reverse-proxy tests.

- [ ] **SEC-006: Stop persisting credentials and personal identifiers in browser storage.**
  - Remove full-form local storage from [staff creation](./frontend-school/src/routes/%28app%29/staff/manage/new/+page.svelte).
  - Remove national ID and birth date session storage from the [public application status flow](./frontend-school/src/routes/%28public%29/apply/status/+page.svelte).
  - Replace resumable sensitive workflows with an opaque, expiring server-side token or secure HttpOnly cookie.
  - Done when a browser-storage inspection after each workflow contains no password, national ID, birth date, or private document identifier.

- [ ] **SEC-007: Replace predictable student and guardian passwords.**
  - Remove password derivation from student codes and phone numbers in the [admission application service](./backend-school/crates/school-admission/src/services/application_service.rs).
  - Use random, expiring, single-use activation tokens and require the user to set a policy-compliant password.
  - Force a safe reset for existing accounts created by predictable schemes.
  - Add rate limiting, progressive delay or lockout, enumeration-resistant errors, and MFA for control-plane administrators.
  - Done when no account type receives a deterministic initial password and reset/revocation tests pass.


## P1 — Identity, Data Integrity, and Durable Operations

- [ ] **AUTH-002: Harden explicit current-user profile PII access.**
  - Default `/api/auth/me` minimization is complete; do not re-plan personal fields or permissions into that bootstrap response.
  - Review `/api/auth/me/profile` as the explicit PII boundary and return only fields required by the profile workflow.
  - Guard profile PII with exact permissions, resource policy, immutable audit logging, and step-up authentication where appropriate.
  - Fail closed and redact when encrypted-field decryption fails; never return ciphertext as user data.

- [ ] **ADM-001: Replace repeated national-ID-plus-birth-date admission access with a portal session.**
  - After throttled verification or OTP, issue a short-lived opaque session for read, update, confirm, upload, and delete operations.
  - Add masked default responses plus separate admission PII view/export permissions.
  - Use one Bangkok-time round-state policy for visibility, application windows, submission, editing, and result publication.

- [ ] **ADM-002: Add applicant privacy, retention, and guardian accountability.**
  - Record versioned privacy-notice receipt, purpose/legal basis, guardian identity where required, retention deadline, and deletion/legal-hold state before an applicant has a normal user account.
  - Keep consent separate from other lawful bases and obtain DPO/legal review before claiming compliance.
  - Ensure admission audit events redact identifiers and private document metadata.

- [ ] **ADM-003: Make enrollment transaction-safe and idempotent.**
  - Replace `MAX + 1` student-code generation with a sequence or locked counter.
  - Lock or compare-and-swap the application state so concurrent retries cannot enroll twice.
  - Stop swallowing critical database errors and add an idempotency key for enrollment side effects.
  - Verify parent identity before linking an existing account by a shared or reused phone number.

- [ ] **ADM-004: Correct admission round ordering and state constraints.**
  - Calculate round ordering before filtering to one round in the [application service](./backend-school/crates/school-admission/src/services/application_service.rs).
  - Add focused integration tests for second and later rounds.
  - Add forward database constraints for valid round/application statuses and application-window invariants.

- [ ] **OPS-001: Convert provisioning and deletion into durable state machines.**
  - Split provider clients, orchestration, persistence, and progress delivery out of the current school service.
  - Persist idempotency keys, exact provider resource IDs, exact GitHub run IDs, leases, attempts, next retry, terminal state, and compensation state.
  - Mark a school active only after deployment readiness verification, not after workflow dispatch.
  - Preserve tombstones and cleanup metadata until Cloudflare, PostgreSQL databases/roles, and deployment resources are reconciled.

- [ ] **DB-001: Repair immediate schema invariants through forward migrations.**
  - Resolve contradictory `users.status` checks so every frontend-visible state has one canonical database contract.
  - Add a primary key to `organization_permission_grants`.
  - Backfill then make defaulted boolean columns non-null where tri-state semantics are not intentional.
  - Add database checks for admission states and stable JSON object/array types.

- [ ] **API-001: Generate and enforce the backend-admin API contract.**
  - Add explicit camel-case request/response DTOs and one response envelope.
  - Generate or validate frontend-admin types from the backend contract instead of manual casts.
  - Add contract tests for school list/detail pagination and secret-field exclusion.
  - Fix the frontend-admin authentication initialization race and make lint pass without suppressions.

## P2 — Scale, Maintainability, Database Efficiency, and Delivery

- [ ] **SCALE-001: Make realtime events, permission invalidation, and scheduled jobs multi-replica safe.**
  - Replace process-local-only delivery with a shared event transport or authoritative revision polling.
  - Use leader election, advisory locks, or leased durable jobs so scheduled work executes once.
  - Define retry, ordering, deduplication, and reconnect behavior for notification, timetable, and permission signals.

- [ ] **SCALE-002: Establish tenant connection and job capacity limits.**
  - Model maximum tenant pools and database connections across replicas.
  - Add pool acquisition, eviction, queue depth, provider latency, retry, and failure metrics.
  - Introduce concurrency limits and fair scheduling when looping over tenants.

- [ ] **DB-002: Optimize indexes from measured workload.**
  - Revalidate foreign-key index candidates with `pg_stat_statements` and `EXPLAIN (ANALYZE, BUFFERS)` before adding indexes.
  - Verify usage before removing non-unique indexes duplicated by unique constraints.
  - Use an online rollout procedure appropriate to the migration runner and monitor write amplification and lock time.

- [ ] **DB-003: Tighten long-lived data models.**
  - Replace money, GPA, scores, credits, and other exact decimal values currently represented as floating point with agreed `numeric(p,s)` contracts.
  - Normalize mature admission guardian/address structures while preserving a controlled aggregate boundary and migration compatibility.
  - Add versioned types or validation to stable JSONB payloads and index only demonstrated query paths.
  - Standardize `updated_at`, archival, retention, legal hold, and hard/soft deletion behavior.
  - Plan growth management for audit logs and notifications, including retention and partitioning when measurements justify it.

- [ ] **FE-001: Reduce school frontend data waterfalls and auth flashes.**
  - Move session bootstrap and suitable route-specific loading toward SvelteKit server hooks/layouts/loaders in incremental slices.
  - Keep backend authorization authoritative and add deep-link, expired-session, and denied-route browser tests.
  - Fail closed when required backend configuration is absent instead of using a production fallback.

- [ ] **FE-002: Split oversized frontend workspaces and add component tests.**
  - Decompose timetable, supervision, and subjects pages into focused controller/state, data-access, and presentation units.
  - Replace effect-driven state synchronization with derived state or explicit event transitions where the Svelte analyzer identifies risks.
  - Add unit/component tests for state transitions, permissions, loading, error, empty, and mutation paths.

- [ ] **FE-003: Define frontend performance and browser-support budgets.**
  - Set route and lazy-chunk budgets, measure on CI, and keep heavy PDF/spreadsheet/image libraries user-action loaded.
  - Move the large Thai-school dataset to paginated/searchable delivery or another measured compact representation.
  - Define the supported school-device browser matrix before choosing a JavaScript target.
  - Add CSP, HSTS, frame restrictions, referrer policy, permissions policy, and production guards for debug routes.

- [ ] **CI-001: Add staging or canary release coverage.**
  - Exercise representative API, permission, migration and browser contracts against an isolated staging target before all-tenant rollout.
  - Define schema-compatible recovery and roll-forward acceptance without restoring an incompatible old binary.

- [ ] **CI-002: Add supply-chain and dependency controls.**
  - Pin third-party actions and mutable package sources to immutable versions.
  - Add Rust advisory scanning, JavaScript audit policy, CodeQL or equivalent static analysis, secret scanning, SBOM generation, and artifact signing.
  - Define how vulnerabilities are triaged, waived with expiry, and verified after upgrades.
  - Clear the remaining frontend dev and deploy tooling advisories. None of these is bundled into the workers:
    - wrangler 4.153.0 or later fixes the `miniflare`-pinned `undici` and `ws`.
    - `cross-spawn` 7.1.1, which is Windows-only.
    - Major upgrades of the `typescript-eslint`/`minimatch`/`glob` chain, keeping CI-004's eslint-plugin-svelte pin.

- [ ] **CI-003: Retire unresolved School dependency advisories.**
  - Retire the remaining School notification-crypto advisories. Both enter through `web-push 0.11.0 → jwt-simple 0.12`, and `web-push` has no newer release:
    - [`rsa` RUSTSEC-2023-0071 / CVE-2023-49092](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) arrives through `superboring 0.1.17`. A fixed `superboring 0.1.19 → rsa 0.10` exists, but it conflicts with the current `rand` resolution.
    - [`crypto-bigint 0.5.5` RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) arrives through the `elliptic-curve 0.13` stack (`p256`/`k256`/`p384`). Only 0.7.6 and later are fixed. This path is used for ES256 VAPID signing.
    - The current VAPID implementation uses ES256, but that does not prove the RSA path can never become reachable.
    - Evaluate an upstream `web-push` release, a maintained fork, or replacing VAPID JWT signing. Do not suppress either audit finding.
  - `libsqlite3-sys 0.37.0` ([RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459.html)) appears in both backend lockfiles only through optional `sqlx-sqlite`, and is not compiled for any target. Remove it from the lockfiles when sqlx allows, and keep confirming it stays out of the build graph.
  - Evaluate maintained replacements or upstream fixes for latest-stable [`rustybuzz` RUSTSEC-2026-0206](https://rustsec.org/advisories/RUSTSEC-2026-0206.html), [`ttf-parser` RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html), and transitive [`paste` RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436.html). Keep typography changes scoped and preserve Thai shaping, glyph outlines, font inspection, and document/image rendering.
  - ExcelJS 4.4.0 pins `unzipper ^0.10.11`, so the npm audit keeps reporting [unzipper GHSA-2756-j7rr-9464](https://github.com/advisories/GHSA-2756-j7rr-9464) (Zip Slip) for frontend-school production dependencies. The browser bundle that the client loads contains no unzipper code, and the SSR build stubs ExcelJS. Recheck this whenever ExcelJS or its loading path changes.
  - Review upstream ExcelJS browser artifacts for [uuid GHSA-w5hq-g745-h8pq](https://github.com/advisories/GHSA-w5hq-g745-h8pq). The scoped `uuid` override fixes the resolved npm graph, but ExcelJS 4.4.0 ships a prebuilt browser bundle containing older uuid v3/v5 code; only its v4 caller is currently observed. An upstream or reviewed bundle fix must remove the bundled affected code while preserving browser XLSX import/export. A clean npm audit does not establish that bundled code is absent.
  - Done when the affected dependencies are removed or maintained fixed releases resolve the findings, with notification cryptography, Thai typography, and file-inspection regressions verified, an unsuppressed RustSec audit recorded, and the ExcelJS browser artifact independently checked.

- [ ] **CI-004: Adopt newer Svelte ESLint when dynamic navigation recognition supports SvelteKit 3.**
  - Keep `eslint-plugin-svelte` at compatible exact version 3.23.0. Version 3.23.1 activates `svelte/no-navigation-without-resolve` for Kit 3 but rejects official `goto(URL)` flows, accepted navigation replay destinations, dynamic external URLs, and resolved paths with appended queries. Reproduce in an isolated checkout with `npm install --save-dev --save-exact eslint-plugin-svelte@3.23.1 && npm run lint` in each frontend.
  - Adopt a fixed upstream release when those official URL and typed destination contracts pass without double base prefixes, changed query/hash/history semantics, type assertions, or disabled rules. Retain browser coverage for unsaved navigation replay, scoped filters, return destinations, and external links.

- [ ] **OPS-002: Add production observability.**
  - Propagate request/correlation IDs across frontends, services, provider calls, jobs, and deployment history.
  - Add metrics, traces, dashboards, alerts, SLOs, and runbooks for authentication, tenant resolution, database pools, file access, jobs, and deployments.

## P3 — School Product Roadmap

Complete discovery with representative government, private, and international schools before fixing contracts for these domains.

- [ ] **SCH-001: Attendance, leave, lateness, and guardian acknowledgement.**
  - Cover daily and period attendance, corrections, reason evidence, teacher assignment, notifications, audit, reports, and a safe offline/mobile workflow.

- [ ] **SCH-002: Term closure, promotion, and Thai academic documents.**
  - Add term close/reopen, GPA/GPAX, annual closure, promotion exceptions, graduation, transcripts, report cards, and ปพ. workflows on top of the completed Gradebook and locked-result foundation.
  - Define prerequisites for creating the next term/year, retained history, approvals, audit, and recovery before enabling an operational transition.

- [ ] **SCH-003: A useful student and guardian portal.**
  - Present authoritative timetable, attendance, results, behavior, announcements, documents, acknowledgement, and communication using scoped access.

- [ ] **SCH-004: Student welfare, safeguarding, and health.**
  - Discover broader safeguarding, health-record, specialist intervention and external-service integration requirements beyond the separate Student Care assessment, home-visit and assigned support-case workflows.
  - Define school-approved retention, deletion, legal-hold and safeguarding escalation policies before adding their lifecycle automation; retain the confidential resource boundaries between Student Care and Behavior scores.

- [ ] **SCH-005: Fees and school finance.**
  - Discover invoices, receipts, scholarships, discounts, refunds, reconciliation, approval, audit, and accounting export requirements before implementation.

- [ ] **SCH-006: HR and operational resources.**
  - Discover leave, attendance, payroll integration, professional development, library, assets, procurement, maintenance, transport, and canteen boundaries.

- [ ] **SCH-007: Learning workflows.**
  - Discover assignments, submissions, rubrics, materials, feedback, announcements, and communication boundaries before deciding whether to build or integrate an LMS.

- [ ] **SCH-008: Thai government data exchange.**
  - Validate DMC, SGS, OBEC CARE, and required education-document schemas with current official specifications and real school exports.
  - Build versioned import/export adapters with validation, reconciliation, permission, PII minimization, and audit rather than coupling external formats directly to core tables.

## Verification Baseline to Restore and Keep Green

- [ ] Backend-admin formatting, check, and all tests pass.
- [x] Backend-school formatting, check, static architecture tests, and the full test suite pass through disposable local PostgreSQL without timing-dependent retry failures.
  - Verified with `cargo fmt --all -- --check`, `cargo check`, 130 static architecture tests, and all 680 backend-school binary tests; the disposable local PostgreSQL container was removed after the run.
- [x] Frontend-school lint, Svelte check, static tests, permission contract tests, API contract tests, and production build pass.
  - Verified with lint, Svelte check at 0 errors and 0 warnings, 7 menu tests, 386 static tests, 19 permission contract tests, 4 API contract tests, and a production Cloudflare build.
- [ ] Frontend-admin lint, Svelte check, tests, and production build pass.
- [ ] JavaScript and Rust dependency advisory checks run in CI with an explicit blocking policy.
- [ ] Authenticated smoke and Playwright flows run against a disposable or staging environment using secrets supplied outside the repository.
