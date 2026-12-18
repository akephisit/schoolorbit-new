# PR-prebuilt backend-school image: implementation plan

Approved design: [PR-prebuilt backend image](../specs/2026-12-18-pr-prebuilt-backend-image-design.md)
(the owner approved it on 2026-12-18).

## Steps

1. **Policy** (`scripts/lib/pipeline-policy.mjs`)
   - Export `controlPathChanged(files)` and `prebuildSelection(files)`:
     - only `backend-school` is selected;
     - nothing is selected when a control path changed.
   - The PR plan in `scripts/pipeline.mjs` adds `prebuild` and the selected `hashes`, but only
     when `PREBUILD_ENABLED=true` and `PREBUILD_SAME_REPOSITORY=true`. The `prebuild` output is
     written for the workflow.
2. **Provenance owner** (`scripts/lib/pipeline-pr-image.mjs`)
   - `find`: on a PR, reports an earlier successful run of the same head that already published
     a matching image.
   - `adopt`: on main, verifies the merged PR, its head, its control paths, the run, the attempt
     jobs, the artifact, the input hash and the image label. It then tags `input-<hash>`.
   - Any verification miss writes `adopted=false` with a bounded reason; it never fails the job.
     Real API, git or registry errors fail the step.
3. **Workflows**
   - `pipeline.yml`:
     - the plan step passes the variable and the same-repository flag;
     - new `prebuild` matrix job, the only PR job with `packages: write`;
     - the gate requires a selected prebuild;
     - new non-blocking `cache-refresh` job after a successful release when an image was
       adopted.
   - `prepare.yml`:
     - full history for backend-school;
     - an adoption step before the reuse lookup;
     - an adoption marker artifact.
4. **Retention** (`scripts/prune_ghcr_versions.mjs`)
   - Delete runtime versions whose only tags are `pr-<run>-<attempt>` once they are older than
     14 days.
   - An adopted version (`pr-*` + `input-*`) is pruned as a release.
5. **Documentation**
   - `docs/OPERATIONS.md`: PR build, adoption, fallback, trust boundary, variable, retention.
   - `docs/TESTING.md`: the "PRs only plan" sentence and the test commands.

## Verification

- `node --test scripts/tests/pipeline-pr-image.test.mjs`. This is a new suite using a fake
  `gh`/`docker` and a real git fixture. It covers adopt, refusal reasons and `find`.
- `node --test scripts/tests/pipeline-policy.test.mjs scripts/tests/pipeline-github.test.mjs scripts/tests/prune-ghcr-versions.test.mjs`
- `node --test frontend-school/tests/static/school-release-deployment.test.mjs frontend-school/tests/static/deployment-installer.test.mjs frontend-school/tests/static/documentation-policy.test.mjs`
- Independent read-only review of the complete diff before ready.
- **Operational trial after merge:** set `PR_BACKEND_PREBUILD_ENABLED=true`, then run one
  backend PR (adopt) and one PR that touches control paths (refuse).
