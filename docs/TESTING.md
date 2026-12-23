# Testing

Use focused tests while implementing, then run every applicable section below. Commands that need databases, credentials, browsers, or deployed services must be reported explicitly when the required environment is unavailable; do not present an unrun check as passing.

## Reporting Verification

Record:

- the exact command that ran;
- whether it passed, failed, or was skipped;
- the relevant failure when it did not pass;
- the missing environment variable or external dependency when it could not run.

Do not replace a failed check by disabling it or by running a narrower command that misses the failure.

## Local verification and GitHub delivery

All GitHub Node setup steps read the root `.node-version` pin. Keep planning, preparation,
deployment tooling and release preflight on that exact full version: frontend artifact hashes
include `process.versions.node`, so mixing cached patch versions must fail preflight. Verify a pin
change with the deployment workflow-consumer guard and pipeline policy fixtures; retain the full
version in artifact/tooling identities. Do not repair mismatches by dropping it from the hash.

Before final acceptance, readiness and integration, the primary agent fetches `origin` and checks
`git merge-base --is-ancestor origin/main HEAD`; updating local `main` alone is insufficient.
If behind/diverged, pause/save any delegated writers and require a clean tree before merging
`origin/main` and resolving semantic conflicts at their owners. Inspect the integrated result,
repeat affected checks/review, push and re-establish the latest-main `Pipeline gate`. Repeat
if another feature merges; do not blindly update the branch on GitHub or bypass protection.
Select checks using [the verification scope policy](../.rules#11-verification-matrix) before opening or
updating a ready PR. The commands below are recipes for the affected owners and workflows.
Open a draft after the first meaningful commit and use checkpoint commits to preserve progress
under [the Git workflow](../.rules#git-branches-worktrees-and-integration). Drafts may contain
incomplete or unverified work with accurate status; saving a checkpoint does not require rerunning
the full matrix. Before ready status, complete the applicable checks and any required or
requested independent review.
When delegated writers share the checkout, the primary agent pauses them before staging a
checkpoint and resumes them after the push; a candidate under independent review stays frozen.
`./scripts/pipeline verify --scope documentation` selects the documentation suite; a comma-separated
list such as `contracts,frontend-school` selects whole owner suites. Use the focused package,
service/filter and browser commands below for bounded work. `--scope auto` conservatively selects
whole application suites from changed paths, including uncommitted/untracked files; `--scope full`
runs every suite. Choose these broad modes only when the policy calls for their coverage.
Install the exact Node version in [`.node-version`](../.node-version), pinned Rust, Docker, and the
owning application's locked npm dependencies. Deployment/static checks need ShellCheck, shfmt,
Bats, envsubst and jq. Local test profiles use no debug information or Cargo incremental data;
production release optimization is unchanged. Keep incomplete or failing work in a draft PR.

The root [`rust-toolchain.toml`](../rust-toolchain.toml) selects the exact stable Rust release
for local Cargo commands, with the minimal profile plus rustfmt and Clippy. Use rustup from this
checkout without a competing directory override; `rustup show active-toolchain` identifies the
selected toolchain. Keep both backend Docker builder versions aligned with this pin and their
published immutable image digest. Pipeline verification classifies pin changes for deployment,
contracts and both backends. Backend artifact identities hash the pin's committed blob at the
planned revision; frontend identities do not include Rust. Verify pin/hash isolation and Docker
alignment with:

```bash
node --test scripts/tests/pipeline-policy.test.mjs frontend-school/tests/static/deployment-installer.test.mjs
```

School performs workspace checking, architecture/unit checks, generated OpenAPI and clean-environment
export, then database consumers with one Docker PostgreSQL server and a fresh owned database per
invocation. Admin applies migrations only to its disposable Docker fixture before SQLx all-target
compilation and tests. Both backend suites also run production library/binary Clippy with
`--no-deps` and deny only `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` and
`clippy::unreachable`. School checks default and `api-docs` workspace targets, excluding only
`school-test-db`; Admin runs against its owned disposable SQLx fixture. Test targets remain
outside this guard so assertions and intentional failure fixtures remain usable. Do not replace
this focused gate with `-D warnings` or suppress it to accept a runtime panic. Startup subprocess
regressions use isolated empty configuration and synthetic invalid values to verify nonzero exits,
actionable sanitized diagnostics and the offline export boundary without external service access.
Run `node --test scripts/tests/pipeline-local.test.mjs` to verify that all three Clippy invocations
execute and their failures stop local verification. Frontend suites run lint, type checks and actual contract/unit tests.
Auth/session Playwright discovery uses synthetic values with `--list` and loopback URLs only;
it performs no browser or network execution. Run affected browser workflows locally as required
by the change-type matrix; discovery alone is not browser coverage.

GitHub runs `plan → selected build → Pipeline gate → selected deployment → deployed acceptance`.
PRs only plan their scope and require an up-to-date base. Main builds selected immutable artifacts
using release caches, then deploys under the production lock. GitHub does not run unit/database/
architecture/lint/type/E2E suites, receive local results or refresh compiled test snapshots.
Record local commands and results in the PR for the team; Pipeline does not certify those results.
If main advances, update the branch yourself and rerun affected local checks before making it ready.
Production readiness, migration audits, browser mount/assets and authenticated smoke still run
while both APIs remain in Maintenance Mode; users are admitted only after acceptance succeeds.

Run `node --test scripts/tests/pipeline*.test.mjs` for planner, artifact, provenance, merge and
maintenance failure cases, plus `node --test frontend-school/tests/static/school-release-deployment.test.mjs`
for workflow ownership and gates. Production acceptance remains a separate deployed-proxy and
browser verification after integration. Caches never replace a required test result.
`node --test scripts/tests/pipeline-release-bundle.test.mjs` exercises exact committed archive
bytes, deterministic reconstruction, strict archive/JSON rejection, immutable replay/tampering,
symlinked ancestors and code/state separation. The bundle suite also executes actual SCP-style
`mkdir -p` under umask `0002`, verifies narrowly owned incoming sealing, and refuses unsafe modes,
shared-root drift, foreign ownership and links. Existing maintenance/storage fixtures preserve
their complete helper closure. Workflow guards require one upload, public-only identities and
installation inside existing SSH invocations; run the deployment owner for the full affected gates.
For a bounded change to the team merge controller, run `node --test scripts/tests/pipeline-github.test.mjs`
and the documentation-policy suite. The controller test's fake GitHub API verifies that the eligible
PR is merged with `merge_method: merge` and the exact gated head, dispatches the main Pipeline, and
rejects stale or behind branches without mutating their source. Trigger changes also run the
workflow guards in `frontend-school/tests/static/school-release-deployment.test.mjs`. Repository method/protection settings and the
first-controller transition require the separate checks in [operations](./OPERATIONS.md).

For backend network changes, run `bats scripts/tests/installer/network_remote.bats`
and `node --test scripts/tests/pipeline-network.test.mjs` with the local Docker engine.
The first covers missing/stale aliases, DNS delay and unavailable probes without any
network mutations. The Docker fixture verifies that successful validation and refused
configuration drift preserve the same open TCP connection and container address.
Production acceptance also checks aliases and socket source addresses after startup.

For deployment dependency selection and compiler evidence, run
`node --test scripts/tests/pipeline-deployment-tooling.test.mjs scripts/tests/pipeline-build-evidence.test.mjs`.
Runtime observations use the stdlib Python collector and isolated Node contract fixtures:

```bash
node --test scripts/tests/pipeline-runtime-observations.test.mjs \
  frontend-school/tests/static/deployment-installer.test.mjs \
  frontend-school/tests/static/documentation-policy.test.mjs
actionlint .github/workflows/runtime-diagnostics.yml .github/workflows/operations.yml
```

The fixtures verify malicious-input confidentiality, JSON and actual tracing fmt
shapes, wrong types/nonfinite values, exact nearest-rank edge cases at 1/19/20/99/100
samples, sparse-tail nulls, SQLx seconds-to-milliseconds conversion, separate proxy
and backend stages, missing-data semantics, command/time/byte/line/group bounds,
and Podman 5.4.2 resource fields. Tenant transport fixtures exercise both `snwsb`
and `sandbox`, checking the fixed trusted HTTPS API and matching Origin/tenant
header on every request, including login/logout. Invalid/missing labels,
infrastructure names and wrong API hosts fail before transport construction;
dedicated `RUNTIME_PROBE_*` credentials have no smoke/E2E fallback. Fixtures retain
active staff identity, existing active-year selection, one warmup
plus five reads, response/request bounds, redirect refusal, early CSRF capture,
partial endpoint results and own-session cleanup after malformed/oversized login
bodies. Student-read fixtures defer authorization to the backend response:
wildcard, exact scoped grants and absent/unrecognized identity permission metadata
cannot suppress an API-authorized read. A backend 403 wins even when metadata
claims access, stops after one request and retains own-session cleanup. This
replaces the probe's faulty exact-list preflight without changing backend policy.
Fixtures use synthetic secrets and mocked transport only; they do not measure
production latency or database plans.
Artifact transport fixtures execute the actual workflow shell steps with mock
SSH/keyscan commands and actual producer report objects. They preserve original
numeric JSON bytes, including benign sequences that can collide with log masking;
reject masked/malformed/duplicate/extra/empty/oversized or failed output; check
host/user/port validation, private key permissions and cleanup; and ensure that
only the two explicitly validated aggregate files can be uploaded. The previous
logs-only channel lost numeric evidence through Actions masking, so retaining
validated aggregates is required while raw logs, key material and private stderr
remain excluded. A successful workflow or partial report does not establish
missing dashboard context or successful student API authorization.
Workflow guards require main-only `run_tenant_probe` opt-in and an explicit
`probe_subdomain`; the canonical CLI and validated artifact are `--tenant-probe`
and `tenant-probe.json`. Retired sandbox-only names and identifying artifact
fields are rejected. Operational dispatch and interpretation belong in
[Operations](./OPERATIONS.md). The selected-tenant API sample and process-wide
runtime distributions represent different populations. Frontend timing requires
the deployed browser recipe below and locally supplied E2E credentials.

Compiler-service diagnostics use `node --test scripts/tests/pipeline-compiler-cache-diagnostic.test.mjs`
locally, then Operations `compiler-cache-diagnostic` on the reviewed branch. Inspect its bounded
evidence for a successful new write followed by a hit in a fresh container; raw daemon logs must
never enter Actions logs, artifacts or cache layers.
Dependency diagnostics also require the canonical build's JSON write-settlement metric to be
true in both containers. Local evidence fixtures cover delayed writes, empty and invalid counters,
and successful-write counts missing from the human-readable CLI.
Cache-backend experiment fixtures run with
`node --test scripts/tests/pipeline-cache-benchmark.test.mjs`. They exercise paired scratch
contexts, fresh builder ownership, cleanup on failure, frozen local compiler snapshots, read-only counters, missing metrics
and complete counterbalanced sampling. Dispatch the isolated remote comparison through Operations
`cache-benchmark` with `options={"samples":"2"}` on the reviewed experiment branch. Both variants
must retain the runtime UID/command and canonical offline OpenAPI; inspect full build wall time,
dependency-layer reuse, cache export and error counters before changing production cache policy.
For the separate exporter topology experiment run
`node --test scripts/tests/pipeline-export-benchmark.test.mjs scripts/tests/pipeline-cache-benchmark.test.mjs`.
These exercise isolated digest imports, charged dependency/runtime commands, complete counterbalanced
producer/consumer sampling, runtime/API/compiler equivalence and build/evidence failure cleanup.
Budget fixtures require a separate exporter execution limit and bounded always-on evidence/cleanup
reserves, preserve the legacy phase bounds, and exercise both supported sample counts with all
freshness, runtime-push and offline API checks retained.
Dispatch the reviewed committed source with Operations `cache-benchmark`,
`options={"phase":"exporters","samples":"2"}`. It requires CPU4 and pinned builders; it does not
change production cache selection. Read declared common/diagnostic costs and seed/reuse limits in
[Operations](./OPERATIONS.md) before interpreting producer-plus-consumer timings.
Scope fixtures in `scripts/tests/pipeline-policy.test.mjs` cover recipe/report separation,
component deployment ownership and queued baseline reconciliation. The School release source guards
exercise parallel branch failure joins, backend prerequisite refusal, pinned runner compatibility and
Admin's browser tooling subset. Compiler evidence fixtures verify argument/failure propagation,
executable versus linker duration and API-readable BuildKit phases.
`scripts/tests/pipeline-github.test.mjs` rehearses trusted accepted-state advancement between planning
and preflight, preservation of manual scope, and refusal of changed or unprepared inputs.
The fixtures exercise nested/peer dependencies, stale and partial caches, workspace-link exclusion,
bounded summaries and compiler failure propagation. Rehearse a clean install of the extracted lock
outside the checkout and launch its locked Wrangler/browser tools before shipping cache changes.
School build fixtures exercise both dependency cooking and application compilation with compiler
caching disabled, local caching, GitHub caching and missing cache credentials. After dependency
cooking, Cargo's public package cleanup removes dummy release artifacts for `backend-school` and
`school-migrations` before real sources are copied. Both own migration-tracking build scripts;
Rust 1.100 changed artifact paths that cargo-chef 0.1.78's internal cleanup assumes. Admin likewise
cleans only `backend-admin`. Preserve external dependency artifacts and validate that the real
build scripts rerun, an unchanged rebuild stays fresh, and a tracked input change rebuilds its
owner. The compiler-evidence fixtures assert cook/clean order and propagate cleanup failures as
well as compiler failures, even when optional cache statistics fail. Dockerfile changes also require the
runtime-target build and image-config inspection described below; cache-hit counts alone do not
prove the release binary or its API export is correct.
Compare repeated installs and restores on one toolchain/host; setup-only measurements are not total
pipeline or production latency measurements.

## Every Change

The repository-owned [development skill](../.agents/skills/schoolorbit-development/SKILL.md)
is discovered from `.agents/skills/` by supported Codex hosts and from the
`.claude/skills/schoolorbit-development` symbolic link by Claude Code. Ordinary SchoolOrbit work
requests automatically use it through `AGENTS.md`, `CLAUDE.md` and
[the activation policy](../.rules#automatic-workflow-activation); typing `$schoolorbit-development`
or `/schoolorbit-development` is an optional shortcut, not a prerequisite. If a host does not
surface the skill, the agent reads its local file and follows the workflow with available tools.

The primary session analyzes, implements, verifies and delivers the work itself, including text,
documentation, workflow and tests. Subagents are optional under [the coordination
rules](../.rules#agent-roles-and-coordination): a read-only Explorer, parallel writers for
independent outcomes with disjoint files, or a Data/Migration or Pipeline specialist. High-risk
changes defined there require a fresh read-only independent review of the frozen candidate before
ready status or, without a PR, before reporting completion; self-review and advisor guidance do not
count, and an unavailable reviewer is a concrete blocker for readiness unless the user explicitly
accepts the missing review. Model and effort recommendations belong to the coordination rules; the
skill cannot switch the session's model or effort. Questions do not authorize implementation or PR
creation.

When writers are delegated, they share one feature branch/checkout with non-overlapping file
ownership. The primary agent alone manages Git state and serializes shared generators and
dependency changes. Reuse the existing compatible Rust target with one Cargo owner at a time;
never create per-agent targets/caches merely to parallelize Rust verification. Concurrent distinct
features need distinct branches/checkouts; a single checkout cannot hold two branches simultaneously.
Use worktrees for actual concurrent editing needs, or serialize feature-writing phases when one
checkout is requested.

For a skill-instruction-only change, run
`node --test frontend-school/tests/static/documentation-policy.test.mjs`. If executable behavior
also changes, select its checks under `.rules` section 11. Verify the skill appears in the
target host's skill selector after checkout refresh; restarting the host is the fallback when an
update does not appear. File/metadata and instruction-policy checks prove packaging and the
presence/consistency of required instructions; they do not prove live discovery, model selection,
agent isolation or autonomous completion.

Workflow and rule changes are high-risk: the implementer runs the owning documentation-policy
suite, and an independent reviewer inspects the complete candidate with the scope defined in
[the coordination rules](../.rules#agent-roles-and-coordination), including
[reports, recovery and completion](../.rules#reports-failure-recovery-and-completion). When
exercising a feature workflow, check that a failed check returns to the primary agent's repair
loop, high-risk changes receive independent review before ready status, a bounded pre-existing required failure is diagnosed and repaired, and
ready status is followed through automatic merge and selected acceptance. A genuine access/scope
blocker should produce an explicit blocked handoff. Verify the final chat/PR summary includes the
outcome, model/effort and subagents used, review status, encountered problems and resolutions,
actual checks, delivery status and limitations. Static checks alone do not establish
that these scenarios ran; do not invent failures or production changes just to rehearse them.

For changes to existing tests, follow [test integrity](../.rules#test-integrity-and-legitimate-corrections).
Record the old/new requirement, reason and reproducer/before-after evidence where feasible; an
approved workflow-policy change can legitimately replace an obsolete guard. Retain equivalent-or-
stronger coverage. Independent review, when required or requested, assesses that rationale;
verification checks actual outcomes and regression detection. An unchanged-behavior regression
needs a production-cause fix, while an evidenced faulty/brittle test or environment/fixture defect may need a justified test correction.
Never weaken coverage, skip required checks or blindly bless snapshots merely to get green.

From the repository root:

```bash
git diff --check
git status --short
```

Review the final diff and run focused tests for the behavior changed before broad checks.

## Backend School

From `backend-school`:

```bash
cargo fmt --all -- --check
cargo test --test static_architecture
cargo check --workspace --all-targets
RUSTFLAGS='-D warnings' cargo check --locked --bin backend-school
```

Run `cargo test -p <package>` for each changed internal crate and focused unit or integration tests
for changed application modules. For API-contract work:

```bash
cargo check --workspace --all-targets --features api-docs --locked
cargo test --bin backend-school --features api-docs api_contract::tests -- --nocapture
cargo test -p school-staff --features api-docs career::schema_tests
cargo test -p school-staff --features api-docs personnel_schema_enum_matches_serialized_codes
cargo test -p school-budget-http --features api-docs --lib --locked handlers::contract_tests::budget_query_contract_matches_registered_extractors -- --exact
```

Select focused checks with `cargo test -p <http-owner>` and the paired business owner when their
responsibilities change. The workspace manifest lists the six Academic HTTP companions, shared
Auth, Staff, Files, Certificate and Workflow HTTP owners, and the Administration, Admission,
Attendance, Behavior, Budget, Calendar, Fonts, Navigation, Notifications, Question Bank, Student
Care, Students and Supervision HTTP companions. The backend pipeline's direct `--lib` batch
includes all six Academic HTTP owners, the realtime contract, both Notification owners, and the
shared `school-auth-context` request adapter.
Timetable HTTP's socket/security units use memory, channels and a lazy invalid pool without
database queries. Run that unit batch without a database wrapper. Use the disposable database
wrapper for focused route or service cases that exercise PostgreSQL.
The application owns `FromRef` state selection and injected realtime, result-lock,
lifecycle, profile-update and file-deletion adapters. Architecture guards inspect the actual crate
implementation paths; cross-domain/database fixtures retain application-level ownership in
`src/integration_tests`, and shared migration fixtures use `school-test-db`. Keep the full OpenAPI artifact byte-identical when
moving handlers without changing their contract.

### Supervision period booking and permanent cycle deletion

Run the canonical disposable fixture selections from the repository root:

```bash
./scripts/test_backend_school.sh supervision -- --test-threads=1
./scripts/test_backend_school.sh --package school-supervision -- --test-threads=1
./scripts/test_backend_school.sh --package school-migrations --test current_academic_operations -- --test-threads=1
./scripts/test_backend_school.sh composed_deletion_tests -- --test-threads=1 timetable_template_service_tests
```

The supervision suite covers one or more actual consecutive periods on one Bangkok civil
date and the same exact homeroom UUID, sorted by bell times, including different subjects,
stale/forged selections, same-cycle duplicate intervals, global evaluator conflicts, atomic
corrections and submitted evidence. Period reads/reporting and partial source removal retain
all saved evidence and count one observation. Populated 163→164→165 fixtures verify exact
legacy timestamps/manual fields/raw unknown JSON, bijective period identities, full graph
reconciliation, missing/stale receipts, malformed inputs, external dependencies, rollback
and retry. Deletion fixtures verify complete owned-graph hashes/counts, child-only stale
previews, malformed cross-observation responses, external cascading dependencies, lifecycle
and concurrent-write refusal, and preservation of shared resources. These fixtures never
mutate production. API changes additionally use the canonical generate/check/test commands
and both default and `api-docs` Rust checks; browser confirmation and route/identity behavior
remain covered by the owning frontend workflows.

### Manual year rollover and detail retention

Use the repository's disposable PostgreSQL runner from the repository root. These are recipes,
not a record of checks already passed. Keep one shared Cargo/formatter owner when writers
share the checkout.

```bash
./scripts/test_backend_school.sh year_rollover_tests -- --nocapture
./scripts/test_backend_school.sh academic_retention_tests -- --nocapture
./scripts/test_backend_school.sh --package school-academic-lifecycle retention_ -- --nocapture
./scripts/test_backend_school.sh --package school-attendance retained_attendance_blocks_reopening -- --nocapture
./scripts/test_backend_school.sh --package school-behavior retention_chunks -- --nocapture
./scripts/test_backend_school.sh --package school-file-platform retention_manifest -- --nocapture
./scripts/test_backend_school.sh integration_tests::attendance::services::db_tests::retention_tests -- --nocapture
```

The [roster cases](../backend-school/src/integration_tests/academic/lifecycle/services/year_rollover_tests.rs)
cover all five outcomes, closed-source/planning-target guards, exact date-free preview/confirmation payloads,
prepared-versus-activated state, preserved identities/history/registration, stale/capacity and
successor refusals, exact concurrent replay and later hold resolution without Results.
The [policy persistence cases](../backend-school/crates/school-academic-lifecycle/tests/retention_persistence.rs)
cover exact permissions, revision conflicts, grace bounds, the enable timestamp, current
authorizer grants, more than 64 blocked candidates, mixed/unknown education levels,
reopen/reclose deadlines and read-only previews. The
[application cases](../backend-school/src/integration_tests/attendance/services/academic_retention_tests.rs)
exercise actual Attendance/Behavior/Files providers, retained summaries/totals/cycles,
original file manifests, logical versus pending/failed physical progress, accepted-work
continuation after disable/revocation, and manual-archive exclusion. Colocated domain tests
cover irreversible Attendance archive guards, chunked Behavior receipt replay and Files
legal-hold/missing/current-failure projections. The existing Attendance `retention_tests`
module owns storage-provider and FileCleaner object/version reconciliation fixtures; metadata
projection tests alone are not evidence of external object deletion.

Run the affected lifecycle transition/reopening suites and canonical migration/contract guards
selected under `.rules` as well. Preserve explicit Results reporting/locking tests: Results are
still supported, while their locks/credits no longer gate period closure or manual rollover.
Never point these fixtures or retention acceptance at an existing school database.

For the connection-bound query provider, run its public API/type/observation checks
from `backend-school`:

```bash
cargo check -p school-database --all-targets
cargo test -p school-database
```

The compile-pass probe includes borrowed binds, raw/typed/scalar results and native
QueryBuilder adapters. Compile-fail examples reference their functions so dead-code
lints cannot supply a false success; they reject overlapping mutable queries, alternate
executors and unchecked dynamic SQL. Unit traces verify completion, safe error classes
and cancellation without payloads. Run actual PostgreSQL result, caller-owned rollback,
query cancellation and error-trace fixtures from the repository root:

```bash
./scripts/test_backend_school.sh integration_tests::database -- --test-threads=1
```

Run the tracked production module-graph guards (default and api-docs reachability,
async join expressions, aliases, private connection helpers and explicit resource entries):

```bash
cargo test --test database_execution_architecture
cargo test --test static_architecture
```

The guard is a syntax/lifetime-boundary check with explicit infrastructure and domain
work-entry scopes, not a formal interprocedural proof. Its negative cases include an
unsuffixed private `hydrate_templates(pool)` that performs its own checkout/query.
Actual managed regressions use the real AdminClient, DirectoryCache, PoolManager and
production Notification/Cleaner phase orchestration with only loopback Admin HTTP and
external delivery/storage fakes. They cover slow Admin HTTP plus another kind's actual
SQL under the sole permit, cancellation before Notification consumption or File claim/mutation,
queued fences, same-UUID credentials, expiry/eviction, stale endpoint-cleanup refusal and invalidation
while waiting for actual physical PoolManager capacity. The physical-wait case asserts
no Notification pending-read/consumption or File claim SQL occurred after stale admission;
pool bootstrap verification may
still have run before the second local validation.

```bash
./scripts/test_backend_school.sh integration_tests::notification_dispatch::notification_managed -- --test-threads=1
./scripts/test_backend_school.sh services::cleaner::phase_tests::managed_ -- --test-threads=1
```

Notification DB phases retain five-second deadlines and Push endpoints retain two-second
deadlines, with no Notification whole-item deadline. Cleaner retains its existing phase/lease
budgets. Fixed-label trace observations
provide deterministic queue handshakes; no test swaps in a separate resolver or database
completion algorithm. DirectoryCache unit tests separately cover refill revisions,
real TTL expiry, eviction, mutation and cancellation without a stale fallback.

These fixtures create only disposable synthetic tables and preserve the native SQLx
error. They do not test production throughput. Compare workspace compile evidence on
the same pinned toolchain, target cache and concurrency; distinguish warm-cache effects
from ownership/invalidation changes.

For single-process tenant fairness, run the focused pure/concurrency checks from
`backend-school`:

```bash
cargo test -p school-tenancy directory_cache::tests -- --test-threads=1
cargo test -p school-tenancy background::tests -- --test-threads=1
cargo test -p school-auth retention::tests -- --test-threads=1
cargo test -p school-notifications-http handlers::tests -- --test-threads=1
cargo test -p school-notifications runtime::tests -- --test-threads=1
cargo test -p school-notifications publisher::tests -- --test-threads=1
```

These exercise shared success/failure cohorts without negative caching, independent
retry, leader/waiter cancellation, bounded distinct-key admission including evicted
fills, completed-result mutation fencing, shared all-kind database admission, same-key
exclusion, release after cancellation, Auth rotation after a sweep waits behind
occupied slots, and payload-free SSE reconciliation with retained tenant filtering
and identity fail-close. Notification fake transport cases hold two slow item futures
while every other kind obtains shared database admission, and confirm cancellation
joins delivery work. Slow-first-endpoint coverage verifies later device progress and
joined cancellation without detached endpoint work. A twelve-endpoint case
with two stalled waves verifies all later devices run in the same consumed attempt without a
whole-message deadline or retry rotation.
Managed-batch database fixtures use the actual AdminClient and PoolManager with only
external transport controlled: while blocked, another kind receives the sole permit
and resident-pool pressure evicts the original pool. A mock directory UUID change plus
cache fencing then proves stale endpoint cleanup is refused while the already-consumed presentation stays terminal.
Cleaner database fixtures hold a real table lock until its phase deadline releases
admission, and verify a healthy tenant completes while a sibling's provider is blocked.
They do not measure production capacity.

From the repository root, run the database-dependent owners with the disposable
PostgreSQL wrapper:

```bash
./scripts/test_backend_school.sh --package school-calendar delivery::reminders::turn_tests -- --test-threads=1
./scripts/test_backend_school.sh --package school-auth cleanup_ -- --test-threads=1
```

Run the new managed Notification and Cleaner regressions from the repository root:

```bash
./scripts/test_backend_school.sh integration_tests::notification_dispatch::notification_managed_batch_ -- --test-threads=1
./scripts/test_backend_school.sh services::cleaner::phase_tests -- --test-threads=1
```

The Calendar cases use 401 durable reminders, lock the first 200, verify suffix
progress and next-invocation retry, observe a real advisory lock before cancelling
a blocked event load, and verify that its session releases the lock before retry. A one-connection pool
also verifies complete event hydration, one atomic two-recipient acceptance transaction, durable
receipt/inbox rows and confirmed advisory unlock without nested pool acquisition.
A controlled slow tenant and a healthy multi-turn backlog verify completion-driven
fair revisits without a round barrier. Auth cases preserve 100-row batches and
`SKIP LOCKED`, and cancel after an earlier cleanup statement to verify transaction
rollback and retry. These fixtures never use a tenant database. The complete
Calendar package now includes database tests and must use the wrapper; pure
validation can still use `cargo test -p school-calendar services::tests`.

From the repository root, check Compose/example forwarding of the three admission settings:

```bash
node --test --test-name-pattern='single School process' frontend-school/tests/static/deployment-installer.test.mjs
```

This checks executable configuration, not runtime fairness. Run the central
notification store's focused frontend reconciliation tests for reconnect, failure retry and stale identity disposal.
Deployed reverse-proxy SSE delivery and browser/device acceptance remain separate.

For tenant pool lifecycle changes, run the `school-tenancy` pool-manager tests through
`scripts/test_backend_school.sh --package school-tenancy pool_manager::tests`.
Run the complete provider suite with
`scripts/test_backend_school.sh --package school-tenancy`. It additionally covers
cache hits/expiry/outages, coalesced bursts, credential/status invalidation,
in-flight stale fills, bounded fenced entries and stale mutation tokens. The pool
fixtures exercise aggregate physical reservations, logical leases between queries,
detached push retention, bounded admission/cancellation and recovery.
They cover a silent TCP peer, blocked schema reads, cancelled initialization,
client socket closure while the database is still blocked, concurrent tenant isolation,
closed cached handles and outstanding borrowers during
drainage, including recovery without restarting the manager. The fixtures own their
loopback proxy and disposable PostgreSQL database; never fault-inject production.
Run the system migration handler tests for independent runtime verification and
refusal of incomplete/corrupt history. These reproduce failure mechanisms, not a
historical outage's initiating network or server fault.

Foundation ownership can be checked independently:

```bash
cargo test -p school-permissions
cargo test -p school-migrations
cargo test -p school-errors
cargo test -p school-http
cargo test -p school-authorization
cargo test -p school-auth -- --test-threads=4
cargo test -p school-academic-core -- --test-threads=8
cargo test -p school-academic-delivery -- --test-threads=8
cargo test -p school-academic-timetable -- --test-threads=8
cargo test -p school-academic-assessment -- --test-threads=8
cargo test -p school-academic-results -- --test-threads=8
cargo test -p school-academic-lifecycle -- --test-threads=8
cargo test -p school-workflow
cargo test -p school-question-bank -- --test-threads=8
cargo test -p school-admission -- --test-threads=4
cargo test -p school-supervision -- --test-threads=8
cargo test -p school-students -- --test-threads=4
cargo test -p school-staff -- --test-threads=4
cargo test -p school-calendar -- --test-threads=8
cargo test -p school-tenancy
cargo test -p school-file-platform
cargo test -p school-crypto
cargo test -p school-fonts -- --test-threads=8
cargo test -p school-certificates -- --test-threads=8
cargo test -p school-test-db
```

`school-test-db` is a development dependency only. Database-backed root tests import its helpers
directly and still run through `scripts/test_backend_school.sh`; production code and the runtime
dependency graph must never depend on it. Permission-authority tests must preserve the application
ordering of session-identity invalidation, permission-cache invalidation, and only then realtime
notification.

`school-tenancy` owns backend-admin retry behavior and tenant pool/lazy-migration coordination.
Its package tests supply the canonical connection-borrowing schema verifier from
`school-test-db`; production composition supplies the application adapter to
`school-migrations`, keeping embedded migration SQL outside tenancy's production graph.
Its package tests include disposable-database coverage through its dev-only `school-test-db` edge;
normal release dependency trees must expose neither `test-support` nor `school-test-db`.

`school-auth` owns session credentials, policy, persistence, throttling, audit events, the identity
cache, user-profile domain operations, and the root-independent auth runtime. Its package tests use
dev-only database and test-support edges. `school-auth-context` owns cookie/CSRF, origin,
trusted-client-address and tenant/session request adapters. `school-auth-http` owns the session,
profile and consent endpoints. The application supplies its narrow `ProfileUpdatePort`
with atomic Auth/File Platform profile-image orchestration and retains deliberate cross-domain
tests such as staff soft-delete followed by session invalidation.

The public school HTTP fixture also exercises the composed domain routers: anonymous access
is refused across protected feature owners, unknown paths remain 404, authenticated `/api/auth/me`
returns its CSRF header, and the notification stream accepts its scoped realtime tenant hint
from an allowlisted development Origin while rejecting a request without Origin.
All three public Certificate routes retain malformed-body and 16 KiB rejection plus security
headers, including method rejection. Architecture inventories follow feature route modules and
their application-owned prefixes instead of assuming registrations live in `app.rs`.

Personnel rank milestones share a pure versioned calendar calculator in `school-staff`. Run its state/date and bounded scoped database cases with `./scripts/test_backend_school.sh --package school-staff rank_milestone -- --nocapture`, and the authorized HTTP checks with `./scripts/test_backend_school.sh integration_tests::staff::career_integration_tests -- --nocapture`. The fixture covers 53 canonical histories, chronological 50-row pages, own access, missing staff information, all profile scopes, status filters and denied access. Against a ready production preview, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/personnel-workflow.spec.ts tests/e2e/staff-career-workflow.spec.ts tests/e2e/rank-milestones-workflow.spec.ts --project=chromium --workers=2` from `frontend-school`; milestone coverage includes conditional-review wording, independent errors/retry, superseded status, paging and mobile/desktop light/dark layouts.

Current Delivery is the normalized registry for one explicit term. Direct saves use technical
row revisions and current authorization. Timetable has one nullable current parent per term;
Exam rounds retain their identities and save placements directly. These domains have no business
version, draft, publication or source-selection workflow. Catalog and Curriculum publications
remain independent owners.

Use the shared local Cargo profile (`CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`,
`CARGO_PROFILE_TEST_DEBUG=0`) and serialize Cargo against the existing target. Rehearse the current
cutover, current responsibility and real application composition on disposable PostgreSQL:

```bash
./scripts/test_backend_school.sh --package school-migrations --test current_academic_operations -- --test-threads=1
./scripts/test_backend_school.sh --package school-academic-delivery --test teacher_assignments -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::delivery::services_tests -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::services::timetable_ -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::services::exam_schedule_service_tests -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::lifecycle::services::term_preparation_tests -- --test-threads=1
./scripts/test_backend_school.sh composed_deletion_tests -- --test-threads=1
./scripts/test_backend_school.sh --package school-behavior --test database -- --test-threads=1
./scripts/test_backend_school.sh system::handlers::migration::tests -- --test-threads=1
node --test scripts/tests/migration-completion-gate.test.mjs scripts/tests/pipeline-storage-namespace.test.mjs
```

Migration156 transforms only exact removed Results contributions using sealed transaction guards.
Migration157 materializes the applicable current graph, preserves retained IDs and actual facts,
removes retired operational graphs/audits and unplaced Exam import copies, and verifies its sealed
eight zero-mismatch current-cutover checks. The release gate requires157 and that exact receipt;
it cannot accept an older publication-readiness receipt as current evidence.

The same migration target includes the preparation guard's missing/date/hash refusal and retry,
fresh-versus-populated adoption, cancelled-session cleanup, and real-owner concurrent poolsize1
cases. The root proof decoder tests validate the full inventory/candidate binding, affected subset,
exact eight checks and private proof-file boundary:

```bash
./scripts/test_backend_school.sh operations::current_preparation::tests -- --test-threads=1
node --test scripts/tests/pipeline-current-academic-preparation.test.mjs
PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/academic-restore-fidelity.test.py
```

The Node target belongs to the ordinary deployment suite and runs the controller's portable pure
failure fixtures without containers or crypto tools. The separate actual-crypto fixture requires
the checksum-pinned age and age-keygen v1.2.1 binaries provisioned on PATH, or their absolute paths
in `AGE_BINARY` and `AGE_KEYGEN_BINARY`; it checks both versions and never skips absent tools:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 scripts/tests/current-academic-preparation.test.py CryptoTests
```

The deployment Node target also runs the pure restore-fidelity fixtures. They exercise chunked
SQL/COPY framing, long rows and fake SQL in data/strings, exact CHECK/predicate substitutions,
outside-span mutations, NN ambiguity and target-name collisions, logical column mapping across
dropped slots, ownership/ACL/type/collation/dependency/index-flag refusals, and the cross-language
schema2 digest vector. Controller fixtures cover private metadata/map loss or tampering, relevant
role/database-setting drift, bounded child output/real exits, and TCP readiness rather than the
temporary PostgreSQL initialization socket. Diagnostic regressions cover exact fixed stages/facets,
per-facet mask ceilings, integer-only counts, unknown/duplicate keys, nonfinite and multiple JSON
values, raw-payload rejection, and the actual controller entrypoint-to-rollout projection. Private
receipt tests verify mode/owner validation, symlink refusal, per-operation stage reset and preservation
of the original refusal when receipt IO fails. Real child-process stream tests flood both stderr
pipes while preserving multi-megabyte binary stdout, verify independent 16KiB prefix caps/truncation,
non-UTF8 input, private-payload exclusion, producer/consumer/signal exits, early consumer closure,
launch/timeout cleanup, descendant-held stderr without changing known exits, and best-effort failure
receipts. Strict projection tests cover all known
stream stages/error families, mutual exclusion, malformed types/keys/counts and the actual controller
entrypoint-to-rollout path. Diagnostic classification cannot relax either child's success condition.
The schema2 cross-language vector remains unchanged. Observer regressions also freeze pre-observer
raw/canonical corpus digests, compare enabled/disabled modes and every two-chunk split, and retain
identical canonical hashes for authorized expression variants. Mutations exercise each diagnostic
category, inter-category order and the unambiguous R/E-framed remainder, including header-only changes,
header-looking function/comment/COPY bytes and multi-megabyte unbuffered rows. Tests cover the three
exact public source-header profiles and unclassified/poisoned context, strict appended-mask bounds,
observation failure/overflow without altered outcomes, and absence of diagnostic content in proof files.
These are support-boundary regressions, not substitutes
for the native owner-role oracle, rollback and real restored-schema acceptance below.

Pure controller and crypto tests do not establish PostgreSQL restore correctness. Release-owner
acceptance must additionally exercise the actual encrypted custom dump, full decryption and
isolated PostgreSQL18.6 restore with ownership/ACL/role-marker preservation, untouched raw-source
drift fingerprints, distinct actual pre/post-repair raw restore hashes, and independently equal
framed fidelity hashes backed by exact PostgreSQL expression oracles. Every byte outside those
uniquely proven expression spans must match. Then exercise the candidate's canonical
`migrate_tenant_schema` executable and all eight
zero-mismatch receipt/runtime-grant checks. Stock archive-level restore fixtures must cover both
supported primary role profiles, database-only ACL grantees/grantors and grant options, independent
role-specific settings auxiliaries, quoted UTF8 role names, exact public role flags/comments/limits,
source/copy readbacks and retained/retry role drift refusals. A role also referenced by a local table
must remain unsupported even if database-attested. Verify sibling/global references do not enter
auxiliary inventory and existing builtin roles are read back rather than created or altered.
Also cover database owner, settings, comments and
locale forms, with exact database metadata readback. Serialization qualification uses the original
source/copy startup prefixes to read back effective UTC+hex under conflicting cluster and role defaults.
A source with Bangkok timezone and escape bytea output must preserve exact typed timestamp instants,
arrays/ranges, wall timestamps and binary values through the encrypted custom archive and stock restore;
raw and canonical dump hashes must agree using the fixed read-only profile. Actual copy data mutation
must still refuse. Source/sibling data and default settings, the explicit Bangkok date, and migration
CLI session arguments must remain unchanged; synthetic GUC variations do not attest production defaults. Use the controller's pinned Debian13/trixie
PostgreSQL18.6 image, including a genuine builtin `C.UTF-8/C.UTF-8` source where supported, to expose
OS-dependent locale canonicalization. The image contract test binds the source client, copy server
and archive validator to the same immutable image; it does not replace native fidelity evidence.
Failures after database creation and during
restore must leave the copy unusable, prevent CLI/proof publication, preserve source/sibling bytes,
and clean only owned resources. The portable coordinator test checks fixed `--create` maintenance-DB
arguments with `--transaction-size=2147483647` and without `--single-transaction`, original
producer/consumer exit receipts, exact metadata refusal and cleanup. Native qualification must show
schema creation and COPY share a transaction for variable-width PLAIN, dead-tuple/update and TOAST
fixtures, with complete raw/canonical equality and preserved database properties. Fresh restore-failure
evidence must verify table DDL/data rollback, independently committed database/property boundaries,
no CLI/proof, exact cleanup and successful retry from the valid original archive. Earlier autocommit
fault evidence showing an externally committed table prefix is not applicable to this constructor.
Portable checks do not replace actual encrypted-archive qualification.
Cover all-current and mixed inventories, canonical
history holes/checksum drift, wrong date/selection hash, missing/wrong keys and corrupt archives,
child failure/unknown exit, controller loss, exact owned cleanup, and retention without expiry
before completion. Never substitute a fake controller result for this real restore acceptance,
or point these fixtures at a shared or production database.

The composed HTTP cases use real tenant sessions, CSRF, current permission generations and owning
providers. They verify exact offering/group impact and digest binding, sibling/context preservation,
frozen Result/correction and nested term/year aggregate cleanup, saved Supervision detachment,
Attendance/Behavior reconciliation, terminal notification receipts and durable evidence-file cleanup.
A fault at the final source DELETE rolls all owners back. An aborted HTTP request retains accepted
admission through commit; queued saves and permission/session revocation remain serialized.
Concurrent scoped and global zero-effect Behavior cleanup invalidate a previously confirmed digest.
Cleanup reference locks precede the Behavior mutex and remain available in closed academic contexts.

Current zero-demand saves preserve Catalog metadata, groups, current teachers, actual rosters and
saved scores. Existing saved lessons remain until explicitly removed; new zero-demand placement is
refused. Curriculum preparation previews current configuration without writes, preserves retained
manual/generated group identities, binds source changes and idempotency, and never copies actual
student membership, scores, invigilation or Supervision evaluations into another term.

Actual roster dates remain independent facts. Attendance synthesizes unsaved lessons only for
Bangkok today. Past lesson reads, choices and finalization use materialized saved sessions and
immutable rosters; current timetable edits cannot reconstruct an old unsaved round. Known counted
saved unchecked rosters still receive midnight auto-absence, with existing generation, progress,
count overrides, explicit results and closure guards. Arrival and special dated sources retain their
own rules. Face-scan cases require the existing test `ENCRYPTION_KEY` configuration.

Historical001–155 migration fixtures are separate exact-boundary SQL rehearsals. The retained
087/088/089 and150→151 targets validate their immutable migration behavior, refusal, atomic rollback
and retry at that boundary. They do not call retired runtime providers or stand in for157 acceptance:

```bash
./scripts/test_backend_school.sh --integration delivery_versions -- --test-threads=1
./scripts/test_backend_school.sh --integration delivery_draft_lifecycle -- --test-threads=1
./scripts/test_backend_school.sh --integration publication_revision_migration -- --test-threads=1
```

Against a ready local production preview, run current registry, placement and source-refresh flows
from `frontend-school`:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test \
  tests/e2e/homeroom-delivery-workspace.spec.ts \
  tests/e2e/delivery-offering-route-loading.spec.ts \
  tests/e2e/timetable-version-workspace.spec.ts \
  tests/e2e/timetable-board-templates-region-loading.spec.ts \
  tests/e2e/timetable-drag-board.spec.ts \
  tests/e2e/timetable-teacher-board.spec.ts \
  tests/e2e/timetable-whole-school-overview.spec.ts \
  tests/e2e/timetable-dense-board-layout.spec.ts --project=chromium --workers=2
```

The historical filename `timetable-version-workspace.spec.ts` now exercises the current singleton.
Fixtures use synthetic staff/resources and generated API shapes. Delivery edits invalidate the
current native collaboration source and reconcile clients before they reload current metadata and
assignment authority; management views retain saved inactive teacher assignments for correction.
Use protected tenant copies for operational rehearsal. Disposable-schema checks prove neither a
production migration nor deployed application acceptance.

For application-selected roster and Behavior runtime providers, run the owning database fixtures:

```bash
./scripts/test_backend_school.sh admission::application_service_tests -- --test-threads=4
./scripts/test_backend_school.sh lifecycle_student_deactivation -- --test-threads=4
./scripts/test_backend_school.sh behavior_refresh_runs_after_committed_settings_only
```

These exercise same-transaction roster visibility, rollback of enrollment/account/academic changes,
completed-receipt replay, and Behavior refresh only after a committed, authorized, CSRF-checked
mutation. Compare application, Attendance and Delivery source edits on the same toolchain and target
when evaluating these provider boundaries. Delivery remains transitively used by Students through
Timetable; removing a direct manifest edge does not imply the entire rebuild path disappears.

The six `school-academic-*` crates own Core, Delivery, Timetable, Assessment, Results, and
Lifecycle respectively. Lifecycle and Supervision expose dev-only integration-support features
only for root tests that intentionally span domain owners; the normal release graph must keep
those features disabled. The application supplies external readiness, timetable consequence,
result-lock, notification, cache, and realtime adapters without duplicating crate-owned SQL.
Assessment also owns exam scheduling models and services, including live current schedule views and
transaction-scoped lifecycle operations. Its pure tests run with
`cargo test -p school-academic-assessment --lib`; the existing application exam-schedule
database fixtures continue to exercise the HTTP/lifecycle adapters and shared transactions.

Assessment coordinators, Gradebook, Learner Evaluation and Results share typed current Delivery
teacher providers in the exact offering/year/term context. Active staff accounts determine access
and eligibility; saved assignment identity and primary roles remain stable on unchanged saves.
Real teacher/role changes revoke prior assigned access and invalidate confirmations without deleting
scores or responses. Existing school, organization, assigned and own authorization unions,
coordinator rights, lifecycle locks and official Results history remain independent guards.

```bash
./scripts/test_backend_school.sh --package school-academic-assessment --lib -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::services::assessment_ -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::gradebook -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::learner_evaluation -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::results -- --test-threads=1
```

These cover readonly current projection, exact-context and scan-budget refusal, canonical names,
active accounts, multiple primaries, replaced confirmers, unchanged teacher-save confirmation
preservation and current empty-group obligations until explicit physical deletion. Historical146/150
coordinator migrations keep exact-version SQL assertions and do not select a current business version.

The Operations `benchmark` task calls [Backend Build Benchmark](../.github/workflows/backend-build-benchmark.yml) and uses
the pinned Docker builder for both backends. It records repeated source-changing Cargo/link
times, binary size, unchanged persistent-target reuse, and exact School OpenAPI equality.
Compiler options apply only to the final application binary; dependency optimization stays unchanged.
Select `options={"backend":"both","samples":"2","variants":"default,cgu64"}`;
the optional `opt2` and `cgu256` variants are experiments, not production settings.
Each case primes its compiler flags before two to five timed source changes and links exactly once.
School also measures Academic HTTP and attendance domain changes under the default profile.
The shared selector in `scripts/backend_benchmark_source.sh` resolves the Academic probe to
`school-academic-core-http/src/core/handlers.rs` beneath `backend-school/crates`, with historical
combined-crate and application-handler fallbacks for earlier snapshots. Probes append a public
constant with a distinct sample value so each timed sample changes Rust source beyond a comment.
Artifacts include per-unit Cargo times, actual linker flags, binary sizes, CPU/toolchain identity,
and the original builder's cache evidence separately from warm Cargo measurements. All School
exports must equal the default-profile OpenAPI, including across compiler variants. Documentation
exports compile the same source with `api-docs` in a separate debug target outside timed builds;
they do not enable documentation in measured production artifacts or alter release fingerprints.
Use `options={"backend":"backend-school","samples":"2","variants":"default,api-docs"}`
to compare default production compilation with documentation enabled on the same source and runner.
Both cases measure application and Academic HTTP edits; feature/dependency priming is separate.
The final diagnostic compilation records compiler pass times and monomorphization estimates.
Academic HTTP routes use concrete `Router<AcademicCoreHttpState>`, `Router<AcademicDeliveryHttpState>`,
`Router<AcademicAssessmentHttpState>`, `Router<AcademicTimetableHttpState>`, `Router<AcademicResultsHttpState>`
and `Router<AcademicLifecycleHttpState>` factories in their six owning transport crates.
The application binds each narrow state before merging routers and applying the shared session boundary;
this prevents the executable from regenerating domain handler futures and HTTP encoding.
Route ownership guards and protected-router tests cover this boundary. Compare source-changing
application and Academic HTTP builds before changing the factory's compile scope.
For a paired route-factory comparison against an exact baseline commit, select
`options={"backend":"backend-school","samples":"2","variants":"default,http-routes","baseline":"<40-character SHA>"}`.
This freezes the complete `src`/`crates`/Cargo graph from both Git inputs and measures application-only
and Academic HTTP edits at the same `/app` source path and persistent target. Graph swaps normalize
source mtimes without changing bytes. `scripts/validate_backend_benchmark_source.py` resolves the
Git revisions and compares manifest profile maps and external lockfile package identities.
The `http-routes` branch in `backend-build-benchmark.yml` separately enforces its changed-file allowlist.
Graph priming and pristine reset builds between owner families remain outside timed samples.
Use `options={"backend":"backend-school","profile_only":true,"variants":"default"}`
to collect only the compiler profile from the exact production builder. This mode skips warm
comparison samples; it does not establish a speed improvement. Pass timings and monomorphization
size estimates identify expensive generated code. The benchmark imports the canonical backend cache without exporting it.
Actions displays a bounded timing table; full per-unit JSON and compiler evidence stay in the
downloadable artifact, avoiding GitHub's 1 MiB step-summary limit.
It enables diagnostic `-Z` options with `RUSTC_BOOTSTRAP=1` only for the selected binary's
rustc invocation in the disposable benchmark container. Cargo and dependency build scripts keep
their ordinary environment and fingerprints. That compilation is excluded from warm sample means and never produces a release
artifact. Production builds keep the pinned stable compiler and normal release flags.
The container keeps a two-CPU quota and two Cargo jobs throughout. Compare compiler variants
sequentially on one runner before attributing a change to a flag: different hosted machines
can produce substantially different timings. A runtime performance claim requires a separate
representative load test; exporter equality establishes the API contract only.

To compare the bounded application-owned schema registry against its preceding source, select
`options={"backend":"backend-school","samples":"2","variants":"default,api-batches","baseline":"<exact-40-character-SHA>"}`.
The comparison refuses any other backend source, manifest, lockfile or Dockerfile difference.
It restores the baseline production builder, then replaces only `src/api_contract.rs` in the same
container. Flag priming is separate, both cases use unchanged release settings, and every export
must equal the baseline document. This paired mode measures application-source changes; the normal
benchmark mode retains the Academic HTTP and attendance invalidation cases.

Explicit schema registration uses bounded constructors in `src/api_contract.rs` to limit one
generated function's optimiser and stack workload. Keep each group near 64 registrations and
preserve their order when adding types. Later explicit declarations override earlier explicit
declarations; handler-derived schemas retain priority over the combined explicit registry.
The precedence regression and full generated-contract check protect both rules. The application
continues owning the entire OpenAPI composition, and the exporter runs without runtime credentials.

The Operations `http-benchmark` task calls [Backend HTTP Boundary Benchmark](../.github/workflows/backend-http-boundary-experiment.yml) and
compares a selected baseline commit with the workflow's candidate commit. Its default baseline is
`2dd8a55675de48d7a24dfad2419b246238ccf6e2`, the last combined Academic HTTP graph; the input remains selectable.
Both use
the production Docker builder, two CPU quota, the same release profile, and one persistent
Cargo target at the same `/app` source path, replacing the complete frozen source/Cargo graph
between cases and normalizing its source mtimes. The same input validator checks resolved revisions,
manifest profile maps and external dependency identities. This full-snapshot comparator does not
reject every unrelated Rust source change: review the complete commit diff and attribute measured
differences to the entire compared snapshots while profiles and external dependencies remain fixed.
It makes two source changes in each of the application, Academic HTTP,
Certificates HTTP, Navigation, and Notifications owners. Initial dependency/graph priming,
unchanged target reuse, compiled package names, binary sizes, Cargo timing reports, and
exact OpenAPI equality are recorded separately. The source-changing comparison disables
the compiler wrapper to measure Cargo invalidation; graph priming and pristine resets between owner
families are untimed. Production sccache hits/misses must be
assessed in the actual image-build artifacts.

`school-workflow`, `school-question-bank`, `school-admission`, `school-supervision`,
`school-students`, `school-staff`, and `school-calendar` own their domain models, policies where
applicable, persistence, business rules, and focused tests. Root keeps HTTP/OpenAPI composition,
cross-domain deletion and side-effect orchestration, Calendar notification scheduling, and Parent
aggregate views. Keep database-heavy package suites at no more than eight threads when they share
a disposable PostgreSQL instance.
`school-workflow-http` owns Workflow's concrete HTTP state/routes/handlers and PDF/file renderer.
Workflow core retains document-validation/signing-label contracts and transactional business
operations; its Budget/Staff Leave consumers do not depend on that concrete renderer. Include
both Workflow owners when selecting their transport, PDF, permission or correspondence fixtures.

`school-staff-leave` owns the Staff Leave package and integration fixtures. From the repository
root, run `./scripts/test_backend_school.sh --package school-staff-leave -- --test-threads=4` for
validation before checkout, policy versions, quota, replay, rollback, evidence, approval and
cancellation. The package also checks manager-only access to reference presets and their scoped
opt-in defaults, and domestic official travel across fiscal years without leave-quota charges.
Companion cases cover active staff eligibility, recipient-only confirmation against the
submitted revision, replay, resubmission and the approval gate. Staff's public identity
and career provider fixtures run with
`./scripts/test_backend_school.sh --package school-staff staff_identity -- --test-threads=1`; they
cover active-Staff eligibility, explicit-date winner ordering, nullable facts, same-connection
visibility and rollback. Its invalid-code unit preserves the original typed validation error.

Run `./scripts/test_backend_school.sh --integration staff_leave_coverage -- --test-threads=2`
for application-level reciprocal and own-subject coverage, concurrent reservations, source guards,
Daily Teaching and Attendance. The official travel case reserves the requester and companions,
including a companion without lessons, and verifies that the original instructor teaches the
return leg of an exchange. The legacy preservation fixture compares requests, revisions, content
hashes, approval signatures and linked file records before migration and after replay through the
current migrations, including [migration 170](../backend-school/migrations/170_staff_leave_official_travel.sql).
To isolate preservation, add the filter `coverage_migration_preserves_legacy_documents_revisions_and_hashes_without_backfill`.
Run `./scripts/test_backend_school.sh permission_coverage_staff_leave_coverage_uses_real_session_tenant_and_csrf_boundary -- --test-threads=1`
for the real cookie, CSRF, permission and tenant boundary. Use the shared local Cargo resource
profile documented above.

Run `./scripts/test_backend_school.sh --integration staff_leave_lifecycle_obligations -- --test-threads=1`
for term/year closure checks against reserved teaching and owed reciprocal returns, including
same-day intervals, optional terms and stale readiness previews without materialized Attendance.

`school-file-contracts` owns the unchanged provider-neutral values, `PlatformFile` and the File
authorization contract; serialization/schema tests remain with those definitions. Its consumers
import contracts directly. `school-file-platform` owns file inspection, purpose/object-key policy, repository,
storage and malware-scanner implementations, lifecycle operations, runtime configuration, and
reconciliation. Its package tests exercise canonical migrations through a dev-only
`school-test-db` edge. Axum handlers, wire models, tenant/actor resolution, cross-domain
relationships, and cross-domain file authorization remain in the application package.

`school-crypto` is the only application-field encryption and blind-index implementation.
`school-fonts` owns the school font library and its typed staging relationships.
`school-certificates` owns certificate policy, layout, issuance, rendering, verification, rate
limiting, and purge behavior. `school-certificates-http` owns its handlers and API declarations;
the application composes OpenAPI and supplies the cross-domain file-deletion adapter.
The six Academic HTTP crates own their domain's handlers and concrete route factories; Core and
Delivery own catalog/curriculum/roster and offering/change-set access policies respectively.
The academic domain crates retain business logic and transactions. `school-academic-realtime`
contains only the shared event/port contract; Timetable HTTP owns the socket manager and uses
one application-composed collaboration runtime for HTTP, sockets and facility invalidation.
Every transport owner receives concrete narrow state through application-owned `FromRef` implementations.
`school-auth-context` owns the shared session-derived request context, tenant-origin resolution,
client-address checks, and cookie/CSRF helpers. Application middleware and HTTP consumers call it
directly with the existing `AuthRuntime` and shared permission and identity caches. Navigation owns
menu persistence, templates, route synchronization and feature toggles; Notifications owns persistence,
tenant/user events, the publisher and Web Push. Startup, routing and middleware remain in the application; Timetable HTTP owns Academic realtime
connection management. Use at most eight test
threads for the database-heavy font and certificate package suites so concurrent migration
fixtures do not exhaust the disposable PostgreSQL instance.

The static architecture suite owns backend-only boundaries such as tenant request context, thin handlers, service/database separation, permission invalidation, structured logging, and realtime identity.

For the Staff directory/Timetable boundary, run the application-owned fixtures through the local
Docker database runner:

```bash
./scripts/test_backend_school.sh migration_060_subject_group_projections_support_timetable_load -- --nocapture
./scripts/test_backend_school.sh integration_tests::academic::services::timetable_block_service_tests -- --nocapture --test-threads=4
./scripts/test_backend_school.sh concrete_academic_routes_preserve_session_tenant_csrf_and_permission_boundaries -- --nocapture
```

The projection fixture traverses the real application adapter and Staff query, covering active,
date-effective, deduplicated affiliations, unknown users and an empty selection. The workspace
fixture checks directory injection, bounded distinct user IDs, retained group data and propagation
of provider failures. The protected-router fixture exercises the production application composition and all six concrete
Academic states, including public/personal routes and the question-bank nesting. The existing
public transport fixture verifies shared auth caches and pointer identity across all six realtime
ports, socket manager and collaboration runtime. The Delivery change-set policy provider fixture
checks exact ordered IDs, empty/missing sets and Read/Manage grants and denials.
Lookup DTO ownership changes also require the canonical API export comparison and the existing
Administration lookup and Certificate transport checks; wire schema names and serialization stay
unchanged. Before-and-after compile comparisons must prime each graph separately, use the same
toolchain/host/release flags and at least two source-changing samples for both the executable and
Staff service. Record rebuilt packages as well as wall time; warm Cargo results do not measure
complete build/push/deployment time.

### Current academic operations and Timetable collaboration

Use the owning disposable PostgreSQL runner and the pinned Rust/Node toolchains. Run
current-source migration, Delivery, Exam, Lifecycle and composed cascade cases with the
matching default and `api-docs` production compilation. Generate contracts from the accepted
Rust source; never edit generated outputs. Serialize Cargo and generators with source writers
and reuse the existing target directory.

```bash
./scripts/test_backend_school.sh --package school-migrations --test current_academic_operations -- --test-threads=1
./scripts/test_backend_school.sh --package school-academic-delivery -- --test-threads=2
./scripts/test_backend_school.sh --package school-academic-assessment -- --test-threads=2
./scripts/test_backend_school.sh --package school-behavior --test database lesson_ -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::academic::services::timetable_collaboration_tests -- --test-threads=2
cargo check --manifest-path backend-school/Cargo.toml -p backend-school --features api-docs --locked
node --test scripts/tests/migration-completion-gate.test.mjs
```

Prove normalized one-current-set authority, explicit term isolation, stable retained identities,
trigger-owned revisions, inactive teacher visibility versus active-account access, unchanged
teacher no-op confirmation/score preservation and real teacher-change invalidation. Exam
workspace reads must project current eligible sources without inserting rows; placement saves
must revalidate current eligibility, duration, seats and conflicts. A round remains visible and
editable without publication. Lifecycle preparation must retain current aggregate admission
through its outer commit, including absent-target creation and pristine singleton reuse.

Current collaboration retains proof/session isolation, exact accepted replay, cancellation-safe
commit, revoked authorization, no-op epoch stability, conflict leases and truthful current
workspaces. Real session/HTTP/native WebSocket cases must use the injected runtime, opaque
cookies and CSRF. Removing placements must physically remove owned children and detach only
Supervision's exact source link while preserving saved context and evaluations. In-memory
delete deltas are technical replay signals rather than stored business history.

The app-composed deletion cases must exercise real providers, exact school scope, stale
context/revision/digest, late rollback, other-group/context preservation, consumed notification
receipt preservation, exclusive evidence identity and late-upload ownership, source-bound Behavior refusal and canonical
cap redistribution. Include concurrent cleanup versus confirmed impact, queued save versus
delete, and HTTP disconnect after admission; cancellation cannot release the gate before the
actual commit. Separate fake-port unit tests do not establish cross-owner cascade acceptance.

### School session authentication

Run the shared HTTP request adapter's own cookie, origin, client-address, tenant lookup and
typed-context fixtures from the repository root:

```bash
cargo test --locked --manifest-path backend-school/Cargo.toml -p school-auth-context --lib
```

Session changes require the schema, repository, service, HTTP/middleware, and realtime
boundaries—not only a login happy path. From the repository root, run the crate-owned schema,
repository, cache, and service tests against disposable PostgreSQL:

```bash
./scripts/test_backend_school.sh --package school-auth session_schema_tests -- --nocapture --test-threads=8
./scripts/test_backend_school.sh --package school-auth session_repository_tests -- --nocapture --test-threads=4
./scripts/test_backend_school.sh --package school-auth session_cache_tests -- --nocapture --test-threads=8
./scripts/test_backend_school.sh --package school-auth session_service_tests -- --nocapture --test-threads=4
```

From the repository root, use the disposable local PostgreSQL runner for application-owned HTTP,
realtime, profile/File Platform, and cross-domain behavior:

```bash
ENCRYPTION_KEY=$(openssl rand -hex 32) ./scripts/test_backend_school.sh integration_tests::auth::session_http_tests -- --test-threads=4 --nocapture
./scripts/test_backend_school.sh integration_tests::auth::profile_integration_tests -- --nocapture
./scripts/test_backend_school.sh integration_tests::auth::staff_integration_tests -- --nocapture
./scripts/test_backend_school.sh --package school-academic-timetable-http websockets::security_tests -- --nocapture
```

The profile suite invokes the production application adapter through `dyn ProfileUpdatePort`.
It checks promotion and profile acceptance together, existing-image omission/same/replacement/null
semantics, exact foreign-owner/purpose/readiness refusals, rollback after promotion and surfaced
repository cleanup failure after commit. Its cleanup observer requires the detached-file lifecycle
transition to see the committed new profile and retained image. Synthetic unbound storage namespaces
remain durable retry work rather than being reported physically deleted. The session HTTP suite
also exercises real `build_app` profile attachment and a counted injected port to prove session,
tenant and CSRF refusal happens before the command. Error-mapping units need no database:

```bash
cargo test --locked --manifest-path backend-school/Cargo.toml --bin backend-school adapters::auth_profile::tests
```

The session-auth HTTP target also exercises encrypted Student Care data. Generate a fresh
test-only key for that command as shown; never use a production encryption key.

The auth tests cover side-effect-free validation, no idle extension from ordinary/realtime checks,
idle-deadline/last-seen updates no more than once per five minutes, no redundant validation read after guarded
metadata publication, absolute clamping, unknown/idle/absolute/revoked/inactive denial, and
CSRF/tenant/expected-session fences before any touch, staging or pending promotion. Rotation
regressions retain a valid current credential after a lost reply, resend the same pending credential,
round-trip PostgreSQL microsecond timestamps, accept quiet pending sessions, promote once under
concurrency, enforce the exact 60-second previous grace, invalidate warm old-current cache entries,
clear pending during password/revocation operations and roll back three-column digest collisions.
Cache tests independently count read closures and fence late fills, publication, permission changes,
journal overflow, tenant boundaries and local expiry. These fixtures use synthetic users only.

From `frontend-school`, verify the browser security boundary and client state:

```bash
node --test tests/static/session-auth-contract.test.mjs \
  tests/static/account-security.test.mjs \
  tests/static/auth-session-state.test.mjs
E2E_SESSION_USERNAME='dedicated-disposable-account' \
E2E_SESSION_PASSWORD='provided-at-runtime' \
npx playwright test --list tests/e2e/login.spec.ts tests/e2e/session-security.spec.ts
```

Activity browser tests use trusted input and synthetic session deadlines; retain existing auth/realtime checks and timetable read counts. Regenerate and verify wire types using the [API-contract recipe](#api-contract). Mocked browser tests do not establish deployed authentication or TLS.

The destructive `session-security.spec.ts` account must be dedicated and disposable because the suite intentionally revokes a selected browser and then logs out every session. Never fall back to `SMOKE_*`, normal `E2E_USERNAME`/`E2E_PASSWORD`, or an operator account for that file.

## Backend Admin

From `backend-admin`:

```bash
cargo fmt --all -- --check
cargo test
cargo check
```

Use focused test filters first when changing a handler, client, or service.

## Frontend School

The appearance backend uses the owned disposable database fixture. From the repository root:

```bash
CARGO_BUILD_JOBS=2 ./scripts/test_backend_school.sh --package school-administration appearance -- --nocapture
CARGO_BUILD_JOBS=2 ./scripts/test_backend_school.sh --features api-docs integration_tests::school::public_tests::public_http_reads_need_no_session_and_keep_tenants_and_private_routes_separate -- --nocapture
```

From `backend-school`, run `cargo test --bin backend-school --features api-docs api_contract::tests -- --nocapture`
for closed appearance schemas. These focused cases cover strict validation, revision conflicts,
logo preservation, singleton migration refusal, public tenant isolation, read/update permission
separation, missing rows, session/CSRF checks and JSON error envelopes. Use the pinned Rust
toolchain and one shared target directory; do not point fixture recipes at tenant databases.

School appearance uses a self-hosted frontend and local mock tenant backend; it needs no real
student data or credentials. From `frontend-school`, run:

```bash
node --experimental-strip-types --test tests/runtime/design-appearance.test.ts tests/runtime/school-appearance.test.ts tests/runtime/color-picker.test.ts
node --test tests/runtime/server-appearance-worker.test.mjs
npx playwright test tests/e2e/school-appearance.spec.ts tests/e2e/school-surface-contrast.spec.ts --project=chromium --workers=1
```

The focused suite covers the canonical contrast/CSS serializer, exact selected fills with readable
text/hover/boundaries, keyboard RGB and pale presets, responsive form spacing, per-document tenant reads,
ETag revalidation, bounded failure, stale font preparation, same-revision font retry,
delayed CSS/fonts before first paint, an unused stalled legacy bootstrap URL, independent
CSS fail-open when the inline bootstrap cannot execute, personal mode,
role/public pages, persisted settings, a fresh browser, SPA navigation, denied reads/writes
and explicit conflict review. Install the pinned Playwright Chromium and its required host
libraries before execution. Shared layout guards assert the density token owners; browser
checks retain explicit utility overrides rather than requiring one fixed spacing value. The surface-contrast suite checks actual shared fields, thin quiet control outlines, keyboard focus and persistent selected states, plus the real Attendance select/edit/save workflow and public/staff/student consumers at 390, 614 and 1543 pixels in both modes. It covers the three school palettes and pale, white and dark custom fills, and saves synthetic screenshots in Playwright's per-test output directories. Set `E2E_ARTIFACT_DIR` to collect screenshots in an explicit directory. Public pages retain their existing light appearance under either system preference. Neutral surfaces follow the pre-appearance design independently of school palette; card/table/input outlines remain thin and subtle. Browser checks distinguish persistent selection from hover without inset underlines, retain visible keyboard focus and check readable text and exact primary fills with contrast-safe boundaries.
The Workers fixture runs the real stylesheet handler under the Cloudflare runtime, checks fresh
tenant settings on repeated reads and rejects redirects instead of silently accepting another
origin. Browser font cases inspect actual custom glyph fonts for course codes, numbers, shared
exam controls and notifications across all three school fonts, desktop/mobile layouts and SPA
saves; a hard refresh of the saving document and a fresh browser both retain persisted settings.
Technical monospace and KaTeX typography remain separate.

`npm ci` installs the app toolchain (TypeScript 6) and the private `tools/api-contracts` workspace (TypeScript 5 required by `openapi-typescript`). The API generator resolves its CLI from that workspace; keep its peer dependency isolated when upgrading app tooling.

`runed`, used by the UI primitives, still declares an optional Kit 2 peer for its separate Kit utilities. The scoped override selects Kit 3 for the portable utilities used by Bits UI and Svelte Toolbelt, which do not import `runed/kit`. The Kit-specific utilities still use retired Kit APIs; do not import `runed/kit` into the applications until upstream supports Kit 3. Verify the installed graph with `npm ls @sveltejs/kit svelte vite typescript --all` and run the mocked browser acceptance after dependency changes.

From `frontend-school`:

```bash
npm run lint
PUBLIC_BACKEND_URL=http://localhost:3000 npm run check
npm run test:menu-sync
npm run test:route-loading
npm run test:static
npx tsc --project src/service-worker/tsconfig.json
```

Spreadsheet fixtures cover displayed values, zero-padded IDs, literal formula text, CSV quoting, template widths, and multi-sheet rejection. From `frontend-school`:

```bash
node --test tests/static/spreadsheet.test.mjs tests/static/certificate-importer.test.mjs
PUBLIC_BACKEND_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/certificate-import-review.spec.ts --project=chromium --workers=1
```

Against the production preview described below, run `admission-final-region-loading.spec.ts` and `admission-exam-room-region-loading.spec.ts` for student-ID import, template downloads, room exports, and print popups that must render a markup-bearing applicant name as text. These use disposable mocked data and do not mutate a tenant.

Exam-room print and admit-card documents are written into a same-origin popup from applicant-controlled names, so `exam-room-print.test.mjs` checks the escaped output, that every `${…}` in `exam-room-print.ts` is escaped or a composed fragment, and that neither frontend's `src` contains a raw HTML sink (`{@html}`, `innerHTML`/`outerHTML`, `insertAdjacentHTML`, `setHTMLUnsafe`, `createContextualFragment`, `srcdoc` or HTML `DOMParser`). Every `.write(` call site must be one of the listed exact statements: the two escaped print documents and the file-transfer stream writes. The guard is textual, so the e2e print test remains the behavioural check. From `frontend-school`:

```bash
node --test tests/static/exam-room-print.test.mjs
```

The public school homepage and `/executives`, `/management-groups` and `/subject-groups` directories use disposable API fixtures for streamed loading, regional retries, empty states, standalone mobile/desktop navigation, larger portraits and centering of every member row in both themes. Pure organization tests cover highest-role selection without deputies, tied leaders, same-name colleagues, combined responsibilities, vacant groups and leaf-work membership. Rust tests use isolated tenant schemas and the real router to verify anonymous access, tenant isolation, current enrollment/room movement, staff position counts, current members of every position and directory-only person keys across memberships. Run:

```bash
# Repository root
./scripts/test_backend_school.sh integration_tests::school -- --nocapture
# frontend-school (the browser specs start their own local servers)
node --experimental-strip-types --test tests/runtime/public-school-organization.test.ts
node --experimental-strip-types --test tests/runtime/public-school-seo.test.ts
npx playwright test tests/e2e/landing-page.spec.ts --project=chromium --workers=1
npx playwright test tests/e2e/admin-landing-page.spec.ts --project=chromium --workers=1
```

The central public discovery checks use `cd frontend-admin && npm run test:unit`,
`npm run lint`, `npm run check`, and `npm run build`; from `frontend-school`, run
`npx playwright test tests/e2e/admin-landing-page.spec.ts --project=chromium --workers=1`
and `npx playwright test tests/e2e/landing-page.spec.ts --project=chromium --workers=1`
in separate processes so their SvelteKit environments do not share cached configuration.
The Admin fixture verifies first HTML metadata/structured data and school links with
JavaScript disabled, account-page noindex, sitemap/robots, pagination and genuine
unavailable-directory errors. `./scripts/test_backend_admin.sh` covers anonymous
pagination, reserved/inactive exclusion, credential-free projection, unchanged
school snapshots and preserved protected-route authorization. Deployment checks
verify only exact apex/www routes and retirement of the old admin alias. After
release, verify both www schemes permanently redirect to the healthy apex; inspect
central and tenant canonicals/sitemaps and request Search Console validation only
after the affected URLs pass. A local success cannot prove Google has reindexed.

The homepage spec also checks the first HTML with JavaScript disabled, unique metadata and H1, safe School JSON-LD, an eight-second identity timeout and successful four-second identity read, concurrent sibling reads, retries, and crawler endpoints. The public logo and favicon resolvers cover single-request current-crest-only selection, a successful ten-second cold favicon response within the fifteen-second budget, cookie omission, Admin-brand fallback for missing/deleted crests, PNG delivery and retryable service failures. Installation checks parse the browser manifest, verify actual 192/512 PNG dimensions, Apple/tab links, missing/deleted-crest fallbacks and rejection of unsupported sizes without backend reads. SEO runtime cases cover tenant-specific canonical/sitemap URLs, the `ชื่อโรงเรียน - ระบบจัดการโรงเรียนครบวงจร` title, normalized description prefix, stable public-branding image versions, separate wide social image/square structured logo, logo fallback, the configured base domain, and exclusion of sandbox/local/preview hosts. The Admin fixture also exercises a four-second directory read so normal cross-region latency does not become a false outage. After release, fetch each production homepage without executing JavaScript and verify its school name, one title/description, its own HTTPS canonical, favicon and sitemap; check `noindex` on sandbox and login, and fetch its `/school-logo` and `/favicon.png` without Origin or Referer to verify anonymous crawler delivery.

The homepage browser fixture also checks wide Open Graph dimensions/type/alt and `summary_large_image` in the initial HTML, escaped school names, menu-derived protected-route previews without identity reads, and anonymous `/og-image.png` requests. The social-image cases verify current-host Origin, ignored caller file/URL queries, cookie omission, real 1200×630 PNG bytes, five-minute success cache, wrong MIME/dimensions/bytes, declared and streaming size limits, rejected redirects, service errors and the fifteen-second timeout with uncached retryable 503 recovery. Explicit route image overrides retain their own image contract in `tests/static/route-preview-meta.test.mjs`. After release, fetch each school's advertised social image anonymously and inspect its current name/crest or designed platform fallback; platform-owned card layouts and crawler caches require external recrawling.

For changes to public crest PNG rendering, run `./scripts/test_backend_school.sh --package school-file-platform favicon -- --nocapture`; this checks portrait/landscape/square input, inspected bytes, PNG dimensions, denied private/non-ready/non-crest files and read-only provider access. Compile the School Administration and Files HTTP consumers and regenerate/check/test the API contracts when the public endpoint changes. The real public HTTP fixture checks current-school selection, PNG delivery, missing crests, ignored caller file IDs, private-file refusal before object reads and tenant separation. The square image conversion uses existing File Platform image inspection and storage limits; no migration or replacement of stored crests is required.
Run `./scripts/test_backend_school.sh integration_tests::school::public_tests::public_http_reads_need_no_session_and_keep_tenants_and_private_routes_separate -- --nocapture` for the real router's anonymous boundary, cross-school rejection and preserved private-file visibility.

Login and app-header layout fixtures also start their own local servers. They cover small and short viewports, optional school branding failures, pending/rejected login, and the remaining header controls:

Keep these self-hosted dev-server specs on one worker when combining them: Kit's generated files share one project directory, so concurrently starting independent Vite servers is not a valid test environment. The production-preview mocked route gate below can use two workers.

Run self-hosted browser specs after `test:static` and `check` have finished, and before starting a build. The static academic-context cases also start Vite in the same project; overlapping them can rewrite generated public environment modules and hot-reload a running browser fixture with the wrong API origin.

```bash
npx playwright test tests/e2e/login-layout.spec.ts tests/e2e/header-layout.spec.ts --project=chromium --workers=1
```

During implementation, run the relevant static file directly:

```bash
node --test tests/static/<area>.test.mjs
```

`test:route-loading` requires every authenticated page to have a completed data-owner review and a primary loader when route-owned. It rejects retired migration allowances and primary mount reads, follows local mount helper calls, and records browser subscription reasons and focused test owners in the inventory. It also guards focused invalidation, safe preload and the absence of generic page-view endpoints.

The staff tools QR workflow uses synthetic staff/student/parent sessions and public branding fixtures. Against the local production preview below, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-tools-qr.spec.ts --project=chromium --workers=2` from `frontend-school`. It decodes downloaded PNGs with the test-only `jsQR` dependency, verifies exact 1024-pixel output and preview/download equality, checks logo validation/retry/supersession, and captures mobile/desktop light/dark states. Pure input validation and catalog menu registration run in `node --test tests/static/qr-code.test.mjs`. Run `npx playwright test tests/e2e/file-download-cors-cache.spec.ts --project=chromium --workers=1` separately for the self-hosted HTTP-cache regression: it first reproduces a CORS failure from a cached branding image, then verifies a fresh byte download succeeds without request interception.

Against the local production preview below, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/reference-page-layouts.spec.ts tests/e2e/staff-home-region-loading.spec.ts tests/e2e/staff-student-region-loading.spec.ts --project=chromium --workers=2` from `frontend-school` for staff dashboard and student details. Synthetic fixtures cover unequal service-card heights without vertical row gaps or clipped links, separation of detail cards, long contact wrapping, mobile/desktop light/dark screenshots, permission visibility, independent retries, retained refresh data, and rejection of superseded person/year responses. These fixtures do not exercise a deployed backend or real student data.

For the Academic Delivery region-loading browser gate, build and preview the frontend with a local API origin in one terminal, then run the mocked Chromium spec in another:

```bash
PUBLIC_BACKEND_URL=http://127.0.0.1:4173 npm run build
PUBLIC_BACKEND_URL=http://127.0.0.1:4173 npm run preview -- --host 127.0.0.1 --port 4173
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/route-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-catalog-route-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/subject-catalog-workspace.spec.ts tests/e2e/facility-workspace.spec.ts tests/e2e/facility-region-loading.spec.ts tests/e2e/table-layout.spec.ts --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-foundation-route-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/curriculum-delivery-alignment.spec.ts tests/e2e/curriculum-publications.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-year-collections-route-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/delivery-offering-route-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/personal-daily-timetable-region-loading.spec.ts tests/e2e/timetable-daily-overview-layout.spec.ts tests/e2e/staff-own-timetable-grid.spec.ts tests/e2e/staff-own-timetable-pdf.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/timetable-board-templates-region-loading.spec.ts tests/e2e/timetable-teacher-board.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/exam-schedule-lists-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-exams-workspace.spec.ts tests/e2e/staff-own-timetable-grid.spec.ts --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/exam-schedule-detail-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/question-bank-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/gradebook-workflow.spec.ts tests/e2e/result-preparation-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-result-locking.spec.ts tests/e2e/result-corrections-region-loading.spec.ts --project=chromium
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-term-aggregates.spec.ts tests/e2e/academic-annual-results.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-promotion-policies.spec.ts tests/e2e/academic-promotion-runs.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-term-lifecycle.spec.ts tests/e2e/academic-year-lifecycle.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/admission-round-region-loading.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/admission-application-region-loading.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/admission-exam-room-region-loading.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/admission-score-region-loading.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-home-region-loading.spec.ts tests/e2e/staff-role-region-loading.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/supervision-management-region-loading.spec.ts tests/e2e/supervision-queues-region-loading.spec.ts tests/e2e/supervision-detail-region-loading.spec.ts --project=chromium --workers=2
```

Academic context visibility and school defaults are independent of operational lifecycle status.
Term weekday and independent bell-copy coverage uses the Core package fixtures:

```bash
./scripts/test_backend_school.sh --package school-academic-core --test term_school_days_migration -- --test-threads=2
./scripts/test_backend_school.sh --package school-academic-core --test term_school_schedule_persistence -- --test-threads=2
./scripts/test_backend_school.sh period_setup -- --test-threads=2
ENCRYPTION_KEY=$(openssl rand -hex 32) ./scripts/test_backend_school.sh activation_context -- --test-threads=2 timetable_block_service_tests publication_source_tests attendance_calendar_can_be_first_save_and_stale_settings_cannot_overwrite_it attendance_guarded_reads_digest_and_archive_work_with_one_connection concrete_academic_routes_preserve_session_tenant_csrf_and_permission_boundaries historical_term_transition_replays_canonical_request_without_rewriting_evidence assessment_migration_150_preserves_populated_data_and_exam_source_identity
```

These exercise populated historical backfill, malformed-preset refusal, first
future-term creation in an active year, fresh nullable-period identities, source
and target revisions, concurrent target copies and transaction rollback. Run the
affected period-setup, activation, Timetable and Attendance cases for their
consumer and authenticated HTTP boundaries. Saved Attendance configurations and
pre-155 receipt replay remain preservation requirements. The final command uses
the test harness's multiple OR filters and a disposable encryption key for the
scan fixture; it also verifies new archive snapshots for unsaved Saturday terms
without rewriting an accepted snapshot.

The focused cases below cover explicit defaults, invalid parent/term selection, preserving existing
URLs and open drafts, stale option reads after an authoritative settings response, separate
visibility/default actions, metadata-conflict review without discarding drafts, and date-free year/term contracts. Run static/type checks before browser
fixtures; do not overlap Vite instances, generation, or the self-hosted public calendar suite.

```bash
cd frontend-school
node --test tests/static/academic-context-contract.test.mjs tests/static/academic-core-cutover-contract.test.mjs tests/static/academic-lifecycle-presentation.test.mjs tests/static/academic-foundation-clarity.test.mjs tests/static/calendar-utils.test.mjs
```

For the Core and Topbar mocked acceptance, run a local dev server with
`PUBLIC_BACKEND_URL=http://127.0.0.1:4173 npm run dev -- --host 127.0.0.1 --port 4173`.
The Topbar dirty-form case imports the loaded dev-store module to register its synthetic draft.
Then, from another terminal in `frontend-school`:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-core-cutover.spec.ts tests/e2e/academic-context.spec.ts --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/delivery-navigation.spec.ts --grep 'creating an activity with groups' --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/curriculum-delivery-alignment.spec.ts --grep 'a missing (course|independent|synchronized) opens' --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/calendar-requests.spec.ts tests/e2e/behavior-workflow.spec.ts --grep 'enrollment year|direct event defaults|manager selects event settings|scheduled behavior cutoffs' --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/admission-final-region-loading.spec.ts --grep 'enrollment shows the round' --project=chromium --workers=1
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-year-lifecycle.spec.ts tests/e2e/academic-term-lifecycle.spec.ts tests/e2e/academic-promotion-runs.spec.ts tests/e2e/academic-promotion-policies.spec.ts --project=chromium --workers=1
```

The lifecycle browser filenames now cover the unified year-management reader, independent
regions and lazy retention settings; direct closure/activation and former-route redirects;
one roster preview/confirmation with five outcomes; stale/ambiguous retry identity and draft
preservation; and the retired policy-route redirect. Their synthetic shared data lives in
`tests/e2e/fixtures/year-management.ts`. Do not restore old policy/calculation/approval workflows
just to retain an obsolete browser assertion. Before browser acceptance, run the focused
source-contract and presentation checks from `frontend-school`:

```bash
node --test tests/static/academic-lifecycle-presentation.test.mjs tests/static/academic-lifecycle-region-loading.test.mjs tests/static/academic-promotion-presentation.test.mjs tests/static/academic-promotion-list-region-loading.test.mjs tests/static/academic-promotion-detail-region-loading.test.mjs tests/static/academic-foundation-clarity.test.mjs tests/static/academic-foundation-route-loading.test.mjs
```

For capacity, future-term bell setup and annual room history, run the typed helper cases and
synthetic browser workflows against the same owned loopback frontend:

```bash
node --experimental-strip-types --test tests/runtime/academic-period-setup.test.ts tests/runtime/academic-batch-loader.test.ts
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-period-setup.spec.ts tests/e2e/homeroom-roster.spec.ts tests/e2e/academic-term-lifecycle.spec.ts tests/e2e/academic-promotion-runs.spec.ts --project=chromium --workers=1
```

The fixtures cover active-year capacity-only payloads, pupil-count bounds, closed-year refusal,
stale revision review with draft retention, hidden planning-year access without year-read
permission, validated exact-room diagnostic links and harmless unknown-room handling,
term-two reuse/clone and independent periods while term one stays locked, exact
term links for timetable draft blockers, grouped calendar/capacity diagnostics and nullable annual
membership history. The roster fixtures assert the complete date-free payload, all five outcomes,
large filtered rosters and exact replay. Intercepted browser APIs establish UI behavior; the owned
PostgreSQL migration and membership suites establish real data preservation and authorization.

Bell-period GET/PUT responses pair the accepted revision and periods from one transaction.
The success-race fixture keeps a saved draft at revision 2 after another writer advances to
revision 3; a later metadata read cannot silently rebase that draft. Run its deterministic
browser case against the owned local frontend:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/academic-period-setup.spec.ts --grep 'successful period save retains its paired revision' --project=chromium --workers=1
```

The delayed schedule-refresh identity case imports the actual Vite development auth store, so
run it on the local dev server, alongside the delayed initial-auth boot case. The owning Core
loader depends on `school:app-identity`; it supplies the new identity's primary promise.
The region binds a promise when its first authenticated consumer is known, retains normal
bootstrap, and rejects reusing that same promise or late mutation results for another identity.
Timetable repair links follow the destination route's actual module permission.

Actual event, placement and Behavior cutoff dates stay in their owning forms.
Current Delivery and curriculum preparation use an explicit term without an offering-date stage;
configuration changes require a matching current source preview.
Calendar targeting selects an enrollment year explicitly; a cutoff is the final inclusive
day of a Behavior cycle, with the next cycle starting the following day. Manual roster preparation sends explicit source/destination year IDs and decisions without civil
boundary fields; annual membership has nullable civil bounds. Historical dated placement and
per-item receipt evidence remain independent. After stopping the dev
server, run the public calendar fixture alone; it owns its API and Vite servers and checks
unrestricted actual month navigation, cross-month search, focused retry and mobile/desktop themes:

```bash
npx playwright test tests/e2e/public-calendar-year-search.spec.ts --project=chromium --workers=1
```

From the repository root, disposable Core integration recipes cover atomic settings/revisions,
concurrent writes, denied permissions and hidden planning defaults, plus populated migration
preservation, explicit attendance dates/notes, scoped target links, refusal and retry:

The context cutover uses `147_academic_context_visibility_defaults.sql` followed by
`148_academic_context_boundary_cleanup.sql`; migration 146 remains the Assessment controls migration.

```bash
./scripts/test_backend_school.sh --package school-academic-core --test context_settings_persistence -- --nocapture
./scripts/test_backend_school.sh --package school-academic-core --test context_migration_preservation -- --nocapture
```

From the repository root, run these focused runtime replay cases separately:

```bash
./scripts/test_backend_school.sh historical_term_transition_replays_canonical_request_without_rewriting_evidence -- --test-threads=1
./scripts/test_backend_school.sh curriculum_preview_apply_is_hash_checked_and_closed_terms_reject_writes -- --test-threads=1
./scripts/test_backend_school.sh delivery_preparation_preview_is_read_only_and_apply_saves_only_current_target_configuration -- --test-threads=1
```

These cases exercise canonical transition replay and current source/checksum binding. Technical
request receipts retain actor, normalized input and accepted output identities; replay cannot
create a new operational version, restore a deleted resource or copy actual records. Historical
147–149 receipt normalization is covered at its immutable migration boundary. Current direct
configuration changes and lifecycle closure invalidate a stale preparation preview without
changing the source term's saved facts.

The facility fixtures cover building-to-room navigation, deep links/history and retained academic
context, lazy and cancelled region reads, separate unassigned rooms, name-only filtering before
client pagination, exact mutation permissions, failure/retry and stale-draft ownership. Room and
building edit fixtures assert omitted hidden fields preserve stored metadata, including zero room
capacity. The shared-table geometry cases verify matching logical header/body edge spacing against
the root font size, readable local overflow, and existing PersonalTimetable `p-0`/responsive padding
overrides. Facility CRUD and geometry run at mobile/desktop sizes in light/dark themes; intercepted
APIs establish browser behavior, not database authorization or production acceptance. Run the
focused source guards with `node --test tests/static/facility-region-loading.test.mjs
tests/static/frontend-layout-components.test.mjs tests/static/documentation-policy.test.mjs`.

The Delivery change-summary and bulk group-setup fixtures use the same local production preview:

```bash
node --test tests/runtime/delivery-bulk-transport.test.mjs tests/static/learning-delivery-change-list.test.mjs tests/static/delivery-offering-route-loading.test.mjs tests/static/delivery-draft-lifecycle.test.mjs tests/static/learning-delivery-workspace.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/homeroom-delivery-workspace.spec.ts tests/e2e/delivery-offering-route-loading.spec.ts --project=chromium --workers=2
```

These synthetic browser fixtures cover a collapsed summary with bounded offering, resource and
individual-difference pages, full-content search, stable command deletion and retained readiness.
Bulk setup covers explicit targets, skipping existing primary teachers by default, explicit
replacement while retaining co-teachers, roster mode selection, authoritative previews, one atomic
apply request, pending dismissal guards, blocked targets, fresh revisions after a conflict and
fresh opening data after individual edits, preparation retry/cancellation and late options after
closing. Mobile/desktop light/dark screenshots are saved in each test's output
directory. Browser interception verifies UI behavior; database atomicity, scope authorization and
canonical grade/room ordering require the Delivery service fixtures above. The transport test executes
the actual API wrapper against separately registered OpenAPI method/path pairs, including refusal
of a preview POST to the apply path. Tracking cases verify returned modes/dates in individual
controls, clean Save state, refusal of older reads, retained genuine drafts and explicit conflict
resolution without an extra read after a returned bulk configuration. A delayed individual-save
acknowledgment cannot cancel a newer read or lower the next request revision. The touch case uses
a mobile context with touch enabled and actual locator taps through preview, cancellation and an
underlying action; viewport-only screenshots remain separate from this modality check.

The retained `academic-teacher-change-handoff.spec.ts` filename now tests direct current teacher
saves: revision conflicts retain unsaved choices, delayed acknowledgments stay bound to the selected
group, and read-only staff use current teachers without management reads or writes.

Physical room-name projections share the existing timetable contracts and display helpers. From
`frontend-school`, run `npm run generate:api-contracts`, `npm run check:api-contracts` and
`npm run test:api-contracts`, followed by:

```bash
node --test tests/static/timetable-block-display.test.mjs tests/static/daily-teaching-display.test.mjs tests/static/academic-timetable-pdf.test.mjs tests/static/timetable-teacher-load-export.test.mjs tests/static/staff-own-timetable-pdf.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/timetable-drag-board.spec.ts tests/e2e/timetable-whole-school-overview.spec.ts tests/e2e/timetable-daily-overview-layout.spec.ts tests/e2e/academic-timetable-pdf.spec.ts tests/e2e/staff-own-timetable-grid.spec.ts tests/e2e/staff-own-timetable-pdf.spec.ts tests/e2e/academic-teacher-change-handoff.spec.ts --project=chromium --workers=1
```

From the repository root, use `./scripts/test_backend_school.sh timetable_block_service_tests --
--nocapture` for the disposable database projection fixtures and `cargo test --manifest-path
backend-school/Cargo.toml -p school-academic-lifecycle room_label_tests` for unique name matching.
The projection fixtures distinguish physical room names from technical codes across group,
homeroom and daily timetable responses while retaining physical IDs; the matching cases reject
blank or ambiguous names. Keep the repository's existing toolchain and database-runner setup.

Run the cross-domain mocked acceptance together against a ready local production preview:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test \
  '.*(region-loading|route-loading)\.spec\.ts$' \
  tests/e2e/gradebook-workflow.spec.ts \
  tests/e2e/curriculum-delivery-alignment.spec.ts \
  tests/e2e/academic-term-aggregates.spec.ts tests/e2e/academic-annual-results.spec.ts \
  tests/e2e/academic-promotion-policies.spec.ts tests/e2e/academic-promotion-runs.spec.ts \
  tests/e2e/academic-term-lifecycle.spec.ts tests/e2e/academic-year-lifecycle.spec.ts \
  --project=chromium --workers=2
```

The staff exam and own-timetable workspace fixtures use synthetic read-only staff data. They cover compact context controls, responsive results in light/dark themes, filters and empty states, keyboard navigation, school appearance, and the absence of management requests or writes. Exam cases also verify all four tabs, round changes, mobile assessment phases, and actual personal duty duration.

For staff self-service timetable readability, run the focused display/PDF helpers and browser
workflow from `frontend-school`:

```bash
node --test tests/static/staff-own-timetable-display.test.mjs tests/static/timetable-pdf-class-label.test.mjs tests/static/timetable-block-display.test.mjs tests/static/staff-own-timetable-pdf.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-own-timetable-grid.spec.ts tests/e2e/staff-own-timetable-pdf.spec.ts --project=chromium --workers=1
```

The grid fixture checks one compact weekly table at 320/390/614/1029/1533px in both themes, with at
least three complete periods at 320px and four at 390px before scrolling. It verifies flat, stacked
lesson entries, separate class and room lines on desktop, configured day and period headers, empty
days, full multiline titles, actual class labels without group aliases, and current-instructor-only
synchronized targets.
It exercises sticky headers, native wheel/touch and keyboard scrolling, main/document geometry at
scroll boundaries, and a single timetable read. Screenshots are saved with the Playwright test
results. The pure helper fixtures preserve student/parent shared-label hiding and existing PDF
shared-period rules. PDF class names use the real projection when no external class directory is
supplied.

Subject catalog and facility workspace fixtures exercise compact filters and bounded results, create/detail forms, scoped capabilities, error and pending draft retention, and late-response ownership on mobile/desktop in both themes. Subject version fixtures also check decimal-string payloads and publication revisions; the two subject-version cases in `academic-core-cutover.spec.ts` cover published-history preservation and conflict draft retention with the current overview, Sheet, grade selector and DatePicker.

Catalog grade snapshots use empty request scope as the intent to save all currently active school
grades. The backend response and stored version contain explicit IDs. From `frontend-school`, run:

```bash
node --experimental-strip-types --test tests/runtime/catalog-grade-summary.test.ts tests/runtime/catalog-version-draft.test.ts tests/runtime/curriculum-catalog-selection.test.ts
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/catalog-grade-snapshots.spec.ts tests/e2e/academic-catalog-route-loading.spec.ts tests/e2e/subject-catalog-workspace.spec.ts tests/e2e/curriculum-delivery-alignment.spec.ts --project=chromium --workers=1
```

The synthetic browser fixtures cover course and activity creation with all or partial grades, a
grade added between options loading and save, fixed publication/reopen coverage after another grade
is added, inactive or unresolved selected IDs, required curriculum-level selection, and corrective
published versions in both quick-add and full structure pickers while old pins remain unchanged.
These cases model server normalization; disposable backend fixtures verify actual persistence.

Mocked route suites block service workers so same-origin requests reach Playwright interception. Confirm preview readiness and warm the server before starting the command; do not edit product files or run another Playwright invocation concurrently.

For deployed readonly route acceptance, use the ignored `frontend-school/.env.e2e.local` (mode `0600`) with HTTPS `E2E_BASE_URL`, `E2E_API_URL`, and pairs `E2E_STAFF_USERNAME/PASSWORD`, `E2E_STUDENT_USERNAME/PASSWORD`, `E2E_PARENT_USERNAME/PASSWORD`. The parent account must have a linked child with academic history in the same tenant. Supply values locally, never in a chat, command argument or Git. Node 24 loads this file explicitly; Playwright does not load it automatically.

```bash
E2E_ROUTE_LOADING_LIVE=1 node --env-file=.env.e2e.local \
  node_modules/@playwright/test/cli.js test tests/e2e/route-loading-live-acceptance.spec.ts \
  --project=chromium --workers=1
```

For staff-only browser measurements, add `--grep 'deployed staff:'` to the command
above and supply local `E2E_STAFF_USERNAME/PASSWORD` for the selected HTTPS tenant.
The [existing spec](../frontend-school/tests/e2e/route-loading-live-acceptance.spec.ts)
measures its full staff route list, including dashboard and students; the account
needs the relevant read permissions and existing academic context for those routes.
The [timing helper](../frontend-school/tests/e2e/helpers/route-performance.ts)
measures request timing, bytes and first useful paint separately. GitHub's
`RUNTIME_PROBE_*` Actions secrets are not local E2E inputs; missing local credentials
leave browser measurements unrun.

The readonly live spec also accepts `SMOKE_USERNAME/PASSWORD` for its staff login when deliberately exported from the trusted Bash-owned `.env.smoke.local`. Do not load a Bash env file containing shell escapes with Node `--env-file`; encode literal values in the dedicated dotenv file instead. It navigates only, then logs out its own newly created session; it never opens mutation workflows or revokes other sessions. It discards one warm-up and records medians from exactly five warm runs with fixed role, permissions, academic context, Chromium and default network, using client navigation with preload disabled. Output contains route templates, region names, durations, bytes and available server phases only. Browser artifacts are disabled. Missing credentials or academic context are explicitly unrun. A missing baseline or query plan prevents claims of production speedup or SQL improvement.

The Delivery spec uses five warm mocked navigations to verify sanitized timing and size summaries. Use the same helper for credentialed, representative environment measurements; keep those results in release evidence rather than committing tenant-specific output.
The catalog spec checks the three route-owned list regions, focused retry, local group patching, and lazy history after create.
The foundation spec checks route-first setup/curriculum regions, focused retry, lazy period reads, and edition creation without owner/grade lookups surviving a stale overview response.
The publication spec covers a published edition opening an amendment, adding term two, publishing the whole edition, reading the baseline unchanged, stale-edition refusal, read-only permissions, independent history retry and superseded selection. It also checks permanent amendment discard, keeping a draft from the confirmation dialog, unchanged publication history and a fresh preview after a conflict. History and discard confirmation layouts run at desktop/mobile sizes in light/dark themes. Native Academic Core service tests additionally verify baseline preservation, live requirement references, concurrent draft reuse, stale tokens, atomic validation failure, immutable snapshots and deferred completeness. Discard cases restore the complete graph and removed live requirement IDs, remove new resources, restore the latest publication, refuse a changed preview or a never-published edition and roll back when an external reference prevents deletion. The delivery apply test verifies source metadata in previews, applied runs and snapshots while retained legacy offerings keep unknown provenance.

Run the pure publication token/source and semantic comparison checks with `cargo test -p school-academic-core curriculum_publication --lib` from `backend-school`. Run the native database cases with `./scripts/test_backend_school.sh curriculum_publication -- --test-threads=4` from the repository root; the CI Academic Core consumer gate includes them in the full service suite. The same workflow runs `BACKEND_SCHOOL_TEST_BIN=seed_sandbox ./scripts/test_backend_school.sh canonical_seed_is_idempotent_across_student_year_and_placement -- --test-threads=1` to verify one visible publication, stable placement identities and preservation of an open staff amendment during repeat seeding.

The curriculum detail spec checks independent edition/level reads, regional retry, invalid or mismatched level refusal, read-only alignment, covered-grade level creation, plan creation and copying a selected published program with conflict handling. Copy and later-year room-selection scenarios cover desktop/mobile in light/dark themes. Database tests additionally verify whole-edition atomic publication, source preservation, semantic term-slot copying, uncovered-grade and stale-revision refusal, migration retry and permission-grant metadata preservation.

For coordinated school release behavior, run:

```bash
node --test tests/runtime/maintenance-controller.test.mjs \
  tests/static/school-release-deployment.test.mjs
node --test ../scripts/tests/pipeline*.test.mjs
node --test ../scripts/tests/worker-release-candidates.test.mjs
```

The push worker browser harness reads the production-built `service-worker.js` unchanged and serves it on an isolated local origin. Build `frontend-school` first, install Playwright Chromium and WebKit with their Linux dependencies, then run:

```bash
npx playwright test tests/e2e/service-worker-production.spec.ts --project=chromium --workers=1
```

This harness launches both browser engines for fresh direct navigation, reload, offline recovery and replacement of an old intercepting worker without losing entered data. Its Push test checks the installed-app icon URL and uses Chromium's full browser channel; Linux WebKit does not expose Playwright's worker evaluation API. Opening activity fixtures in `homeroom-delivery-workspace.spec.ts` block workers and cover central/grouped activation separately. Do not build while a production preview or browser suite is running; restart the preview after changing its build output.

## Frontend Admin

From `frontend-admin`:

```bash
npm run lint
npm run check
npm run test:unit
npm run build
```

## Container Runtime, Installer, and Production Topology

When the VPS installer, canonical Compose runtime, Nginx templates, deployment workflows, or their durable documentation changes, run from the repository root:

```bash
./scripts/pipeline verify --scope deployment
```

This runs ShellCheck/shfmt against the real scripts, installer Bats, pipeline/database-runner and
migration-completion fixtures, deployment source guards, R2 CORS checks, Docker Compose config
resolution and actionlint in Docker. Tests inspect moved implementations rather than workflow
wrappers. Verification pulls digest-pinned PostgreSQL/Nginx from the Docker Official Images mirror
on ECR Public and actionlint from Google's Docker Hub cache, using the same upstream image digests.
Production itself retains rootless Podman; local fixtures and verification use Docker.
Report unavailable dependencies explicitly instead of narrowing the checks.

For focused deployment-runtime work, run:

```bash
bats scripts/tests/installer/runtime_image_retention.bats \
  scripts/tests/installer/deployment_timing.bats \
  scripts/tests/installer/clamd_runtime_matches.bats
node --test scripts/tests/prune-ghcr-versions.test.mjs scripts/tests/pipeline-build-cache.test.mjs
node --test frontend-school/tests/static/deployment-installer.test.mjs
node --test frontend-school/tests/static/documentation-policy.test.mjs
```

The retention tests use only fake Podman and a loopback HTTP server. Cache fixtures cover protected
tags, newest-version retention, the 24-hour grace period, missing packages, denied inventories and
retagging during revalidation. Selector tests cover main-only registry exports, preserved Admin GHA
policy, CLI output and image/evidence wiring. They must not contact the
production VPS, delete a live package version, or replace the manual GHCR dry-run review. Dockerfile
changes also require Docker runtime-target builds and config inspection:

```bash
docker build --target runtime -t schoolorbit/backend-admin:verification backend-admin
docker build --target runtime -t schoolorbit/backend-school:verification backend-school
docker image inspect schoolorbit/backend-admin:verification \
  --format '{{.Config.User}} {{json .Config.Cmd}}'
docker image inspect schoolorbit/backend-school:verification \
  --format '{{.Config.User}} {{json .Config.Cmd}}'
```

Backend release builds use separate BuildKit/sccache namespaces for Admin and School. Main writes
shared release caches; local Cargo targets and npm dependencies stay on each developer's machine.
Frontend bundle keys include source, actual Node version, build recipe and compiled public configuration.
Bundles are hashed and checked again before unpacking. Test targets and release binaries never share
interchangeable cache keys. The offline OpenAPI gate executes the locally compiled `api-docs` binary under
`env -i`, verifying export without runtime configuration while preserving its compiler environment.

The `setup-chromium` action caches the exact installed Playwright version's Chromium headless shell.
It always verifies browser files and launches the browser, including on a cache hit, installing
host dependencies when the runner cannot launch it. School promotion retains its deployed browser mount check; browser E2E suites run locally. Verify a change to the browser setup with
the deployment static guards and the release-scope tests above, then confirm a real headless
Chromium launch; a reported browser cache hit alone is insufficient.

The installer Bats directory includes focused Cockpit coverage:

- `cockpit_provider.bats` exercises Tunnel creation/adoption, ingress, connector IP, CNAME drift, memory-only token handling, and management rollback without deleting Tunnels;
- `cockpit_remote.bats` executes the remote configurator against an isolated filesystem and checks loopback-only listening, root prohibition, mode-`0600` token storage, pinned amd64/arm64 cloudflared artifacts, and idempotency;
- `api_tls_remote.bats` executes the shared certificate owner with synthetic CA/key fixtures for public-chain validation, credential cleanup, staged activation, interrupted-link repair and reload rollback; `pipeline-api-tls.test.mjs` covers latest-attempt gates and queued-runtime refusal;
- `vps.bats` verifies separate SSH stdin streams for the tracked script and secret JSON plus a fresh verification session;
- `orchestration.bats` verifies phase ordering, dry-run mutation absence, publish journaling, resume, standalone rollback, and full migration rollback.

Do not replace these focused files with source-only assertions. The deployment static guard supplements them by preventing Compose, firewall, installer-entry-point, and canonical-document drift.

The completed database transfer is guarded by `scripts/tests/postgres-runtime.test.mjs`;
no Neon client, partial Admin migration or provider-transfer operation may return.
The Admin suite's `database_cutover_cleanup` fixture verifies that migration 009
removes only transfer checkpoint fields while preserving all other school fields,
encrypted credential bytes and prior SQLx checksums, including safe repeat execution.
School's runtime pool regression continues to reject request-time permission DDL.
The `deployment_runtime_verification` cases verify that a held request connection
cannot block the independent deployment check, and incomplete history fails closed.
The tenancy retirement test holds old clones, retires the cached pool, checks that
all old clones are closed, and verifies a fresh pool against the unchanged history.

## Permission Contract

`contracts/permissions.json` defines permission values and metadata. `scripts/permission-code-consumers.json` selects constants for each Rust consumer and test scope. The generator owns the registries, lock, consumer-local `permission_codes_generated.rs` files, and Workflow's generated lookup of eligible management codes and scopes. The generator tests check Workflow eligibility against the canonical action and scope filter and verify that edits outside the projection preserve its generated bytes and write time.

After a permission definition changes, from `frontend-school`:

```bash
npm run generate:permissions
npm run check:permissions
npm run test:permissions
npm run test:static
PUBLIC_BACKEND_URL=http://localhost:3000 npm run check
```

Commit the contract, `contracts/permissions.lock.json`, backend and frontend registries, affected consumer-local Rust permission artifacts, migration when DB permission data changes, and focused authorization tests together. Run `cargo check --workspace --all-targets --locked` from `backend-school` after changing Rust selections to check unit and integration targets as well as production.

### School permission coverage

Exercise policy scope and the actual protected HTTP routes through the disposable database owner:

```bash
./scripts/test_backend_school.sh permission_coverage -- --test-threads=1
cargo test --manifest-path backend-school/Cargo.toml -p school-authorization --lib
./scripts/test_backend_school.sh --package school-workflow --lib -- --test-threads=1
```

After generated API checks, run the pinned frontend type check, focused lint and production build.
Stop the development server before `svelte-kit sync` or a production build, then restart it before
browser fixtures so generated route nodes cannot remain stale. Use a ready local Vite development server for these fixtures: permission-revocation cases import
the existing permission store to exercise live disposal. Run from `frontend-school`:

```bash
E2E_BASE_URL=http://127.0.0.1:5173 npx playwright test tests/e2e/school-permission-coverage.spec.ts tests/e2e/staff-directory-region-loading.spec.ts tests/e2e/organization-region-loading.spec.ts tests/e2e/staff-leave.spec.ts tests/e2e/work-region-loading.spec.ts tests/e2e/settings-region-loading.spec.ts tests/e2e/supervision-detail-region-loading.spec.ts tests/e2e/delivery-offering-route-loading.spec.ts tests/e2e/timetable-daily-overview-layout.spec.ts --project=chromium --workers=2
E2E_BASE_URL=http://127.0.0.1:5173 npx playwright test tests/e2e/admission-score-region-loading.spec.ts tests/e2e/admission-selection-region-loading.spec.ts tests/e2e/admission-final-region-loading.spec.ts tests/e2e/admission-exam-room-region-loading.spec.ts --project=chromium --workers=2
```

These synthetic browser sessions cover create-only staff without authority grants, exact action
controls, mixed resource management and revocation capabilities, own versus school printing,
independent year/term reads and edits, deferred editor choices with permission revocation,
student-year-owned room references, daily-only timetable access, minimal score-track rosters and
action-only admission context and return navigation.
Backend fixtures establish grant escalation refusal and resource scope enforcement; mocked browser
responses establish client behavior rather than deployed authorization.

## API Contract

The local Backend School verification owner also runs curriculum migration preservation/refusal and Academic Core, activation, promotion, delivery and certificate consumer tests with the Docker database runner. Frontend validation includes full lint. Developer machines retain compiled test targets; GitHub prepares release artifacts without repeating these tests.

Rust DTOs and OpenAPI annotations own the wire contract. The tracked output is `contracts/openapi/school-api.json`; generated TypeScript lives under `frontend-school/src/lib/api/generated/`. These are generated files; do not edit generated files directly.

After a documented DTO or endpoint changes, from `frontend-school`:

```bash
npm run generate:api-contracts
npm run check:api-contracts
npm run test:api-contracts
npm run test:static
PUBLIC_BACKEND_URL=http://localhost:3000 npm run check
```

Generation must work offline without database credentials or a running backend.
The generator enables the default-off `api-docs` Cargo feature automatically. Production builds
exclude OpenAPI composition, schema derives and path metadata; the DTOs and Serde wire behavior
remain available. A production binary rejects `export-openapi` with exit code 2 before runtime
startup. To export directly from `backend-school`, use:

```bash
cargo run --locked --features api-docs --bin backend-school -- export-openapi
```

Local verification checks default and documentation-enabled workspace targets, runs the three
domain endpoint-contract tests and Budget HTTP's query-extractor contract with `api-docs`, and
compares generated JSON and TypeScript with Git.

Central catalog start-only revisions use disposable migration and service fixtures:

```bash
./scripts/test_backend_school.sh catalog_year_independence -- --nocapture --test-threads=2
./scripts/test_backend_school.sh subject_revision -- --nocapture --test-threads=2
./scripts/test_backend_school.sh curriculum_current_subject -- --nocapture --test-threads=2
./scripts/test_backend_school.sh catalog_grade_snapshot -- --test-threads=2
./scripts/test_backend_school.sh --integration catalog_grade_snapshots_migration -- --test-threads=2
```

These cases cover fresh schemas without academic years, dates outside or within overlapping
academic years, start-only selection and revision guards, separate activity identities sharing
a name, migration 137→138 preservation of native/imported versions, old nullable expiry and pinned graphs,
unchanged `migrated` meaning, historical year deletion when otherwise unreferenced, retry,
formerly expired eligibility, same-date activity revisions, unknown dependencies/provenance
and disabled-guard refusal. Historical migration fixtures
retain their original schemas and seed retired required fields with test-only SQL; current
catalog writers run only against migration 138 or later. No load test or tenant cleanup is
part of these fixtures.

## Database and Migration Tests

Never edit an applied migration. Add a new sequential file and test it against isolated state.

Routine backend-school database tests run on the developer's computer. From the repository root:

```bash
# Complete root application binary suite; PostgreSQL runs in disposable local Docker.
./scripts/test_backend_school.sh

# Focused database-backed test.
./scripts/test_backend_school.sh --package school-auth \
  session_repository_tests -- --nocapture

# Database-backed seed utility test against the same disposable PostgreSQL boundary.
BACKEND_SCHOOL_TEST_BIN=seed_sandbox ./scripts/test_backend_school.sh \
  tests::canonical_seed_is_idempotent_across_student_year_and_placement \
  -- --exact --nocapture --test-threads=1
```

The runner uses the local Docker engine and rejects remote `DOCKER_HOST`, `CONTAINER_HOST` or `CONTAINER_CONNECTION`, so it cannot accidentally select a remote runtime. Cargo and its compilation cache stay on the computer, while PostgreSQL uses a fresh anonymous disk-backed volume so the complete migration-backed suite is not capped by a 5 GiB data tmpfs. Ensure the local Docker storage has sufficient free disk space. The runner removes its uniquely named PostgreSQL container and associated anonymous volume after success, failure, `INT`, `TERM`, or `HUP`; it never reuses a named volume or prunes unrelated resources. An uncatchable termination such as `SIGKILL` or a host crash can leave these test resources behind and requires exact-target cleanup. It replaces any inherited `TEST_DATABASE_URL` only for the Cargo child and never uses `DATABASE_URL`. Direct Cargo against a persistent database URL is not the routine test recipe.

Tests continue to isolate their schema/data within the disposable database. The local runner removes the whole database container and its anonymous data volume after the command, including on test failure.

`BACKEND_SCHOOL_TEST_BIN` defaults to `backend-school`; set it to another local package binary only
when that binary's tests require the disposable PostgreSQL instance. The value is passed as one
quoted Cargo `--bin` argument and never changes the container or connection boundary. Use
`--package <internal-crate>` instead to test a crate-owned suite; the runner validates the name
against `backend-school/crates/<internal-crate>/Cargo.toml` before starting Podman. A focused filter
must execute at least one test, otherwise the runner fails instead of accepting Cargo's zero-match
success.

Permission reconciliation regressions can be checked with
`./scripts/test_backend_school.sh --release --locked batch_ -- --test-threads=1`.
The focused tests count actual PostgreSQL upsert statements, preserve retired permission
references, verify rollback/retry, and exercise concurrent pool initialization. The centralized
migration runner owns the single permission reconciliation, including when no migration is pending.

Run `node --test --test-concurrency=1 scripts/tests/r2-cors.test.mjs` from the repository
root with Bash, Node and jq available. It executes the workflow CORS fragment against a
controlled AWS CLI boundary, covering unchanged/reordered policies, full-policy drift,
missing configuration and read/write/verification failures without contacting R2.

### Personnel migration and browser verification

Run the canonical personnel owner and its historical SQL migration fixtures against fresh rootless PostgreSQL:

```bash
./scripts/test_backend_school.sh --package school-staff -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::staff -- --test-threads=1
./scripts/test_backend_school.sh --package school-staff staff_access_policy::tests -- --test-threads=1
```

For bounded teaching-licence changes, run `./scripts/test_backend_school.sh --package school-staff staff_licence -- --nocapture` for PII/resource denial, attachment ownership, stale replacement, transactional rollback, masking, retention and delete-lock behavior. Run the Files purpose/inspection tests for PDF/image validation, and `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-licence-documents.spec.ts --project=chromium` against a rebuilt preview for title selection, compact degree rows, private upload/remove flows and responsive PDF/image previews. Fixtures are synthetic; no tenant credentials or real documents are used.

The staff suite covers exact degree aliases, unmapped/ambiguous inputs, locked-source drift, retry, identity/license/employment preservation, person-owned text validation, preserved custom/inactive positions and deactivation races, nullable patches, scoped directory/aggregate equivalence, current group deduplication and missing-value buckets. Career tests additionally cover migration 085 preservation and deferred owner/kind/value guards, transactional current projections, reasoned corrections, stale revisions, concurrent writers, safe UUID retries, staff-scoped cursors, optional dates and writer-only acknowledgements. Root HTTP tests exercise own/unit/tree/school reads, denied writes and the production session boundary. Historical migration readers are private test-only helpers; production has no personnel preflight endpoint or cutover report.

For provider rehearsal, create a disposable copy and supply its direct non-pooled URL privately as `MIGRATION_SCHEMA_DATABASE_URL`. Set `MIGRATION_SCHEMA_NAME=public` and `MIGRATION_SCHEMA_ALLOW_PUBLIC=1` only for that disposable copy, then run `cargo run --manifest-path backend-school/Cargo.toml --bin migrate_tenant_schema`. This existing CLI calls the centralized runner; never apply individual SQL files manually. Read actual SQLx version and bounded preservation/current-pointer integrity checks afterward; for migration 085 require imported dates/orders/actors to remain unknown and unchanged existing staff fields. Retain the historical `staff_personnel_simplification_audit` checks where relevant. Do not emit credentials, names, source values or national IDs.

The 82→83→84 tests preserve Thai text, nulls, shared labels, complete position UUIDs/timestamps and unrelated staff fields; stale, duplicate or missing preservation evidence blocks cleanup atomically. Run `./scripts/test_backend_school.sh --package school-staff personnel_simplification -- --test-threads=1` for this boundary. The owned `./scripts/test_school_database_suite.sh` runs the staff, auth, file and schema/status selections against fresh Docker databases and removes only its owned resources. Run `node --test scripts/tests/postgres-compatibility.test.mjs` to verify discovery and failure propagation. Run `node --test scripts/tests/migration-completion-gate.test.mjs` to exercise the actual all-tenant release filter through its Docker jq image, including healthy reports without retired personnel fields, all-tenant coverage, future migration versions, other domain audit failures, and the complete thirty-check delivery/timetable reconciliation. Missing, partial, failed or stale delivery cutover evidence must refuse promotion.

Against a production build running in local preview:

```bash
cd frontend-school
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test \
  tests/e2e/personnel-workflow.spec.ts \
  tests/e2e/staff-career-workflow.spec.ts \
  tests/e2e/staff-home-region-loading.spec.ts \
  tests/e2e/staff-directory-region-loading.spec.ts --project=chromium
```

These synthetic browser fixtures block service workers and exercise position UUIDs, direct education-text payloads, lazy options, create/edit draft ownership, retry/refresh, chart drilldown, calendar dates, independent history loading/error/pagination, historical append retries, reasoned corrections, draft preservation on conflicts, pending actions and mobile light/dark layout. Pure helper and bounded draft-migration tests run within `npm run test:static`. Run deployed read-only acceptance separately with existing runtime credentials and tracing, screenshots and video disabled.

### Academic Core migration rehearsal

Run the Academic Core chain against disposable local PostgreSQL from the repository root. These
focused commands prove the read-only legacy preflight and each sequential transition through 041,
042, 043, 044, and the separately gated cleanup at 045; run them one at a time so failures remain
attributable. The preflight implementation retained here is test-only fixture validation; the
one-time runtime CLI is retired after Phase B.

```bash
./scripts/test_backend_school.sh \
  integration_tests::academic::cutover_test_preflight_database_tests -- --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_041_maps_core_fixture \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::delivery::services_tests::migration_042_maps_delivery_fixture \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_043_maps_all_consumers \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_044_exposes_the_clean_academic_core_runtime_contract \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_removes_legacy_schema \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_fails_closed_without_current_reconciliation_evidence \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_accepts_a_valid_marker_with_distinct_reconciliation_counts \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_rejects_a_mapping_delete_committed_after_the_marker \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_rejects_a_deleted_expanded_delivery_target \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_rejects_a_deleted_legacy_mapping_source \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_045_rejects_source_field_drift_committed_after_the_marker \
  -- --exact --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  system::handlers::migration::tests -- --nocapture --test-threads=1
```

Then run the complete disposable PostgreSQL suite:

```bash
./scripts/test_backend_school.sh -- --test-threads=1
```

The passing legacy fixture must report stable aggregate source counts without writes, every blocking
fixture must return its expected bounded finding code, and migrations 041-044 must preserve mapped
counts and checksums. Reconciliation must read the actual tenant migration version, reject anything
other than exactly 044, run all aggregate checks without invoking the migration runner, create no
success marker when a check fails, and preserve one idempotent version-44 success marker when every
check passes. Tests and reports may contain schema labels, finding/check codes, durations, aggregate
counts, and checksums only—never source rows, people, database URLs, or credentials.

A protected tenant clone rehearsal is an external, explicitly authorized gate. Use the secret-backed
tenant connection inventory, keep output outside the repository, apply 041-044, run authenticated
multi-year/multi-term reads, and record only duration, aggregate counts/checksums, finding codes, and
pass/fail. When a separately reviewed Phase B branch contains migration 045, rehearse that review
copy on the same disposable clone after a current success marker and verify its cleanup manifest.
Never commit clone data or its output. The owned PostgreSQL compatibility suite remains a
separate credentialed external gate and is unrun when its test-only environment is unavailable.

For browser coverage, discovery does not equal execution. Discovery must work without tenant
credentials:

```bash
cd frontend-school
npx playwright test --list tests/e2e/academic-context.spec.ts \
  tests/e2e/academic-core-cutover.spec.ts
```

Execution requires an isolated deployed target plus the dedicated accounts and permissions expected
by those specs. Report Playwright execution, protected-clone rehearsal, PostgreSQL compatibility,
and deployment smoke as `unrun` with the exact missing account, credential, target, or authorization;
do not report discovery as a passing browser workflow and do not silently omit an external gate.

### Gradebook and results cutover rehearsal

Run the Release 2 schema and migration-status audit against disposable local PostgreSQL from the
repository root:

```bash
./scripts/test_backend_school.sh \
  integration_tests::academic::core::schema_tests::migration_060 -- --nocapture --test-threads=1
./scripts/test_backend_school.sh \
  system::handlers::migration::tests::gradebook_results_status \
  -- --nocapture --test-threads=1
```

The audit verifies only durable schema, seed, and permission invariants. Its response contains
bounded check codes, counts, versions, and pass/fail state; it must never contain student identity,
scores, outcomes, credentials, or source rows. A legitimate school edit to grading or evaluation
configuration is not a deployment invariant and must not keep the tenant in maintenance.

The owned PostgreSQL compatibility suite runs the same focused checks on a fresh disposable
Docker database through its direct endpoint. Schema-isolated migration cases use four test
threads so network round trips do not serialize the entire gate, while each individual test pool
still has one connection. The local owner then deletes the database and its container. Use test-only environment variables
from a private local environment file; output must not expose the connection URI.
An authenticated academic smoke samples at most two canonical terms and reads the Gradebook subject
workspace, learner-evaluation subject workspace, and result-readiness summary for each selected term.
Response bodies remain in the smoke script's private temporary directory and are removed on exit.

### PostgreSQL migration compatibility

`./scripts/test_school_database_suite.sh` owns one disposable Docker PostgreSQL 18.6
server and a fresh database for each selection. It includes the former provider-specific
staff, auth, file, academic projection and gradebook regressions. No Neon API key, branch
or source database is required. Selection discovery remains guarded by
`node --test scripts/tests/postgres-compatibility.test.mjs`; a successful command that
selects zero tests is a failure.

Admin PostgreSQL provisioning/credential tests run through
`./scripts/test_backend_admin.sh`. They exercise a non-superuser provisioner, isolated
runtime roles, retry and refusal to delete another tenant's resources. The canonical
pipeline runs these owned fixtures; do not point them at either VPS.

Active migrations remain contiguous from the existing immutable baseline. Preserve
SQLx checksums; do not rewrite or squash an applied migration to upgrade PostgreSQL.
Runtime rollout, data reconciliation and actual-data restore gates are in
[Operations](./OPERATIONS.md).

## Password work and enrollment failure handling

From the repository root, run the shared worker's deterministic cap, admission deadline,
queued/inflight cancellation, current-thread executor progress and real bcrypt compatibility tests:

```bash
cargo test --manifest-path backend-school/Cargo.toml -p school-crypto password_work::tests --locked
./scripts/test_backend_school.sh --package school-auth session_service_tests -- --test-threads=4
./scripts/test_backend_school.sh --package school-auth session_repository_tests -- --test-threads=4
./scripts/test_backend_school.sh admission::application_service_tests -- --test-threads=4
./scripts/test_backend_school.sh provision_admin_username_lookup -- --test-threads=1
./scripts/test_backend_school.sh students::mutation_tests -- --test-threads=4
```

Use the existing Staff creation fixture for staff hash consumers. Auth regressions must fence a
verified login against actual password change/revocation and disabled, deleted, renamed or retyped
accounts without moving bcrypt under the database lock. Enrollment regressions must distinguish
missing optional form/role data from query/role-write failures and verify complete rollback,
including new parent accounts and links. Keep disposable fixtures owned; concurrency tests retain
their intentional races. Limit unrelated password-heavy fixture parallelism to four, matching the
production budget, and test overload explicitly rather than extending its admission deadline.

For before/after observations, use a temporary local controlled fixture with synthetic passwords,
the same locked bcrypt cost, toolchain, machine and workload. Record batch duration and async timer
responsiveness separately; compare direct synchronous baseline work with the shared worker, retain
raw timings in temporary logs and report limitations. Do not present fixture delays as production
p95 or infer a throughput gain from moving CPU work off the async executor. Avoid a permanent
benchmark framework or real accounts/provider calls merely to obtain timing data.

## Encryption and PII

For changes to encryption, national IDs, blind indexes, or admission PII, from `backend-school`:

```bash
cargo test -p school-crypto
./scripts/test_backend_school.sh --package school-admission services::pii::tests
cargo check --workspace --all-targets
```

These focused tests use test-only keys. Never put a real national ID, `ENCRYPTION_KEY`, or `BLIND_INDEX_KEY` in source, fixtures, command output, screenshots, or logs.

## Smoke Tests

The repository smoke script checks frontend reachability, backend liveness/readiness, CORS and CSRF preflight, legacy-cookie rejection, opaque-session login, `/api/auth/me`, the active-session list, realtime SSE, optional private files, and current-session logout. Academic context mode also performs read-only timetable WebSocket acceptance.

```bash
SMOKE_SUBDOMAIN=sandbox \
SMOKE_USERNAME=T0001 \
SMOKE_PASSWORD='provided-at-runtime' \
./scripts/smoke_test.sh
```

Alternatively, copy `.env.smoke.example` to the ignored `.env.smoke.local`. The script loads that file by default; `SMOKE_ENV_FILE` can point elsewhere. Credentials must come from `SMOKE_*` environment variables or the ignored environment file and must never be committed.

When `SMOKE_RESOLVE_IP` pins production API hostnames directly to their origin, use the normal
system CA store. Both APIs must present a publicly trusted certificate with the intended names;
production checks never supply `SMOKE_CA_CERT` or `--insecure`. `SMOKE_CA_CERT` remains available
only for explicit synthetic local TLS fixtures and applies to API requests, not the tenant frontend.

If credentials are absent, authenticated checks are skipped. Report that limitation rather than describing the smoke suite as fully passing.

Set `SMOKE_ACADEMIC_CONTEXT=true` only for an explicitly selected cutover tenant. After login, the
script reads the context options, selects at most two canonical year contexts and two canonical term
contexts, and verifies the Academic Core, offerings, assessment, timetable, exams, supervision,
admission, staff-dashboard, Gradebook subject, learner-evaluation subject, and result-readiness read
paths. It stores response bodies only in its private temporary directory and removes them at exit.
During a reviewed maintenance cutover, run this mode through the backend deployment workflow's
VPS-loopback smoke input; never add a public maintenance bypass or open traffic temporarily for the
test. The workflow alone sets `SMOKE_DIRECT_BACKEND=true`; that mode skips only Nginx-owned
CORS/preflight assertions while login, session, CSRF, readiness, and every selected academic read
remain required.

For each selected authorized term, academic context mode reads
`GET /api/academic/timetable?academicTermId=...` and validates an exact term/year singleton or an
explicit null. It always opens the term `/ws/timetable` channel and checks state, RFC ping/pong and
clean close. A nonnull singleton supplies `timetableId` to the authorized HTTP workspace and current
room socket. The probe checks `TimetableStateSync`, epoch/sequence, current parent/context and
technical revisions, participants and reservations. It sends only `ClientPresenceUpdate`, readonly
`ClientReplay` and transport control frames; current-sequence replay needs no acknowledgement.
It creates no resource and claims no reservation. Missing credentials, term context or a current
singleton reports an explicit `SKIP` for the corresponding unrun coverage. Malformed or foreign
singleton data fails acceptance. Response bodies, cookies and identity payloads are never printed.
The inline Python standard-library client remains self-contained for verified private copies,
preserves Host/TLS SNI with `SMOKE_RESOLVE_IP`, and uses system CA trust or an explicitly supplied
synthetic `SMOKE_CA_CERT`.

The API-domain cookie is `__Host-schoolorbit_session`; it is opaque and unavailable to frontend JavaScript. Login and authenticated `/api/auth/me` responses expose `X-CSRF-Token`. The smoke script captures that value only in a shell variable, updates it after rotation-capable responses, and sends it on every authenticated `POST`, `PUT`, `PATCH`, or `DELETE`. Never print, export, persist, or enable trace output for the CSRF value. A manual flow should use private temporary files:

```bash
cookie_jar=$(mktemp)
headers_file=$(mktemp)
chmod 0600 "$cookie_jar" "$headers_file"
# Capture X-CSRF-Token from login or /api/auth/me into csrf_token without printing it.
# Remove both files and unset csrf_token when the check ends.
```

### File Platform smoke

Run this only against an isolated tenant with no retained files. The authenticated account must be allowed to update school settings for the public-logo case; the private-profile case operates on the logged-in user. Supply a small valid PNG through `FILE_SMOKE_PNG`; the repository smoke script creates and removes its own private cookie jar. Never commit the PNG, cookie jar, or captured CSRF value.

1. Upload `school_logo` through `POST /api/files`; retain only the returned file ID.
2. Confirm authenticated metadata from `GET /api/files/{id}` contains `publicContentUrl` but no bucket, object key, storage path, provider URL, or signed URL.
3. Confirm anonymous `GET /api/public/files/{id}/content` redirects and delivers the PNG. Also request `GET /api/public/files/{id}/delivery`, retain `data.url` only in memory, fetch it as a separate credential-free request with the tenant `Origin` and no referrer, and confirm a non-empty PNG plus matching `Access-Control-Allow-Origin`. Never print or persist the delivery URL.
4. Upload `profile_image` through `POST /api/files`; confirm anonymous metadata/download fails.
5. Confirm authenticated `POST /api/files/{id}/download` returns a `200` typed grant without bucket, object-key, or provider details. Keep `data.url` in memory, fetch it separately with the tenant `Origin` and credentials omitted, and confirm it writes bytes to a temporary output file. Never print the response body or grant URL because the URL is a temporary bearer credential.
6. Delete each file with `DELETE /api/files/{id}`. Repeat delete through the owning domain workflow where supported, and confirm delivery remains revoked even if object cleanup is pending.
7. Search backend and proxy logs for leaked signed-query markers, object-key prefixes, filenames, or content. A file ID and safe error code are allowed.

Representative requests, with credentials and IDs supplied only at runtime:

```bash
curl -fsS -b "$FILE_SMOKE_COOKIE_JAR" \
  -H "Origin: $SMOKE_ORIGIN" \
  -H "X-School-Subdomain: $SMOKE_SUBDOMAIN" \
  -H "X-CSRF-Token: $csrf_token" \
  -F purpose=school_logo \
  -F "file=@$FILE_SMOKE_PNG;type=image/png" \
  "$SMOKE_API_URL/api/files"

curl -fsSL \
  -H "X-School-Subdomain: $SMOKE_SUBDOMAIN" \
  "$SMOKE_API_URL/api/public/files/$PUBLIC_FILE_ID/content" \
  -o /dev/null

curl -fsS -b "$FILE_SMOKE_COOKIE_JAR" \
  -H "Origin: $SMOKE_ORIGIN" \
  -H "X-School-Subdomain: $SMOKE_SUBDOMAIN" \
  -H "X-CSRF-Token: $csrf_token" \
  -F purpose=profile_image \
  -F "file=@$FILE_SMOKE_PNG;type=image/png" \
  "$SMOKE_API_URL/api/files"

curl -fsS -X DELETE -b "$FILE_SMOKE_COOKIE_JAR" \
  -H "Origin: $SMOKE_ORIGIN" \
  -H "X-School-Subdomain: $SMOKE_SUBDOMAIN" \
  -H "X-CSRF-Token: $csrf_token" \
  "$SMOKE_API_URL/api/files/$FILE_ID" \
  -o /dev/null
```

Exercise private delivery through the typed frontend helper or an in-memory test harness that
parses the grant and provider response without writing or printing the URL. Do not pipe the
grant envelope through verbose shell output or enable HTTP tracing.

For scanner failure behavior in a non-production environment:

1. stop `schoolorbit-clamd`;
2. confirm `/health` remains `200` and `/ready` becomes `503`;
3. confirm a valid upload returns `503` and creates neither ready metadata nor an object;
4. restart clamd, wait for `clamdcheck.sh`, and confirm `/ready` returns `200`;
5. upload the standard EICAR anti-malware test file and confirm it is rejected without becoming ready or publicly deliverable.

Run the focused adapter tests as well:

```bash
./scripts/test_backend_school.sh --package school-file-platform runtime_config::tests -- --nocapture
./scripts/test_backend_school.sh --package school-file-platform malware_scanner::tests -- --nocapture
./scripts/test_backend_school.sh --package school-file-platform r2_storage_provider::tests -- --nocapture
./scripts/test_backend_school.sh --package school-file-platform platform_service::tests -- --nocapture
```

## Browser E2E

Session-cache and hidden-tab regressions can be exercised without a live tenant:

```bash
./scripts/test_backend_school.sh integration_tests::auth -- --nocapture --test-threads=1
./scripts/test_backend_school.sh --package school-notifications-http handlers::tests -- --nocapture --test-threads=1
./scripts/test_backend_school.sh --package school-academic-timetable-http websockets::security_tests -- --nocapture --test-threads=1
cd frontend-school
node --test tests/static/realtime-idle.test.mjs tests/static/notification-idle-runtime.test.mjs tests/static/auth-refresh-races.test.mjs tests/static/timetable-socket-runtime.test.mjs
```

Cache tests cover shared query work, tenant isolation, expiry/maintenance deadlines, uncached
previous tokens, invalidation during reads, and cache hits with an unavailable database. A passing
query-count test is not a database cost measurement. Browser execution and deployed-proxy smoke remain
separate required rollout checks.

The notification recovery browser fixture uses real Chromium `EventSource`, the actual central
notification/work/auth stores and HTTP client, and real Nginx with the rendered School SSE/API
location directives and Origin maps. The fixture uses an OS-assigned loopback upstream port. From
`frontend-school`, with the matching Playwright Chromium installed, Docker running, `envsubst` on
`PATH`, and local port 3000 free:

```bash
npx playwright test tests/e2e/notification-recovery-proxy.spec.ts --project=chromium --workers=1
```

The fixture creates and removes one uniquely named container using the same pinned Nginx image as
the executable proxy tests. It serves synthetic HTTP/SSE responses, never accesses a tenant or
requires account credentials, and checks streamed small messages, credentialed CORS/cookie
forwarding, native reconnect and lag catch-up, unavailable/revoked sessions, and late snapshots
after logout. It uses the proxy's existing `http://127.0.0.1:3000` Origin allowance and Chromium's
trustworthy loopback handling for a synthetic Secure/HttpOnly `__Host-schoolorbit_session` cookie;
it does not establish production TLS, cross-host cookie behavior, backend database authorization,
deployed-proxy acceptance or device receipt. Chromium bypasses the external proxy for this local
fixture. Run this focused spec alone because its canonical fixture ports are exclusive.

From `frontend-school`:

```bash
E2E_BASE_URL='https://sandbox.schoolorbit.app' \
E2E_USERNAME='provided-at-runtime' \
E2E_PASSWORD='provided-at-runtime' \
npm run test:e2e
```

`SMOKE_TENANT_URL`, `SMOKE_SUBDOMAIN`, `SMOKE_USERNAME`, and `SMOKE_PASSWORD` are accepted fallbacks only for the non-destructive login spec and the explicitly enabled readonly route acceptance spec. The backend sets `__Host-schoolorbit_session` for the API domain, so assertions inspect Playwright browser-context cookies rather than only cookies visible for the tenant page domain.

Run destructive multi-context session coverage separately with a dedicated disposable account:

```bash
E2E_BASE_URL='https://sandbox.schoolorbit.app' \
E2E_API_URL='https://school-api.schoolorbit.app' \
E2E_SESSION_USERNAME='dedicated-disposable-account' \
E2E_SESSION_PASSWORD='provided-at-runtime' \
npx playwright test tests/e2e/session-security.spec.ts
```

Set `E2E_OTHER_TENANT_URL` to another tenant when tenant-isolation proof is available; only that optional case skips when the variable is absent. The suite never changes the account password.

### School font library

Run central authorization, inspection, atomic attach, reference-safe delete, and File Platform relationship checks from the repository root:

```bash
./scripts/test_backend_school.sh --package school-fonts -- --nocapture --test-threads=1
./scripts/test_backend_school.sh --package school-certificates -- --nocapture --test-threads=1
./scripts/test_backend_school.sh --package school-certificates-http handlers::tests -- --nocapture --test-threads=1
```

Run the generated-contract, reusable-uploader, manager-only route, upload retry/cleanup, and delete-conflict coverage from `frontend-school`:

```bash
node --test tests/static/school-font-library.test.mjs \
  tests/static/certificate-*.test.mjs --test-concurrency=1
npx playwright test tests/e2e/school-font-library.spec.ts \
  tests/e2e/certificate-editor.spec.ts \
  tests/e2e/certificate-renderer.spec.ts --workers=1
npx playwright test --list tests/e2e/certificate-lifecycle.spec.ts --workers=1
```

The non-live browser suites use local harnesses and do not mutate a tenant. The live certificate lifecycle is separate: it uploads one private `school_font` through an exact template context, attaches and renders with it, proves the font survives campaign purge in the central manager list with a zero reference count, and deletes it only through `DELETE /api/school-fonts/{font_id}` afterward. Do not substitute direct File Platform deletion for this cleanup sequence.

Run the complete certificate lifecycle against an isolated tenant with dedicated preparer, issuer, and student accounts. From the repository root, run the focused backend checks first:

```bash
./scripts/test_backend_school.sh --package school-certificates -- --nocapture --test-threads=1
./scripts/test_backend_school.sh --package school-certificates-http handlers::tests -- --nocapture --test-threads=1
CARGO_BUILD_JOBS=1 cargo test --manifest-path backend-school/Cargo.toml --test static_architecture certificate_runtime_keeps_handlers_thin_proofs_private_and_renders_ephemeral -- --exact --test-threads=1
```

Then, from `frontend-school`, run the static contract and browser discovery before the live lifecycle:

```bash
node --test tests/static/certificate-*.test.mjs --test-concurrency=1
npx playwright test --list tests/e2e/certificate-lifecycle.spec.ts --workers=1
npx playwright test tests/e2e/certificate-lifecycle.spec.ts --workers=1
```

The live lifecycle requires all of these variables, supplied only at runtime:

- `E2E_CERT_PREPARER_USERNAME`
- `E2E_CERT_PREPARER_PASSWORD`
- `E2E_CERT_ISSUER_USERNAME`
- `E2E_CERT_ISSUER_PASSWORD`
- `E2E_CERT_STUDENT_USERNAME`
- `E2E_CERT_STUDENT_PASSWORD`

The three accounts must be distinct. The preparer needs exact-unit campaign/template/candidate/submit/delete access, `font.manage.school` for the post-purge central list/delete assertion, and no school issue access; the issuer needs school read, issue, revoke, and download access; and the student must be an active linked student account. The isolated tenant also needs a current academic year, a second active organization unit outside the preparer's owner options, and working private-file storage and scanning.

Do not print or retain credential values, recipient data, verification proofs, render receipts, or delivery grants. Run this destructive lifecycle only against an isolated tenant: the fixture permanently purges the campaign it creates through the guarded impact/start/status API, then verifies that its issued and replacement certificates, own-certificate rows, campaign-owned file objects, and file metadata are unavailable while the school font survives campaign purge. It then confirms the font reference count is zero and removes the font through the central delete API. A failed purge is retried only through the supported purge API and the fixture still attempts the same guarded cleanup from `finally`. If any required variable is unavailable, the `--list` command must still pass; report the live lifecycle as unrun, not passing or skipped coverage.

Use `npm run test:e2e:headed` only when interactive debugging is needed. Retain traces, screenshots, and videos only when they contain no sensitive data.

## Realtime Rollout Checks

When WebSocket identity, proxying, or authentication changes:

1. Verify the handshake without legacy query identity fields.
2. Search proxy/backend access logs for unexpected query parameters, while ensuring sensitive query strings are not logged.
3. Confirm no deployed client sends legacy query identity parameters: `user_id`, `name`, or `school_key`.
4. Confirm the backend derives actor and tenant identity from authenticated server context and fails closed when authorization is lost.
5. Confirm ping/pong heartbeat, stale-client cleanup, reconnect backoff, and permission-change disconnect/refresh behavior through the reverse proxy.

Do not log tokens, cookies, identity query values, or full request URIs during rollout checks.

Run the focused executable acceptance guards from the repository root:

```bash
node --test scripts/tests/pipeline-websocket-smoke.test.mjs scripts/tests/pipeline-academic-smoke.test.mjs scripts/tests/pipeline-proxy.test.mjs scripts/tests/pipeline-maintenance.test.mjs scripts/tests/pipeline-api-tls.test.mjs
shellcheck -x scripts/smoke_test.sh
shfmt -d -i 4 -ci scripts/smoke_test.sh
```

The synthetic socket fixtures exercise actual masked frames, fragmentation, heartbeat, replay without
an acknowledgement, clean close, invalid state/scope/frames, missing authentication, bounded timeouts,
and verified TLS hostname/address separation. The real Nginx fixture verifies both normal `/ws/` and
private maintenance-probe upgrades, rejects unauthenticated traffic, retains public maintenance and
ordinary HTTP semantics, and checks query-safe logging. These are local synthetic proofs, separate
from authenticated deployment acceptance. Existing direct-backend `school-verify-academic.sh` and
HTTPS maintenance `school-verify-release.sh`/`maintenance.sh` run the same academic-context smoke.
Keep the release's private probe token, intended hostname, system trust and loopback resolution;
never open public traffic or create production fixtures for acceptance. When no deployed draft exists,
report draft rollout coverage unrun and use disposable authenticated Axum/database transport fixtures
for the full draft protocol.

## Ubuntu 26.04 Playwright

Until Playwright provides native Ubuntu 26.04 browser builds, install and run with:

```bash
PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu24.04-x64 npx playwright install chromium
PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu24.04-x64 npm run test:e2e
```

Do not rely on `npx playwright install-deps` on Ubuntu 26.04 when it requests unavailable Ubuntu 24.04 packages. Install required native packages explicitly when needed:

```bash
sudo apt install -y libnspr4 libnss3 libasound2t64 libxss1 fonts-liberation
```

The sandbox E2E workflow uses Ubuntu 24.04.

## Date calendar and activity requests

Run `cargo test -p school-calendar services::tests` and `cargo test -p school-calendar requests::tests` for pure date/time validation and request authorization policy; run `./scripts/test_backend_school.sh --package school-calendar` from the repository root for the complete package, including reminder fairness/cancellation database cases. Run `./scripts/test_backend_school.sh integration_tests::calendar -- --nocapture` from the repository root for database coverage: own-request isolation, manager decisions, failed approval rollback, concurrent approval deduplication, and migration 098 preservation of existing events, audience scope, reminders and timestamps. The request notification cases compare recipient resolution with actor authorization across roles, organization positions, wildcard and delegated grants; exclude inactive users and expired/revoked grants when resolving the notification recipients; and verify immediate inbox visibility with central atomic acceptance, tenant/user-scoped realtime delivery, concurrent decision deduplication and full business/inbox/receipt rollback when notification acceptance fails. Calendar accepts the whole recipient snapshot in the business transaction; only best-effort presentation follows commit. These checks do not prove external device receipt. Use disposable PostgreSQL and synthetic fixtures; never point this suite at a tenant database.

Against a local frontend preview, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/calendar-region-loading.spec.ts tests/e2e/calendar-requests.spec.ts tests/e2e/calendar-pending-overlay.spec.ts tests/e2e/calendar-timed-display.spec.ts tests/e2e/calendar-event-popovers.spec.ts tests/e2e/calendar-embed-dialog.spec.ts tests/e2e/calendar-action-menus.spec.ts --project=chromium`. The fixtures use synthetic staff sessions and intercept calendar APIs. Action-menu cases cover header and selected-day creation menus, date inheritance, manager/requester/reader permissions, disabled catalog actions, settings tools and the absence of an extra empty-month box. They do not exercise a deployed database. The request tests cover selected-day defaults in a future month, timed defaults, 24-hour compact input normalization, invalid time refusal, minimal payloads, failure draft retention, own status tracking, approval and rejection, including desktop and mobile layouts. Timed-display cases inspect centered dates, continuous all-day bars, per-day timed dots, retained edit values and desktop/mobile light/dark layouts; pure helper tests cover time boundaries, week-spanning layout and per-day timed lane packing. Event popover cases verify full-width staff calendars, direct event selection, complete details, manager/reader actions, keyboard focus return, outside mouse/touch dismissal without reopening another day, context changes and mobile/desktop light/dark layouts. Region-loading cases verify stable paired navigation buttons and an immediately visible new-month grid during delayed event reads. Public and staff mobile cases hide grid times while retaining full times in details and on desktop. Pending overlay cases cover inline manager approval/rejection with local draft retry, lazy detail loading and cancellation, compact filter popovers, removed notices, lazy reads, multiday and timed markers, toggle cancellation, month/history ownership, independent errors/retry, explicit overflow, scope controls and mutation patches. The calendar database suite also verifies oldest-first review paging and ties with approved requests excluded before pagination, manager-only detail access, newest-first own history, pending-only date overlap, private scope and bounded overlay results.

## Attendance and supervised webcam check-in

For per-person note removal, run `./scripts/test_backend_school.sh attendance_note_migration -- --test-threads=1 --nocapture` with the documented local Cargo profile against its owned Docker PostgreSQL fixture. It covers non-note record equality, retained live and orphaned audit identities/results/revisions, calendar/unrelated note preservation, rejected unknown or partial snapshots, reconciliation failure before cleanup and retry. The ordinary Attendance suite derives the latest version from the canonical migration timeline; historical cutover fixtures retain their explicitly requested predecessors through `fixture_at`. The generated contract and domain input tests reject removed per-person note fields.

Attendance counting uses explicit dated calendar entries; a missing day is uncounted. Saved weekdays
are a preset for the explicit range action, which writes each date as counted or uncounted through
the existing revision-checked day save. Saving a weekday preset alone leaves persisted dates intact.
Run the settings calendar coverage against the ready local frontend:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/attendance-settings-experience.spec.ts --project=chromium --workers=1
```

These synthetic cases cover empty calendars, first-click counting, saved versus unsaved presets,
weekday/weekend range values, retained notes, serialized edits, conflict recovery and focused retries.

The Attendance browser suite checks seven visible single-selection status buttons plus explicit unchecked clearing, one-tap changes, repeated-tap retention, keyboard focus/activation, disabled read-only access and per-person note absence. Exercise narrow mobile and desktop light/dark layouts against a ready production build, together with sparse saves, correction reasons, same-day arrival context, special-round score overrides and overlapping scan conflicts. No browser fixture mutates a real tenant.

From the repository root, run `./scripts/test_backend_school.sh --package school-attendance -- --test-threads=4` for the whole Attendance package, including result validation, calendar rules, ambiguous-face rejection and database-backed retention guards. From the repository root, run `ENCRYPTION_KEY=$(openssl rand -hex 32) ./scripts/test_backend_school.sh attendance -- --test-threads=4` against the script-owned Docker PostgreSQL fixture. These synthetic cases exercise actual dated academic providers, read-only workspace loading, first-save calendar defaults with stale-revision refusal, read-only previews and kiosk preparation, sparse first saves and unchecked coverage, all-guardian notification deduplication, digest deduplication, holiday/cancelled-round exclusion, special-round overlap, encrypted templates with stale-gallery rejection after withdrawal/re-enrollment, mixed own/assigned history and private-evidence isolation, school-writer configuration access, accepted evidence and bounded expiry/reconciliation across multiple batches, and verified term purge with retained teacher-scoped summaries, migration 103→104→105 preservation/refusal/retry, and module reset with stale-token refusal and Attendance-only evidence cleanup. Never use a tenant database for this suite. For focused concurrency checks, run `./scripts/test_backend_school.sh attendance_history_snapshot -- --test-threads=1` and `./scripts/test_backend_school.sh attendance_report_snapshot -- --test-threads=1` from the repository root; these verify parallel readers and first-save progress without mixed snapshot facts, snapshots queued behind reset, and exclusion against reset, purge and lifecycle changes. Central notification transport checks belong to `school-notifications`; the Attendance suite retains domain recipient/deduplication, history scope, reset and purge coverage. These fixture checks do not establish production capacity or browser/WebPush receipt.

Run `./scripts/test_backend_school.sh attendance_history_student_scope -- --test-threads=1 --nocapture` for dated Core/Delivery provider equivalence and frozen-roster exclusion before and after cancellation. Its disposable 100-room, 3,000-pupil fixture reports full versus selected-student row counts and median snapshot hold time without asserting machine-dependent timings; these measurements cover provider work rather than production request capacity. Keep the existing transfer, history/report snapshot, virtual coverage and mixed-permission cases when changing this path.

Against a local School frontend, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/attendance.spec.ts --project=chromium --workers=1` from `frontend-school`. Its intercepted synthetic APIs and camera driver test unsaved-input preservation, repeated reactive settings saves, typed partial result patches, unchecked preservation, additions without correction reasons, read-only previews, calendar overrides, independent settings/options failure and focused retry, saved-versus-draft weekday rules, exact route/action permissions with immediate identity disposal and delayed-response rejection, malformed-date recovery, pending-month write exclusion, report-only parent retries, Bangkok-midnight camera cleanup, special audience/teacher creation, enrollment context/stop cleanup, separate student history, desktop/mobile light/dark layouts, and acknowledgment only after evidence upload and scan commit. The route-glob matching guard exercises Vite's actual glob implementation against all app route metadata owners so literal route-group parentheses cannot silently empty the permission or preview registry. A separate case loads the real pinned models against a blank synthetic webcam and rejects face enrollment. This does not measure physical recognition accuracy or demonstrate resistance to photo/video spoofing.

Before operational use, enroll consenting synthetic/test subjects on the intended HTTPS tenant, pair an operator and webcam, and check single-person capture, lighting, look-alike refusal, present/late cutoff in Asia/Bangkok, manual fallback, private image access for linked guardians, every-guardian delivery, unchanged-save deduplication and correction messages. Test both selected and unselected calendar days. Verify scheduled digests, inbox reconciliation after offline use and business-acceptance retries using dedicated disposable accounts; consumed presentation is not retried; production acceptance remains separate from fixture results.

## Inbox-first notification regressions

Use the canonical disposable runner for current acceptance/consumption, managed tenant phases,
source/reset progress, Calendar atomic reminders and 139→140 preservation/refusal:

```bash
./scripts/test_backend_school.sh integration_tests::notification_dispatch -- --test-threads=1
./scripts/test_backend_school.sh integration_tests::attendance::services::db_tests::attendance_notification -- --test-threads=1
./scripts/test_backend_school.sh --package school-calendar -- --test-threads=1
./scripts/test_backend_school.sh --integration notification_inbox_first_migration -- --test-threads=1
./scripts/test_backend_school.sh --package school-notifications --lib -- --test-threads=4
```

The `school-notifications` unit target includes database-backed dispatch cancellation fixtures, so
it runs only in the owned database suite. Owner pure checks include `cargo test -p school-notifications-http`,
followed by the static architecture and database execution policy tests. Acceptance fixtures assert transactional rollback, immediate
inbox visibility, stable identity replay, payload/policy conflicts and preserved read timestamps.
Presentation fixtures assert concurrent at-most-one consumption, no replay after process/network
or finish uncertainty, recoverable unconsumed work, expired/cancelled/missing-inbox suppression and
bounded all-device progress. Legacy fixtures preserve original IDs/timestamps/read state, materialize
claimed-but-never-stored pending rows, refuse payload mismatches and evidence drift between 139/140,
and never recreate intentionally absent terminal inboxes. Historical 119/120 tests retain their
original preservation/refusal assertions against the exact predecessor; current readiness rejects
historical schema 120. Full current-runner replay coverage lives in the 139/140 fixtures. No production
notification or database fault injection is a check.

For focused pure worker cancellation and endpoint fairness, run from `backend-school`:

```bash
cargo test -p school-notifications runtime::tests::network_wait_holds_no_database_admission_and_cancellation_joins_items -- --exact
cargo test -p school-notifications publisher::tests::later_devices_run_after_multiple_stalled_waves_without_whole_message_deadline -- --exact
```

The current runtime suite covers atomic acceptance/replay/conflicts and preserved read state;
concurrent irreversible consumption; pending recovery, expiry/missing-inbox suppression and permanent
identity blocking; bounded pre-consumption backoff; original recipient snapshots; owned cancellation;
idle-tenant post-commit wake; managed directory/tenant fences and device-version cleanup. Device cases
cover Auth session/account parity, conditional refresh that cannot undo remote revocation, stable
identical refresh, explicit reenrollment, atomic caps and bounded expiry cleanup.

Historical migrations 119/120 have a separate predecessor-only fixture:

```bash
./scripts/test_backend_school.sh --integration notification_dispatch_migration -- --test-threads=1
```

Its four cases preserve original queue/ledger/inbox identities, timestamps and suppressed/terminal
state, and refuse identity/payload/inbox drift before the historical contraction. These tests retain
the old schema vocabulary solely to verify applied history; they do not describe the current runtime.
The 139→140 fixture above verifies current canonical receipt contraction, stale evidence refusal,
source/assignment eligibility, cross-source key ambiguity and nullable legacy keys. Never replace IDs,
truncate payloads, alter evidence or edit applied migrations to repair a failed fixture.

## Behavior scores and Attendance delivery

The central School database suite runs `school-behavior` against its own fresh Docker database. For diagnosis, run `./scripts/test_backend_school.sh --package school-behavior -- --test-threads=4` from the repository root using the documented local Cargo profile. These fixtures cover mixed and unassigned rosters, assigned/own access unions, immutable item versions, group replay and cancellation, source correction and frozen zero-point decisions, split-side cycles, same-day reset, physical detail deletion, stale preview refusal, source suppression and durable cleanup jobs exceeding 20,000 entries. The Attendance database suite also covers midnight finalization of known counted saved lesson rosters, cancelled/uncounted rounds, catch-up progress and monotonic score-delivery revisions. Historical lesson reports and choices must stay unchanged after adding or moving current placements, and opening a fabricated unmaterialized past lesson must refuse. Today may still show unsaved current lesson choices; saving one cannot hide another. Preserve explicit saved results and immutable session context after an ordinary timetable move. Arrival and special retain their dated-source and partial-input cases; browsing never materializes past lesson history. Test fixtures never use a tenant database.

From `frontend-school`, run `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/behavior-workflow.spec.ts tests/e2e/attendance.spec.ts --project=chromium --workers=1` against a ready local frontend. Attendance identity-change fixtures require Vite development module imports; also verify production build and the Behavior fixtures against a production preview. Behavior fixtures exercise read-first loading, mixed student selection and conflict draft retention, separate current/history totals, own cancellation, exact source correction links, pending cleanup and narrow mobile layouts in both themes. Intercepted APIs establish browser behavior; the Docker fixtures establish database ownership and replay behavior.

`school-behavior` owns score models and services; application adapters own Attendance delivery and lifecycle ordering. Pure domain tests can run with `cargo test -p school-behavior --lib`. Keep fixture checks distinct: a passing pure test without `TEST_DATABASE_URL` does not verify database mutations.

## Student Care assessments and support

Student Care is independent of Behavior points. Its domain and resource policy live in
`backend-school/crates/school-student-care/`; the frontend route loaders, forms and typed
draft transformations live in `frontend-school/src/lib/features/student-care/`,
`frontend-school/src/lib/components/student-care/` and the dedicated Student Care routes.
Use the existing disposable database runner for persistence, encryption, replay and access
checks; never point these fixtures at a tenant database:

```bash
ENCRYPTION_KEY=$(openssl rand -hex 32) ./scripts/test_backend_school.sh --package school-student-care -- --test-threads=1
ENCRYPTION_KEY=$(openssl rand -hex 32) ./scripts/test_backend_school.sh concrete_student_care_routes -- --test-threads=1
```

From `frontend-school`, run the feature helpers and route-loading guards, then the
synthetic Chromium workflows against a ready local frontend:

```bash
node --test tests/static/student-care-drafts.test.mjs tests/static/route-data-loading-inventory.test.mjs tests/static/route-data-loading-policy.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/student-care.spec.ts tests/e2e/student-care-usability.spec.ts --project=chromium --workers=1
```

The browser fixtures use explicitly synthetic, nonclinical instruments. They exercise
validated library configuration without instrument statuses, pinned round versions,
respondent/reviewer assignment, server draft failure/retry/reopen and final submission,
paper-score provenance, guardian restrictions, resource-specific mixed permissions,
visit planning/completion, case sources and event history, late-response disposal, and
reviewer handoff without reading private responses. The usability suite checks rendered
route regions, long names, accessible controls and navigation on narrow and desktop layouts.
Light/dark fixtures use the application's `ui-preferences` theme setting and verify the
rendered theme. Keyboard and emulated Chromium touch workflows cover picker selection,
clearing and retention, with native page scrolling at both bounded-list boundaries.
Representative screenshots include scrolled lower form regions. Keep this evidence separate
from physical-device testing, publisher authorization, approved clinical
content/interpretation and real-tenant staff/guardian acceptance. SDQ digital content must
not be reproduced without prior publisher authorization; manual-result mode does not
provide questionnaire content or invented norms. Follow `.rules` section 11 for generated
contract/permission, Svelte/TypeScript, focused lint and production-build checks.

## Budget workspace

Budget planning, reservations, payments and the append-only financial ledger belong to
[`school-budget`](../backend-school/crates/school-budget/src/lib.rs). From the repository root,
run its package suite through the owned disposable PostgreSQL runner:

```bash
./scripts/test_backend_school.sh --package school-budget -- --test-threads=4
```

The focused fixtures exercise plan approval/amendments, exact money and quantity rounding,
allocation credits above an individual line estimate, concurrent balance checks, partial payments,
closure release, adjustments/loans, ledger reconciliation, denied access and transaction rollback.
Include migration 130 attempt ownership and known adjustment-revision preservation in release
verification; unknown prior draft documents must never be fabricated. Select affected provider,
HTTP, API/permission-contract and workspace checks under `.rules` section 11 in addition to this
domain suite; a package result alone does not prove browser or deployed behavior.

Annual-control cases cover unconfigured versus explicit-zero authority, authorized carryover and
annual funding, reserve versus unallocated funding, unit/source ceilings, concurrent approvals on
different projects, concurrent cap reductions, fully allocated cross-unit quota movements,
amendment replacement, year-copy isolation, actual-receipt corrections and
retained financial evidence, nested activity dates, immutable used-year dates, closure obligations,
closed-year mutation refusal and receipt replay. Migration 162 is rehearsed from a populated 161
fixture with exact document/identity preservation, unknown-reference refusal, rollback and retry.
Legacy inactive selection flags never become invented financial closures or receipt amounts.

The changed providers and runtime privilege boundary have focused disposable PostgreSQL recipes:

```bash
./scripts/test_backend_school.sh --package school-workflow --test process_purge -- --test-threads=1
./scripts/test_backend_school.sh --package school-notifications cancellation_tests -- --test-threads=1
./scripts/test_backend_school.sh --package school-migrations annual_budget_runtime_grants -- --test-threads=1
```

Purge cases include real aggregate-to-process foreign keys, every prior attempt, exact owned
work/notification/history removal, accepted-plan refusal, retained cross-year references and private
scope protection under the actual generated runtime grants. Opaque erased-intent markers prevent
original CREATE retries from recreating permanently deleted projects or fiscal years. Exclusive
annual template cleanup includes superseded saves; forged ownership and retained current/historical
process references refuse atomically. Approval-versus-deletion races exercise both lock-winning
orders, preserving either the accepted financial graph or complete source removal. The Notifications case preserves other
source kinds with the same UUID, unrelated recipients and terminal/missing-inbox identities. These
checks do not certify production object-storage cleanup or authorize deletion of accepted projects.

From `frontend-school`, using the pinned repository Node version and a ready loopback frontend:

```bash
node --test tests/static/budget-money.test.mjs tests/static/budget-drafts.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/budget-workspace.spec.ts tests/e2e/budget-settings.spec.ts tests/e2e/budget-annual-settings.spec.ts tests/e2e/budget-redesign.spec.ts --project=chromium --workers=1
```

The redesign browser fixture covers permission-aware local navigation, explicit fiscal-year context,
server-owned list filters and pagination, independent catalog retries, selected-year creation defaults
and receipt-only Enter submission. All nine screens retain active navigation and mobile/desktop
light/dark coverage in the workspace fixture.

Annual settings browser cases cover per-year draft isolation, finance-only unknown-versus-zero
receipts, exact envelopes/reserve/unit edits, date locking, close freezes, copy-without-money, and
scoped permanent deletion of submitted/returned/rejected drafts and draft-only years.

Helper tests cover integer-satang strings beyond safe browser integers, at-most-three-decimal
quantities, one exact half-up rounding step, mutation intent, drafts and pivot totals. The browser
spec uses synthetic intercepted APIs for the minimal project form, plan/request/payment flow,
regional retry, permissions, settings identities, explicit bulk defaults, amendment context,
allocation choices and mobile/desktop light/dark reports. Settings fixtures also cover adding routing steps, remote recipient search and selection, draft retention and retry, and aligned controls on mobile/desktop in both themes. It is not evidence of real tenant
transactions or private object storage. For deployed acceptance use an isolated disposable budget
project and authorized accounts in a test tenant: reconcile reservations, paid/available balances,
adjustments, outstanding loans and exports; confirm optional evidence remains private and payment
requires a voucher number. Exercise actual allowed/denied evidence reads and process transitions
without logging private file grants or contents. Record commands and observed results separately;
these recipes do not claim that any check has passed.

## Supply catalog

Supply catalog ownership is in `backend-school/crates/school-administration/src/supply_catalog/`, its reusable access policy and migrations 110–112. It does not create projects. Run its focused transactional tests on an owned disposable PostgreSQL fixture:

```bash
./scripts/test_backend_school.sh integration_tests::supply_catalog -- --test-threads=4
cargo test --manifest-path backend-school/Cargo.toml -p school-file-platform --lib catalog_images
cargo test --manifest-path backend-school/Cargo.toml -p school-file-platform --lib supply
```

The domain fixtures cover exact duplicates, simultaneous price appends, current-price bundle totals, actor ownership, clean/unexpired file attachment, proposal approval/rejection and rollback, current-image replacement, and attachment versus generic deletion. Provider failures are synthetic and leave durable object-deletion work. Image cases cover JPEG/PNG/WebP/BMP/GIF/TIFF normalization, transparency, camera orientation/metadata removal, and malformed/oversized input. HEIC/HEIF conversion uses the existing browser-only decoder; AVIF conversion needs the browser decoder.

From `frontend-school`, run exact money/draft helper coverage and the synthetic browser workflow against a ready local frontend:

```bash
node --test tests/static/supply-catalog-money.test.mjs
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/supply-catalog.spec.ts --project=chromium --workers=1
```

Keep fixture browser evidence distinct from real device-format and private-storage/scanner acceptance. Use only disposable catalog items/proposals in an isolated tenant for the latter: verify uploads from iPhone/Android/desktop, replacement cleanup, pending-source private access and permanent source removal after approval. Do not print grants, source URLs or private contents. Select final verification under `.rules` section 11 and reuse valid scoped evidence under section 1.

For bilingual staff identity and multiple qualifications, use `./scripts/test_backend_school.sh --package school-staff staff_profile_ -- --test-threads=1 --nocapture` and `./scripts/test_backend_school.sh --package school-auth bilingual_ -- --nocapture`. These cover language-set validation, Thai preference/English fallback, both-language search, pagination, raw-value preservation, partial legacy qualifications, revision and ownership rejection, rollback, migration retry, and failed/missing/stale reconciliation. Run the changed personnel form/draft static files directly and `tests/e2e/staff-bilingual-profile.spec.ts` against a ready frontend preview for responsive create/edit/detail flows; retain the focused personnel workflow cases when changing their shared controls. The all-tenant migration gate is exercised by `node --test scripts/tests/migration-completion-gate.test.mjs`.

## Admin customer account preservation

Run `./scripts/test_backend_admin.sh` for the Admin migration and account cutover.
The fixture also exercises first-release CLI preflight before schema changes,
bootstrap-secret requirements, unchanged account/password/name on retries,
customer-adoption and conflicting-operator refusal, pending-login denial,
expired/active verification-link readiness, and subsequent releases without
bootstrap secrets. It never sends real email. Run
`node --test scripts/tests/admin-account-release.test.mjs` for the remote account
helper's immutable-image selection, private environment transport and failure
propagation; the deployment verification scope includes this test.
`node --test scripts/tests/admin-worker-bootstrap.test.mjs` covers exact Admin
service lookup, recognized absence, existing-worker preservation, fail-closed
permission/transport/response errors and the isolated 503 bootstrap configuration.
It also covers exact-alias ownership, idempotent retirement, malformed/ambiguous
lookups, failed deletion, delayed absence and protection of unrelated domains.
Use the owning locked Wrangler `deploy --dry-run` against that generated bootstrap
to verify packaging without publishing code. Actual Worker recreation and route
acceptance require a reviewed production release and are separate from offline tests.
The disposable PostgreSQL suite covers complete school/deployment-row preservation,
unknown-FK rollback, repeated migrations, expired-but-accessible schools, scoped
memberships, idempotent requests/concurrent approval, opaque session revocation,
legacy cookie denial, exact-Origin/CSRF checks, verification/reset expiry and replay,
and unverified registration without role escalation. Missing Resend configuration
is tested without sending email. Real Resend delivery and sender-domain readiness
require explicit cutover acceptance with the operator's dedicated account.

Admin checks: `npm run lint`, `npm run check`, `npm run test:unit`, and
`npm run build` from `frontend-admin`. Run the deployment suite for apex routes,
installer/runtime configuration and Worker promotion. Public deployment smoke and
real email acceptance must be reported unrun until the required target/credentials
are configured; successful compilation is not proof of production cutover.

For the isolated Admin browser fixture, start an HTTP fixture on
`127.0.0.1:8089` that returns `{ "status": "ready" }` at `/deployment-status`, then
run the Admin dev server with `PUBLIC_API_URL=http://127.0.0.1:8089` on port 4174
(the existing local TLS plugin serves HTTPS). From `frontend-school`, run
`npx playwright test tests/e2e/admin-customer-portal.spec.ts --project=chromium --workers=1`.
The browser intercepts fixture API calls, aborts external fonts, and covers
registration/explicit verification, email login, operator approval/CSRF, denied
operator rendering, expiry warnings and mobile password reset. It uses only
synthetic accounts and cannot contact Resend. `E2E_ADMIN_URL` can select another
isolated Admin preview; never point this mocked fixture at a production tenant.

## Organization and learning areas

The organization route owns separate administration and learning-area sections. The academic
subject-group route redirects to the latter. Run the affected service and scope checks on
disposable PostgreSQL, then the mocked browser workflow against the local frontend preview:

```bash
./scripts/test_backend_school.sh --package school-academic-core learning_area -- --test-threads=4
./scripts/test_backend_school.sh --package school-staff organization_auto_codes -- --test-threads=1
cargo test --manifest-path backend-school/Cargo.toml -p school-academic-core learning_area_registry --lib
./scripts/test_backend_school.sh organization_learning_area_cutover -- --test-threads=1
```

From `frontend-school`, run API contract generation/check/tests, `npm run check`, focused
ESLint/Prettier and `E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test
tests/e2e/organization-learning-areas.spec.ts tests/e2e/organization-region-loading.spec.ts
tests/e2e/academic-catalog-route-loading.spec.ts --project=chromium --workers=2`.
The fixtures cover academic-only access, absent code inputs, failed-draft retention,
local mutation reconciliation, lazy member reads, URL/history selection and mobile/desktop
light/dark layouts. Database cases exercise pair rollback, concurrent codes, stale revisions,
active-catalog deactivation refusal and concurrent creation/deactivation in both lock orders,
migration preflight/retry and identity/grant preservation.

Organization display membership derives from direct assignments through every active administrative descendant;
exact-unit grants continue to use direct membership. Run the domain and public projection regressions:

```bash
./scripts/test_backend_school.sh --package school-staff organization_membership_ -- --test-threads=2
./scripts/test_backend_school.sh --package school-administration public_organization_reports_actual_learning_area -- --test-threads=1
```

These disposable fixtures cover deep/cyclic display traversal, source preservation and permission isolation,
independent dated primary domains and raw-writer concurrency, migration refusal/retry, membership history
reconciliation, and permanent deletion refusing referenced identities. Permanent deletion uses a separate
operation from deactivation and protects the school root and linked learning-area identities.

## Admin Worker creation and recovery

Run `node --test scripts/tests/admin-worker-bootstrap.test.mjs` for exact Admin
service lookup, recognized absence, existing-worker preservation, fail-closed
permission/transport/response errors and the isolated 503 bootstrap configuration.
It also covers fixed-name deletion without force, already-absent retries,
deletion refusal, frontend-only scope and the successful preparation gate required
before deliberate recreation.
The deployment verification scope includes these cases. Use the owning locked
Wrangler `deploy --dry-run` against the generated bootstrap to verify packaging
without publishing code. Actual Worker recreation and route acceptance require
a reviewed production release and are separate from offline tests.

Tenant directory durable barriers are covered by the Admin `tenant_directory_barriers`
integration test through the existing disposable Admin database runner. It verifies
pending get/list/migration-connection denial after a School restart, transaction
rollback, exact-token recovery and refusal of a stale writer claim. Never use a
shared control-plane database for this fixture.

## Correspondence and reusable processes

Workflow core contains pure domain/settings/signature tests. Workflow HTTP owns real parser/PDF
geometry tests and the correspondence integration target, including disposable database cases for
registration sequences, scope union, frozen recipients, all/any progression, return/resend,
concurrent/replayed decisions, image signature ownership and immutable file/document evidence.
Use the same pinned toolchain and shared Cargo target as other School checks:

```bash
./scripts/test_backend_school.sh --package school-workflow -- --test-threads=2
cd backend-school
WORKFLOW_PDF_FIXTURE_DIR=/tmp/schoolorbit-workflow-renderer cargo test -p school-workflow-http --lib document_export::tests
cargo test -p school-file-platform --lib private_original_consumer_checks_ready_visibility_and_purpose_byte_bound
```

The optional renderer directory receives synthetic Thai, cropped/native-rotation, annotation,
drawn-signature and private-image-signature PDF fixtures. Inspect both PDFs through the real
browser PDF renderer; source preview and final composition must share visual page coordinates,
Thai mark positioning and original crop/rotation. Fixture output contains no tenant data.
Default and `api-docs` builds, generated API/permission checks, focused Files policy tests and
independent frontend/browser checks also apply to changes across these boundaries.

For list usability and saved-draft metadata changes, the focused correspondence target covers
counts beyond the first 30 items, authorization before aggregation/pagination, independent view
and cursor filtering, register-number/year search, current/future/all/any/reassigned recipients,
frozen names/deadlines and action/signature permissions. It also verifies draft metadata
validation, atomic revisions, author-only access, returned-record denial and old idempotency
payload preservation. It also covers concurrent first-render read receipts, original revision/time
preservation, read-versus-acknowledgment authority, newly activated slot timestamps, historical/current
render projection boundaries, no-op projection effects, explicit-read replay,
formatted-label search and preserved numbering/profile snapshots. Synthetic migration 128 cases
backfill the earliest valid immutable Read and refuse missing-document or ambiguous first-read
evidence without changing audit rows:

```bash
./scripts/test_backend_school.sh --package school-workflow-http --test correspondence -- --test-threads=2
```

Run the generated API generation/check/tests after changing the list or revision DTOs. Frontend
correspondence browser fixtures should verify server-count tabs, creation/draft retention,
failed-file retry, recipient selection, timeline/main action, direct signature placement and
starter template copying at desktop and mobile sizes.

The renderer fixtures include bordered Thai text with four-point inner padding and cropped pages
at all native rotations. Text fitting must satisfy both width and height, retain attached Thai marks,
and refuse a box that cannot fit at the minimum size; frontend helpers also normalize tabs/CRLF.
Pure Workflow settings tests cover placeholder/format bounds, UUIDv7
template identities and pre-reader payload serialization. Frontend reading fixtures should report
a read only after successful page rendering, retain retry/cancellation behavior, open the current
revision automatically, focus invalid fields, and distinguish registration dates from insertion
dates when expanding editable stamp text. These synthetic checks do not measure production
database size, rendering capacity, or prove that a human read the content.

Text annotation layout is versioned: missing `textLayoutVersion` preserves accepted legacy
height-only fitting, while version 1 enforces width and height. The pure renderer cases preserve
legacy narrow-glyph export and later signing validation, and reject new strict boxes that cannot
fit at 5pt. Disposable correspondence cases cover old create/action/revision replay, unchanged
legacy base-annotation carryforward, subsequent signing, and rejection of missing/unknown new
versions or edited unversioned text. Omitted legacy fields must keep old payload hashes intact.

Use the Staff Leave package and dated coverage recipes in [Backend School](#backend-school)
for leave, planned school exit and domestic official travel. Signature consent and revision
binding use `./scripts/test_backend_school.sh --package school-workflow signature_requires -- --nocapture`.
Active Leave requests use whole days within a single configured quota year and count calendar or
school working dates according to their policy. Historical half-day amounts retain their original
evidence. School exit requires an explicit same-day minute interval. Official travel counts calendar
dates, allows paired boundary times and may cross the fiscal-year boundary. Daily leave usage reports
expose exact integer strings with `amountScale` 2, and minute reports use scale 1. Quota comparison
uses the same basis. A reference preset fills a draft that a manager reviews and explicitly
publishes as a new version. The catalog seeds no statutory entitlement.

Run `./scripts/test_backend_school.sh --package school-staff-leave full_day_ -- --test-threads=1`
for migration 161 preservation, unchanged captured-boundary consent, explicit partial-to-full revision,
signed action replay, exact mixed-unit quota races and large caps without integer/float loss. The
application coverage target also rejects retired fields and settings and invalid or missing school
exit times. Run the [API contract](#api-contract) export, generation, check and tests for changes to
any Staff Leave endpoint or DTO.

From `frontend-school`, run the intercepted Staff Leave browser workflows against a ready local
preview. The fixtures cover manager opt-in and explicit policy save, domestic official travel with
multiple companions, recipient-only confirmation and revision-preserving retry, and per-person
teaching selection and exchange. The disposable backend fixtures establish reservation, consent,
roster and migration preservation behavior.

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-leave.spec.ts tests/e2e/staff-leave-coverage.spec.ts --project=chromium --workers=1
```

Directed routing uses synthetic staff and document fixtures in
`frontend-school/tests/e2e/correspondence-directed.spec.ts`. After building the School frontend
with `PUBLIC_BACKEND_URL=http://localhost:3000 npm run build`, start an
owned production preview with `npm run preview -- --host 127.0.0.1 --port 4183 --strictPort`.
Run from `frontend-school`:

```bash
E2E_BASE_URL=http://127.0.0.1:4183 npx playwright test tests/e2e/correspondence-directed.spec.ts tests/e2e/correspondence-workflow.spec.ts tests/e2e/correspondence-usability.spec.ts tests/e2e/correspondence-reader.spec.ts tests/e2e/correspondence-text-stamps.spec.ts --grep-invert 'revoked identity|same-revision accepted annotation reconciles|delayed accepted action preserves|historical revision selection' --project=chromium --workers=2
node --test tests/static/correspondence-*.test.mjs
```

The identity/realtime workflow cases named by that exclusion exercise development
module imports. Run them against a separate owned development server started with
`PUBLIC_BACKEND_URL=http://localhost:3000 npm run dev -- --host 127.0.0.1 --port 4173 --strictPort`:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/correspondence-workflow.spec.ts --grep 'revoked identity|same-revision accepted annotation reconciles|delayed accepted action preserves|historical revision selection' --project=chromium --workers=1
```

The browser fixtures check the first-decision-maker default and backtracking, exact replay after
an accepted send response is lost, branch-specific instruction/annotation/signature payloads,
copy-only actions, explicit and inherited review, first-assignee completion and per-register
settings. The wizard covers narrow/desktop light/dark layouts; these intercepted APIs do not
establish database authorization or deployed delivery. Retain the Workflow disposable database
coverage for recipient resolution, graph completion, review constraints and replay safety.

Subject catalog revision regression coverage uses the existing disposable PostgreSQL runner:

```bash
./scripts/test_backend_school.sh subject_revision -- --test-threads=2
./scripts/test_backend_school.sh catalog_overview -- --test-threads=2
```

These fixtures verify migration 131 preserves published history, pinned curriculum/offering
references and unrelated subjects, permits same-year/same-date revisions, rejects semantic
duplicates with unordered grade sets and canonical decimal equality, allows historical
restoration, serializes concurrent commands, and selects current/upcoming revisions with
exclusive effective ends. Historical migration 041 overlap coverage remains valid before
131; activity overlap and published immutability protections remain in force.
The subject new-version form retains the source snapshot dates, description and term
when prefilled, preserves the working draft on background refresh, and allows same-day
grade-only changes. The provider returns the existing conflict response for exact semantic
duplicates. Run the synthetic `subject-catalog-workspace.spec.ts` Playwright workflow
against an owned local preview for the form and history behavior.
From `frontend-school`, also run the typed draft helper cases explicitly (the generic
static suite does not include this runtime target):

```bash
node --experimental-strip-types --test tests/runtime/catalog-version-draft.test.ts
```

Curriculum additions and preserved subject/activity revisions use these focused disposable fixtures:

```bash
./scripts/test_backend_school.sh curriculum_current_subject -- --test-threads=2
./scripts/test_backend_school.sh curriculum_current_activity -- --nocapture --test-threads=2
cargo test --manifest-path backend-school/Cargo.toml -p school-academic-core --lib revision_selection_tests
```

The provider cases cover Bangkok midnight, same-day revision ordering and start-only revisions
without expiry. Database cases exercise old/current option metadata, no future/draft fallback,
unchanged existing and copied version IDs, current-registry outdated warnings for both courses
and activities (including historical publication reads), and no warnings from future/draft-only
revisions, other stable identities, or a higher future pin. Activity cases also cover archived
versions, current pins, latest eligible start-date ordering and current-only activity additions. Old/future versions remain
metadata for existing pins; stable activity duplicate checks preserve grandfathered tuples and
refuse stale additions under the stable-activity lock. Subject cases retain explicit replacement, grandfathered duplicate buckets and atomic
stale-publication rejection under stable-subject locks.
Run affected curriculum structure/copy and curriculum permission cases alongside them.
Regenerate and check/test API contracts after DTO changes; compile affected Core/HTTP
consumers both with default features and `api-docs`. These fixtures never use tenant data.
From `frontend-school`, run `node --experimental-strip-types --test
tests/runtime/curriculum-catalog-selection.test.ts` and the synthetic browser workflow
`tests/e2e/curriculum-catalog-revisions.spec.ts` against an owned local preview. The
fixtures cover current-only course/activity additions, preserved course/activity pins with server-owned
outdated badges and resource-specific keyboard/touch tooltips, hidden revision numbers, explicit
replacement, legacy duplicate buckets and conflict retention. Activity cases verify true/false
warning propagation through the editor, comparison and document tabs, read-only publication
history, requirement-kind saves and copied programs, plus mobile/desktop light/dark layouts.
Both full and quick activity pickers hide ineligible old/future choices, block another version of
the same stable activity in a program/grade/term until explicit removal, and retain chosen current
pins after stale-save conflicts. Existing old/future pins and grandfathered duplicates remain
viewable and editable. Run `tests/e2e/curriculum-quick-actions.spec.ts` alongside the catalog spec
for the direct add/remove workflow.

Curriculum matrix contracts and default removal use the same owned disposable PostgreSQL runner:

```bash
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 ./scripts/test_backend_school.sh curriculum_program_default -- --test-threads=1
./scripts/test_backend_school.sh curriculum_current_subject -- --test-threads=2
./scripts/test_backend_school.sh curriculum_publication -- --test-threads=2
./scripts/test_backend_school.sh curriculum_structure -- --test-threads=2
cargo test --manifest-path backend-school/Cargo.toml -p school-academic-core --lib study_program_rejects_removed_default_input
```

The 132→133 fixture keeps a deliberately different active amendment and immutable history,
compares all surviving program data including identities/revisions/timestamps, retries the
canonical migration, then discards and captures another publication. The clean fixture
checks migration/retry and preserved bell-schedule defaults. Migration assertions independently
verify graph/reference and published-view counts and checksums. Current-subject cases verify
immutable grade/section options, pinned historical subject-group metadata, activity null groups,
current-only admission and unchanged denied access. Run affected copy/options and curriculum
permission cases, Core/HTTP in default and `api-docs` modes, schema/Serde removed-input tests,
and the existing API generate/check/test commands. These checks never use production data.

From `frontend-school`, run the matrix and picker helper cases with the pinned Node 24 runtime:

```bash
node --experimental-strip-types --test tests/runtime/curriculum-structure.test.ts tests/runtime/curriculum-catalog-selection.test.ts tests/runtime/curriculum-quick-actions.test.ts
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/curriculum-structure-matrix.spec.ts tests/e2e/curriculum-catalog-revisions.spec.ts tests/e2e/curriculum-delivery-alignment.spec.ts tests/e2e/curriculum-quick-actions.spec.ts tests/e2e/curriculum-overlay-recovery.spec.ts --project=chromium
```

Use an owned local preview for the synthetic intercepted-API browser fixtures. They cover
all configured terms (including empty and more than two), grade and classification filters,
conservative pairing and partial totals, sticky table context and screenshots across the
configured layouts/themes. These fixtures never write production curriculum data and do not
replace deferred live UI acceptance.
Quick-action cases verify whole-program scope and pinned-revision preservation, dirty closing,
conflict recovery, keyboard and touch access, and bounded add panels. Overlay recovery cases verify
background clicks, keyboard controls and matrix/page wheel scrolling after repeated closures.

Custom curriculum program order uses owned disposable fixtures:

```bash
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 ./scripts/test_backend_school.sh curriculum_program_order -- --test-threads=2
```

These cases cover clean migration/retry and populated 133→134 preservation, legacy zero ties,
complete-set order validation, stale/foreign/duplicate inputs, no-op revisions, concurrent
reorders/creation, archived presentation-only changes, append-on-create/copy, pinned publication
order, history and discard. Run affected curriculum publication/current-subject/options/copy,
Delivery and promotion-option consumers, HTTP permission/schema checks, API generation/check/tests
and the frontend ordering helpers/browser fixtures. Predecessor migrations use historical SQL
fixtures; current runtime services run only after their required schema is available.

## Curriculum credit criteria

Curriculum basic-credit criteria use the same owned disposable runner:

```bash
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 ./scripts/test_backend_school.sh curriculum_credit -- --test-threads=2
cargo test --manifest-path backend-school/Cargo.toml -p school-academic-core credit_criteria
cargo test --manifest-path backend-school/Cargo.toml -p school-academic-core credit_category
```

The fixtures cover clean 135/retry and populated 134 preservation with an active amendment,
view identity/grants, empty legacy settings, strict bounded JSON, normalized decimal no-ops,
stale/concurrent/token/tenant refusal, explicit covered-grade review and independent criteria
revisions. Publication/history/discard/preview cases retain actual rules while excluding only
revision metadata from semantic comparisons; unmet warning targets permit publication. Copy
retains destination settings. Unknown pinned catalog classifications keep null credit categories
in current and historical requirements/options, even after a later known revision exists.
Run affected publication/order/current-subject/options/copy consumers, HTTP permissions,
API schema/generate/check/test and documentation policy with the existing focused recipes.
All mutation fixtures are synthetic; no production criteria or curricula are written.

The deferred-upload cleanup protocol is exercised by File Platform's `cleanup_watch_tests` family
and `profile_relationships::tests`, using the owning disposable PostgreSQL 18.6 fixture. Run those
with the same `TEST_DATABASE_URL` ownership protocol as the existing Files suite; do not point them
at production. Cases include independent late PUT completion after client cancellation, HEAD 404,
real migration-039 Certificate hard purge and reconstructed-worker recovery; stale cleanup claims,
namespace refusal, owner-only legacy binding (including a runtime role with the writable evidence
GUC), manifest-wide revision validation, and expiry/promotion row-lock races. Migration 137 is
required in addition to 136. Root `services::cleaner::phase_tests` includes persisted cross-sweep
queue fairness and a managed watch path through actual AdminClient/Directory/PoolManager with a
single physical connection and DB admission slot during blocked storage HEAD. Library-only tests
do not substitute for that application composition regression.

The `file_storage_namespace` binary has a pure inventory-validation unit test. Its rollout check
must also be verified on disposable canonical owner-role databases with an independently trusted
complete inventory digest: correct mappings pass, changed bytes/omitted inventory bytes, wrong-school
or duplicate URL mappings, missing schema 137, unknown legacy namespaces and mismatched providers
fail closed. Check/dry-run must leave all rows and permissions unchanged. Apply tests use exact
watch IDs plus immutable identity digests and expected row revisions, with the actual table owner;
no test-only production bypass is supported. Do not log URL/key values in fixture evidence.

## Standalone namespace operator tool

For the fixed academic-148 curriculum observation collector, run
`node --test scripts/tests/pipeline-academic148-observations.test.mjs` with the pinned Node
runtime. This covers the complete canonical, contiguous current local timeline `1..N`, with `N >= 149`,
the unchanged fixed 001–148 SHA384 historical manifest, refusal of remote schemas 149 and later,
private credential transport, fixed
read-only identity/transaction controls, bounded failures, aggregate reconciliation and
artifact rejection. Its focused disposable PostgreSQL/TLS case reuses the existing fixture
owner; it does not contact production. The Backend-owned
`academic148_curriculum_observations` integration test independently checks the fixed SQL
predicates and history/checkpoint evidence:

```bash
./scripts/test_backend_school.sh --integration academic148_curriculum_observations -- --test-threads=1
```

Deployment workflow changes also require the
owning `./scripts/pipeline verify --scope deployment` suite. Local fixture evidence does not
establish the cause in a real tenant. The optional historical Operations flag is not a prerequisite
for the approved migration-149 recovery and cannot observe a version-149 database.

For the version-149 Pipeline consumer and bounded migration diagnostics, run:

```bash
node --test scripts/tests/migration-completion-gate.test.mjs scripts/tests/pipeline-storage-namespace.test.mjs
```

These execute the real release filter and remote adapter: latest version at least 149, context
version 149, all six exact distinct check codes passing, absent/duplicated/substituted evidence
refusal, and version-bound diagnostic codes without private output. Keep the existing complete
tenant coverage, maintenance, immutable image, drain and replay cases. The owning deployment
suite additionally verifies shared orchestration, Bats, Compose and actionlint. Backend-owned
atomic 147→149 fixtures must separately verify original physical-column/JSON preservation,
native 148 phase evidence, transitive nonreceipt proof, rollback/cancellation and cross-connection
visibility, existing-148 nonnull dates, fresh provisioning, pool size one, and missing or invalid
149 readiness evidence through the dedicated owning fixture:

```bash
./scripts/test_backend_school.sh --integration academic149_receipt_recovery -- --test-threads=1
./scripts/test_backend_school.sh --integration academic149_receipt_recovery_refusals -- --test-threads=1
BACKEND_SCHOOL_TEST_BIN=backend-school ./scripts/test_backend_school.sh \
  context_status_is_pending_below149_and_unavailable_without_its_pool -- --test-threads=1
```

The separate refusal target checks unsupported receipt states and dependency/trigger drift without
weakening the unchanged migration-148 predicates. The status filter belongs to the application
binary, not either integration-test target; it checks pending status below 149 and unavailable
status when the version-149 pool is absent.

Select further migration-unit, Academic Core context and architecture checks with the Backend
implementation. No fixture may use a production database or edit applied migration/history bytes.

Production release uses the main executable in the exact prepared, digest-pinned School image:
`backend-school migrate-tenants`, then `backend-school storage-namespace check-admin`, and only
then the matching application server. `context-admin` and offline `routing-fingerprints` expose
only the approved count/digests. Explicit `attest-admin` additionally requires the strict
`FILE_STORAGE_NAMESPACE_ATTESTATION_JSON` and a private persistent
`FILE_STORAGE_NAMESPACE_MANIFEST_DIRECTORY`; no ordinary release binds namespaces. No second
release artifact or native operator build is required. Use the controlled dispatch, journal and
recovery procedure in [Operations](./OPERATIONS.md).

Run the actual shell orchestration fixtures with existing Node 24.22.0, Bash, jq and Python 3:

```bash
node --test scripts/tests/pipeline-storage-namespace.test.mjs   scripts/tests/pipeline-maintenance.test.mjs scripts/tests/pipeline-policy.test.mjs
```

They execute the real remote adapter and production start block with synthetic Podman commands,
covering strict manual-only transport, stop/verify/remove/migrate/check/start order, failed gates,
private durable proof/manifests, same-target replay, empty inventory, routing/inventory mismatch,
custom PostgreSQL CA mounts and safe failure diagnostics. They verify the rootless UID/mount
arguments and host directory/file permissions; they do not replace an actual rootless Podman
permission/deployment rehearsal. Run the owning deployment suite for ShellCheck/shfmt/Bats,
actionlint, existing release/cutover guards and Compose validation. The Backend-owned fixtures
cover canonical migrations, complete/inactive inventory, database ownership, explicit binding and
startup-before-spawn refusal against disposable PostgreSQL. Record those checks separately from
successful production migration/readiness and authenticated smoke.

For a separate local operator, the compatible `file_storage_namespace` wrapper shares the same
application-owned CLI implementation. Obtain it from the exact approved checkout and unchanged
lockfile using the existing selected target/cache:

```bash
cargo build --manifest-path backend-school/Cargo.toml --locked --release --bin file_storage_namespace
namespace_target_dir="$(cargo metadata --manifest-path backend-school/Cargo.toml --locked --format-version 1 --no-deps | jq -er '.target_directory')"
namespace_tool="$namespace_target_dir/release/file_storage_namespace"
git rev-parse HEAD
sha256sum backend-school/Cargo.lock "$namespace_tool"
```

This optional native recipe assumes no target-triple override; OS, architecture, libc and linked
libraries must fit the operator host. Verify the approved revision, lockfile and artifact digest
after transfer. Debug/test builds do not establish release compatibility. The wrapper never starts
a server or substitutes another migration engine; production rollout uses the prepared main image.

### Owned load cleanup operation

Run the focused owner suite while diagnosing cleanup transport, proof, workflow or journal changes:

```bash
node --test scripts/tests/pipeline-owned-load-cleanup.test.mjs
```

This suite owns the pure Python proof/controller tests and an actual disposable PostgreSQL 18.6
owner/TLS transport fixture. It verifies runtime TEMP refusal, owner TEMP/function/DML access,
verify-full rejection, inert input hashes, redirects/proxies, receipt and intent links, controller
loss, no-dispatch abort, non-replay, full observation duration, and counter-floor preservation.
Only its own Docker container/network are removed. It does not connect to production or generate
load. The fixture has no production bypass in the executor CLI.

The suite also runs trusted-bootstrap cases for secret confinement, the no-intent abort without
DNS credentials, and mandatory verification before post-intent recovery. The deployment runner's
`api_dns_verification.bats` cases use mutation-denying stubs to verify the provider's read-only
path, exact legacy hash, private source copies and evidence, and refusal of DNS/provider drift.

The existing `./scripts/pipeline verify --scope deployment` includes this Node owner alongside
all affected production workflow/interlock guards, ShellCheck/shfmt and actionlint. Do not run
its Python children separately and repeat them without a changed input or diagnostic need. Record
operational inputs/receipts separately from local verification results; Actions never certifies
local tests. Production execution still requires the fixed reviewed bundle, fresh approval under
the shared lock and the actual 300-second observation described in Operations.

### Current Delivery and Assessment ownership

The current Delivery suite covers exact target/group scopes, direct registry saves, stable
teacher assignment identity and preserved actual roster dates. Current teacher allocation is
the shared source for Assessment, Gradebook, learner evaluations and Results access. The
Assessment current initialization port fills only missing coordinators inside the accepted save;
editing controls, existing plans, scores, confirmations and independent Results locks retain
their own domain rules. Keep focused independent-control and access denial coverage alongside
the current teacher no-op/change regression.

The current migration fixture must verify inactive placement removal, exact retained child IDs,
Supervision detachment with saved evaluations, unchanged actual Attendance/membership facts,
opening-policy boolean/revision preservation and deletion of Delivery-owned historical payloads.
Unknown old Delivery event codes under its three exclusive entity types must also disappear;
Catalog, Curriculum, Lifecycle and global Results history remain byte-identical. Ambiguous
LINKED references to a removed placement must refuse without partial cutover.

### Staff direct file transfer

`school-staff-file-transfer` owns ephemeral same-school discovery, consent and host-only WebRTC
signaling. From `backend-school`, run its pure/runtime suite with
`cargo test -p school-staff-file-transfer --lib` and the moved SSE lifecycle suite with
`cargo test -p school-staff-http file_transfer --lib`. Staff HTTP retains the separate concrete
states and root composition injects one runtime. Run the protected cookie/CSRF, staff-only,
tenant/session isolation, development SSE hint, body-limit and revocation fixture with
`./scripts/test_backend_school.sh file_transfer_http -- --test-threads=1`; the exact stream-path
hint guard is covered by `file_transfer_hint_tests`. Regenerate/check API contracts when changing
its Rust DTOs or endpoints.

The loopback browser fixture uses native EventSource/WebRTC against a synthetic metadata-only HTTP/SSE service. From `frontend-school`, use the pinned Node runtime, complete type checks, build the production frontend, and start an owned preview in a separate shell:

```bash
PUBLIC_BACKEND_URL=http://127.0.0.1:8080 PUBLIC_SCHOOL_SUBDOMAIN=sandbox npm run check
PUBLIC_BACKEND_URL=http://127.0.0.1:8080 PUBLIC_SCHOOL_SUBDOMAIN=sandbox npm run build
npm run preview -- --host 127.0.0.1 --port 4173 --strictPort
```

Warm `/staff/tools/file-transfer` once before running the fixture:

```bash
E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test tests/e2e/staff-tools-file-transfer.spec.ts --project=chromium --workers=1
node --experimental-strip-types --test tests/static/file-transfer.test.mjs tests/static/file-transfer-storage.test.mjs tests/static/file-transfer-lifecycle.test.mjs
```

Keep source, product builds and Docker network creation/removal separate from each native browser run; Chromium can otherwise report `ERR_NETWORK_CHANGED`. The native cases cover ordered zero-byte and duplicate-name batches, exact-hash receipt with bounded source reads, files above the former 64 MiB limit, a batch above 128 MiB, and more than twenty files with paged manifest/download lists. Six recipients use independent native connections and distinct staff sessions; a seventh stays queued before server admission. These are correctness tests, not performance benchmarks. Live MB/s is sampled from remotely acknowledged writes for senders and awaited OPFS writes for receivers.

Protocol 3 sends only immutable count/total summaries through HTTP/SSE. The page becomes ready automatically. A recipient can authorize the exact count/total batch with one Receive action, or optionally preview its peer manifest before Receive. The session seals and validates the manifest, then awaits the chosen destination before authorizing binary bytes. Native tests verify no binary content from presence or preview alone, destination readiness, uncertain/late metadata acceptance and stage ownership, cumulative disk-write credit under a stalled OPFS write, quota refusal preserving completed files, active-clear refusal, manifest/archive cancellation and identity disposal. OPFS namespace locks protect another active tab from stale collection. Unsupported receiving APIs leave sending available.

Receive defaults to automatic saving. When the platform exposes `showDirectoryPicker`, the Receive click opens it before awaiting destination preparation. The folder fixture returns a native browser directory handle outside the temporary transfer namespace; it verifies gesture ordering, fresh indexed destinations, preservation of completed files and existing user files through clear/logout, current-partial cleanup, refused selection, explicit browser fallback and stale dialog fencing. This does not automate a real operating-system folder chooser or certify mobile Gallery integration. Browser-download mode automatically requests completed files with correct MIME/name through one bounded prefix pump. Tests cover exact automatic-download contents and blocked-download manual recovery; a request is not proof that the browser saved a file. Multiple-download permission and whether photos appear in Gallery remain device/browser behavior.

Download-all streams stored ZIP64 entries from the selected destination into an OPFS archive. The browser fixture independently verifies archive entry order, Unicode/duplicate names, exact contents and CRCs with Python's standard `zipfile` reader, and repeats the cached archive download. ZIP creation requires additional browser storage; quota estimates are advisory and actual write/close errors remain authoritative. The pinned ZIP library retains central-directory metadata in memory, so browser resources still constrain practical batch size. Completed files remain accessible after partial transfer failure or local stop. Clear, identity disposal and page closure remove OPFS temporary data; files already closed in a chosen device folder remain permanently on the device. Helper fixtures also cover held file-close cancellation, manifest indexing/paging, advisory quota, lock cleanup, archive-safe names and abort behavior.

Recovery tests cover the sixty-second hidden pause and visible auth reconciliation, fresh-device recovery after native SSE loss, retained exact unsent File objects and recipient choices, interrupted-job cancellation without replay, and refusal to automatically repeat an ambiguous registration POST. The feature lifecycle harness also checks bounded safe-auth backoff, terminal draft reset before central auth changes, logout/account replacement, disposal during reconciliation, and held-HTTP one-click stage ownership.

For browser acceptance, use disposable staff sessions in one school: enter the tool and verify automatic presence, select several files and recipients, press Send, then press Receive once per recipient and verify automatic saving. Optionally preview the ordered name/size manifest first. Return from the OS file picker and temporarily interrupt connectivity to confirm the unsent selection remains and the device becomes ready again without resending old work. Queue more recipients than the server parallel limit, decline or slow one recipient, and confirm the others continue. Also cancel, disconnect one browser, revoke its session, receive a new batch after explicitly clearing old downloads, and try a network with client isolation. An unknown create result must keep its admission slot reserved until its matching pair closes or the device is explicitly restarted. Confirm the peer connection uses `iceServers: []` and only host candidates; unavailable direct connectivity must show failure without relay fallback. The backend never receives file bytes.

### Manual supervision cycle status

Run the focused workflow and preparation cases through disposable PostgreSQL:

```bash
./scripts/test_backend_school.sh supervision -- --test-threads=1
./scripts/test_backend_school.sh --package school-supervision -- --test-threads=1
./scripts/test_backend_school.sh term_preparation_tests -- --test-threads=1
```

The package suite includes a database-backed single-connection hydration case and
therefore also uses the disposable database runner. The supervision cases include
populated 158→159 preservation, unknown dependency
refusal with atomic rollback/retry and native migration replay, strict retired-field
API rejection, explicit booking states, returned correction/audit atomicity and
return versus evaluator submission serialization. The result workflow checks automatic
publication on the final required submission, acknowledgement after cycle closure,
partial-result access, optional evaluation cutoff, and a single notification under
concurrent submits and retries. Accepted evaluations also protect the rubric, including
empty evaluations of templates with optional items only. The 168→169 fixture checks
status reconciliation, correction of incomplete required evaluations, preserved
history and evaluator evidence, read-grant migration, and rollback before retry.
Preparation verifies fresh draft cycles/staff targets without date mappings or
operational observation copies; exam date mapping checks remain separate.
