# PR-prebuilt backend-school image

Status: approved by the owner on 2026-12-18. Implementation plan: [plan](../plans/2026-12-18-pr-prebuilt-backend-image.md).

## Problem

A backend-school release spends most of its post-merge time compiling. Observed main
Pipeline runs from 2026-11-18 to 2026-12-09:

- `prepare / Prepare backend-school` takes 6.3–9.8 minutes, of which the application
  compile layer (`fresh-builder`) is about 5.8 minutes.
  - In run [47186633396](https://github.com/akephisit/schoolorbit-new/actions/runs/47186633396),
    32 of 62 workspace compilations missed sccache.
  - The 4-vCPU runner was saturated throughout.
- Backend releases take 12–18 minutes from merge to acceptance; frontend-only releases take
  7–8 minutes.

More caching cannot remove the remaining misses: they are the changed crates and their
dependents. The owner does not want paid larger runners. The repository is public, so
standard GitHub-hosted runner minutes are free.

The compile can move earlier instead. Today the same source is compiled once, after merge,
on the critical path.

## Goal

When a same-repository PR changes backend-school inputs, its PR Pipeline builds the
runtime image. After merge, the main Pipeline adopts that exact image instead of
compiling again, but only when it can verify that the image came from a trusted build of
the merged inputs. Otherwise main builds exactly as it does today.

Expected effect: when the PR build has finished before merge, main `prepare` for
backend-school drops from 7–9 minutes to under 1 minute. A backend release then takes
about 6–8 minutes from merge.

The gain is real only when the build finishes before the PR is merged, for example while
the PR is a draft under review or local verification. If a PR is marked ready right after
its last push, merging waits for that build, and the total time is about the same as
today.

## Non-goals

- Frontend artifacts. They take 1.5–2 minutes and could use the same mechanism later, as a
  separate change.
- backend-admin. It rarely changes and keeps the current path.
- Fork or external PRs. They never build or publish images.
- Changing release, maintenance, acceptance or rollback behaviour. The release workflows
  still consume one prepared manifest bound to the main SHA and input hash.
- Changing what `inputHash` covers.

## Design

### 1. PR build job (pipeline.yml / prepare.yml)

The PR Pipeline gains a `prepare-pr` path for `backend-school` that runs when all of the
following hold:

- the event is `pull_request` and `head.repo.full_name == github.repository`;
- the PR plan's commit classification selects the `backend-school` runtime owner (the
  existing `classify` deploy set);
- the PR diff from its merge base touches no control path (see 3). A PR that changes
  control paths still plans and merges normally, but main rebuilds it.

The PR plan adds `hashes['backend-school']`. Its value is computed with the existing
`inputHash` at the PR merge candidate. The branch must be up to date with main before it
merges, and a merge of an up-to-date branch has the same tree as its head. The PR value
therefore equals the main value whenever adoption is possible. Adoption still recomputes
and compares the hash; it never assumes it.

The job reuses `.github/actions/build-backend-image` unchanged, with these differences:

- **Read-only caches.** It reads the main-owned BuildKit registry cache and does not export
  to it (the current non-main policy). Its sccache writes go to the PR's own cache scope,
  which GitHub isolates from main.
- **Unique tag.** It pushes the image to the existing `schoolorbit-backend-school` package
  under `pr-<run_id>-<attempt>` only. It never writes an `input-*` or SHA tag, and never
  reuses a `pr-*` image from another run.
- **Manifest artifact.** It uploads a `pr-image-backend-school` artifact containing:
  `{schemaVersion, component, inputHash, digest, prHead, runId, attempt}`.
- **Permissions.** Only this job gets `packages: write`. Fork PRs cannot receive it.

`Pipeline gate` on a PR requires this job's success when it was selected. Merge therefore
waits for a selected PR build, and a compile failure is found before merge.
`team_merge.mjs` needs no change; it already requires the exact-head gate.

The PR concurrency group keeps `cancel-in-progress`, so only the latest head of a PR keeps
building.

### 2. Adoption on main (prepare.yml, before "Find exact reusable OCI inputs")

A new script, `scripts/lib/pipeline-pr-image.mjs adopt`, runs only for `backend-school` on
main runs where `input-<hash>` does not exist yet. It adopts only when every check below
passes. Each check uses GitHub API data or git objects on the main runner:

1. HEAD `M` is a two-parent merge commit, and `H = M^2`.
2. Exactly one merged PR has `merge_commit_sha == M`, `head.sha == H`, base `main`, and
   `head.repo == repository`.
3. `git diff --quiet $(git merge-base M^1 H) H -- <control paths>` succeeds: the PR did not
   change control paths.
4. A Pipeline run exists that matches all of:
   - `path == .github/workflows/pipeline.yml`;
   - `event == pull_request`;
   - `head_sha == H`, with the same head repository;
   - `status == completed`, `conclusion == success`.

   The newest matching run attempt is used. In that attempt, both `Pipeline gate` and the
   PR build job succeeded.
5. That attempt's `pr-image-backend-school` artifact is not expired, belongs to that run and
   attempt, and parses. Its fields match:
   - `component`, `prHead == H`, `runId` and `attempt`;
   - `inputHash` equals main's freshly computed `plan.hashes['backend-school']`;
   - `digest` is `sha256:` followed by 64 hex characters.
6. `docker buildx imagetools inspect <image>@<digest>` succeeds, and the image carries
   `org.schoolorbit.input-hash=<hash>`.

On success it runs
`docker buildx imagetools create --tag <image>:input-<hash> <image>@<digest>`. The existing
"Find exact reusable OCI inputs" step then reports `reused=true`, and every later step,
manifest and release check is unchanged.

Any failed check is recorded with a bounded reason in the step summary and in an
`::notice` (`pr-image adopted=false reason=…`). The job then builds as today. Adoption
never fails the job; only real API or registry errors are retried or fail.

### 3. Why this is trustworthy

**Control paths.** These use the existing `control` pattern in
`scripts/lib/pipeline-policy.mjs`, exported for reuse: `.github/`, the pipeline scripts,
installer, proxy and compose files.

**Workflow code.** A `pull_request` run executes the workflow files of its merge candidate.
Check 3 means those files come unchanged from a main commit. The build was therefore
performed by trusted main orchestration, and everything it compiled is inside the input
hash, which main recomputes. Main has never treated an orchestration difference between
two main commits as a reason to rebuild an existing `input-*` image, so this check applies
the same policy.

**Laundering.** A PR could have an earlier head that changed workflows, pushed a bad image,
and then reverted the change. The adopted digest must come from the manifest of a run
whose head is exactly the merged head `H`. That run executed trusted code, built its own
image, and reused no `pr-*` image.

**Residual risk.** This does not add the capability to publish packages from a PR, but it
does put it to use. Today a same-repository collaborator's PR can already request
`packages: write` in its own `pipeline.yml`, provided the repository's default token
policy allows it. Such a PR could then push an `input-*` tag that main reuses. Main also
merges trusted collaborators with zero approvals. This design keeps that trust boundary
and does not widen it. Closing that pre-existing gap (verifying the provenance of every
`input-*` tag) is out of scope; it is recorded as follow-up.

### 4. Keeping main caches warm

When main adopts an image, it does not compile, so the main-scope sccache and the BuildKit
registry cache stop advancing. PR builds can only read those caches, so later PR builds
would miss more crates over time.

After `release / accept` succeeds, a non-blocking `cache-refresh` job on main rebuilds
backend-school:

- It uses the same recipe with main cache exporters.
- It produces no runtime tag, manifest or release effect.
- It runs off the critical path and is skipped when main built the image itself.
- Its failure is a warning only.

### 5. Retention

`scripts/prune_ghcr_versions.mjs` today treats only SHA and `input-*` tags as release tags.

- Extend it to delete versions whose only tags are `pr-*`, once they are older than 14
  days.
- Never delete a version that also carries an `input-*` or SHA tag. An adopted digest gains
  an `input-*` tag and is therefore kept under the existing release retention.

### 6. Documentation and rules

- Update `docs/OPERATIONS.md` and `docs/TESTING.md`, which currently say "PRs only plan".
  Cover the PR build, adoption checks, the fallback, the trust boundary and the pruning
  rule.
- `.rules` already allows "selected release builds" on GitHub, and this design adds no test
  suites to Actions, so no rule change is expected. The reviewer confirms this.

## Verification

Local tests use a fake GitHub API and git fixtures in the `scripts/tests` style.

**Adoption script:**
- It adopts one valid case.
- It refuses each of these:
  - a non-merge HEAD;
  - a PR whose head repository differs;
  - a PR that is not merged, or has a different merge commit;
  - changed control paths;
  - a run with another head, event, path or conclusion;
  - a newer failed attempt;
  - a failed build or gate job;
  - an expired artifact, or one from another run or attempt;
  - an input-hash mismatch;
  - a malformed digest, or a missing or mismatched image label.
- Every refusal leads to an ordinary build.

**Planner:** a PR plan gains the backend hash only when backend-school is selected and no
control path changed. The main plan is unchanged.

**Workflow guards** (`frontend-school/tests/static/school-release-deployment.test.mjs`):
- the PR build job is limited to same-repository PRs;
- `packages: write` is scoped to that job only;
- the job writes no `input-*` or SHA tag and does not export caches;
- the gate depends on it;
- the adoption step runs before the reuse lookup;
- `cache-refresh` runs after acceptance and cannot fail the release.

**Pruning:** fixtures for `pr-*`-only, mixed-tag and young versions.

**Existing suites:** `pipeline-github`, `pipeline-policy`, `documentation-policy` and the
deployment workflow suite.

**Operational trial** after merge:
- A backend PR built as a draft, then marked ready, must show `pr-image adopted=true`, main
  `prepare` under 1 minute, and a successful release and acceptance.
- A PR that also touches `.github/` must show `adopted=false reason=control-paths`, then an
  ordinary build.

## Rollout and rollback

- Ship behind the repository variable `PR_BACKEND_PREBUILD_ENABLED`:
  - when it is not `true`, PRs only plan and main never adopts, which is today's behaviour;
  - turning it on or off needs no code change.
- Rollback: unset the variable. PR images remain until they are pruned; the release path
  is unaffected.

## Risks

- **Minutes and queueing:** every push of a backend PR builds for about 8 minutes. This
  costs nothing on a public repository, but uses concurrency slots. A newer head cancels
  the older build.
- **Ready-to-merge wait:** a PR marked ready during its build merges only once the build
  passes. This is a deliberate change: failures surface before merge.
- **API surface:** adoption depends on Actions run and artifact APIs that `team_merge.mjs`
  and `release_preflight.mjs` already use.
- **Classification:** this is a high-risk change to CI, build and deploy. It requires
  independent read-only review of the complete diff before ready, and an operational trial
  before the variable stays on.

## Follow-up (separate changes)

- Verify the provenance of every `input-*` tag before reuse.
- Apply the same adoption to frontend-school prepared bundles.
- Let release preflight, maintenance entry checks and frontend staging start in parallel
  with preparation.

## Revision after independent review (2026-12-19)

The first review found that sections 1 and 3 did not hold against a same-repository pusher:
- a `pull_request` run of the same head against a hostile base branch could supply the digest;
- the recipe's host-executed snapshot selection ran PR code while the registry credential was
  present;
- earlier heads could poison the PR-scope compiler cache.

On 2026-12-19 the owner chose full hardening. This revision supersedes those sections. The
canonical description now lives in `docs/OPERATIONS.md` ("PR-prebuilt backend image").

**PR build**
- It uses `docker/build-push-action` directly, mirroring the recipe's final build under a parity
  test. It has no host-executed PR code and no compiler-cache secrets, and reads only main-owned
  caches.
- It signs build provenance for its run-owned digest.
- It may skip rebuilding when an earlier run of the same head published an image. This reuse is
  an optimization only.

**Main adoption**
- Run artifacts are only pointers to candidate digests.
- Trust requires all of:
  - the input-hash label;
  - `gh attestation verify`: signed by this repository's `pipeline.yml`, on a GitHub-hosted
    runner, for `refs/pull/<n>/merge` and a `pull_request` trigger;
  - a signed merge candidate whose parents are a main-history commit and the merged head.
- Adoption never fails the job: errors fall back to the ordinary build.
- It tags with `--prefer-index=false` and checks the resulting digest.

**Workflow conditions**
- `release` and `cache-refresh` state `!cancelled()` and their required upstream results.
- The backend checkout's `fetch-depth` is quoted (`'0'`).

## Second revision after re-review (2026-12-19)

The second review found that the PR-side archive reader ran `python3 -c` in the checkout, where a
repository-root `zipfile.py` could shadow the standard library while the job held its
credentials. It also found that copying the build into `pipeline.yml` moved an artifact build out
of the hashed recipe, contrary to `.rules` §10.

Within the owner's full-hardening decision:
- The PR build uses the recipe's new `untrusted_source` mode: no host-run repository code, plain
  `fresh-builder`, and no compiler-cache secrets.
- Archives are read with isolated Python in an empty directory.
- An unmerged backend `Dockerfile` change is never prebuilt.
- The signer URI must match exactly.
- External calls are time-bounded, and the adoption steps use `continue-on-error` with timeouts.
- The full-history checkout applies only while the variable is enabled.

## Third review follow-up (2026-12-19)

Where sections 1–4 above conflict with the revisions, the revisions and `docs/OPERATIONS.md` are
authoritative.

In particular:
- PR builds use no PR-scope compiler cache and go through the recipe's untrusted mode.
- Same-head reuse exists as an optimization.
- `cache-refresh` mirrors the recipe under a parity test instead of calling it.

Follow-up changes:
- Calls are bounded to 60 seconds and the adoption steps to 3 and 4 minutes, and the preparation
  job timeout grows by that bound.
- A drifted tag is refused as `tag-mismatch`.
- `.node-version` changes are blocked like Dockerfile changes.
- The prebuild's setup-node does no package caching.
- PR-only images are kept 21 days.
