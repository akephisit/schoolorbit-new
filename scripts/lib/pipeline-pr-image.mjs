#!/usr/bin/env node
// Provenance owner for PR-prebuilt backend images. See docs/OPERATIONS.md
// ("PR-prebuilt backend image") for the trust boundary this enforces.
//
//   find   (PR run)   report an earlier successful run of this exact PR head that
//                     already published a matching image, so the build can be skipped.
//   adopt  (main run) verify the merged PR's own build and tag it input-<hash>.
//
// A verification miss is not an error: it writes adopted=false (or found=false) with
// a bounded reason and the caller builds normally. API, git and registry failures
// throw, so the step fails instead of silently guessing.
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { controlPathChanged, prebuildComponents } from './pipeline-policy.mjs';

export const ARTIFACT_PREFIX = 'pr-image-';
const PIPELINE_PATH = '.github/workflows/pipeline.yml';
const SHA = /^[0-9a-f]{40}$/;
const HASH = /^[0-9a-f]{64}$/;
const DIGEST = /^sha256:[0-9a-f]{64}$/;
const OWNER = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?$/;

class Refusal extends Error {
  constructor(reason) {
    super(reason);
    this.reason = reason;
  }
}
const refuse = (reason) => {
  throw new Refusal(reason);
};

const run = (command, args, options = {}) =>
  execFileSync(command, args, { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024, ...options });
const api = (route) => JSON.parse(run('gh', ['api', route]) || '{}');
const pages = (route) =>
  JSON.parse(run('gh', ['api', '--paginate', '--slurp', route]) || '[]');
const git = (...args) => run('git', args).trim();

export function jobName(component) {
  return `Prebuild ${component}`;
}

export function imageRepository(owner, component) {
  if (typeof owner !== 'string' || !OWNER.test(owner)) throw new Error('Invalid registry owner');
  if (!prebuildComponents.includes(component)) throw new Error('Unsupported prebuild component');
  return `ghcr.io/${owner.toLowerCase()}/schoolorbit-${component}`;
}

function readArtifact(repo, artifact, name) {
  const temp = mkdtempSync(path.join(os.tmpdir(), 'pr-image-'));
  try {
    const archive = path.join(temp, 'artifact.zip');
    const output = path.join(temp, name);
    // A failed download is a real error; a malformed archive only disqualifies this run.
    writeFileSync(
      archive,
      execFileSync('gh', ['api', `/repos/${repo}/actions/artifacts/${artifact.id}/zip`], {
        maxBuffer: 1024 * 1024
      })
    );
    try {
      execFileSync(
        'python3',
        [
          '-c',
          'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.namelist()==[sys.argv[3]]; assert z.getinfo(sys.argv[3]).file_size<65536; open(sys.argv[2],"wb").write(z.read(sys.argv[3]))',
          archive,
          output,
          name
        ],
        { stdio: ['ignore', 'ignore', 'ignore'] }
      );
      return JSON.parse(readFileSync(output, 'utf8'));
    } catch {
      return null;
    }
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}

// Every successful pull_request Pipeline run of this exact head, newest first.
function headRuns(repo, head, excludeRunId) {
  const runs = pages(
    `/repos/${repo}/actions/workflows/pipeline.yml/runs?event=pull_request&head_sha=${head}&per_page=100`
  ).flatMap((page) => page.workflow_runs || []);
  return runs
    .filter(
      (entry) =>
        String(entry.id) !== String(excludeRunId ?? '') &&
        entry.path === PIPELINE_PATH &&
        entry.event === 'pull_request' &&
        entry.head_sha === head &&
        entry.repository?.full_name === repo &&
        entry.head_repository?.full_name === repo &&
        entry.status === 'completed' &&
        entry.conclusion === 'success' &&
        Number.isSafeInteger(entry.run_attempt) &&
        entry.run_attempt >= 1
    )
    .sort((left, right) => right.id - left.id);
}

// The run's own successful build of this component, bound to its latest attempt.
function verifiedBuild(repo, entry, { component, head, hash }) {
  const jobs = pages(
    `/repos/${repo}/actions/runs/${entry.id}/attempts/${entry.run_attempt}/jobs?per_page=100`
  ).flatMap((page) => page.jobs || []);
  const gate = jobs.filter((job) => job.name === 'Pipeline gate');
  const build = jobs.filter((job) => job.name === jobName(component));
  if (gate.length !== 1 || gate[0].conclusion !== 'success') return null;
  if (build.length !== 1 || build[0].conclusion !== 'success') return null;
  if ([...gate, ...build].some((job) => job.run_attempt !== entry.run_attempt || job.head_sha !== head)) return null;
  const artifacts = pages(`/repos/${repo}/actions/runs/${entry.id}/artifacts?per_page=100`)
    .flatMap((page) => page.artifacts || [])
    .filter(
      (artifact) =>
        artifact.name === `${ARTIFACT_PREFIX}${component}` &&
        !artifact.expired &&
        String(artifact.workflow_run?.id) === String(entry.id)
    );
  // A build that reused an earlier run publishes nothing; that earlier run is checked on its own.
  if (artifacts.length !== 1) return null;
  const manifest = readArtifact(repo, artifacts[0], `${component}.json`);
  const valid =
    manifest?.schemaVersion === 1 &&
    manifest.component === component &&
    manifest.prHead === head &&
    String(manifest.runId) === String(entry.id) &&
    manifest.attempt === entry.run_attempt &&
    typeof manifest.inputHash === 'string' &&
    HASH.test(manifest.inputHash) &&
    typeof manifest.digest === 'string' &&
    DIGEST.test(manifest.digest);
  if (!valid) return null;
  if (manifest.inputHash !== hash) return null;
  return { runId: entry.id, attempt: entry.run_attempt, digest: manifest.digest };
}

export function findBuild(repo, { component, head, hash, excludeRunId }) {
  for (const entry of headRuns(repo, head, excludeRunId)) {
    const build = verifiedBuild(repo, entry, { component, head, hash });
    if (build) return build;
  }
  return null;
}

function imageExists(reference) {
  try {
    run('docker', ['buildx', 'imagetools', 'inspect', reference], { stdio: ['ignore', 'pipe', 'pipe'] });
    return true;
  } catch (error) {
    if (/manifest unknown|not found|404 Not Found/i.test(String(error.stderr || ''))) return false;
    throw error;
  }
}

export function imageLabels(inspected) {
  // A single manifest reports its configuration directly; an index is keyed by platform.
  const config = inspected?.config ? inspected : inspected?.['linux/amd64'];
  const labels = config?.config?.Labels;
  return labels && typeof labels === 'object' && !Array.isArray(labels) ? labels : null;
}

function labeledHash(reference) {
  const inspected = JSON.parse(
    run('docker', ['buildx', 'imagetools', 'inspect', reference, '--format', '{{json .Image}}'])
  );
  return imageLabels(inspected)?.['org.schoolorbit.input-hash'] ?? null;
}

// Main side: every check must pass before main reuses a PR build.
export function verifyAdoption({ repo, mainSha, component, hash }) {
  const parents = git('rev-list', '--parents', '-n', '1', mainSha).split(' ');
  if (parents[0] !== mainSha || parents.length !== 3) refuse('not-a-merge');
  const [, previousMain, head] = parents;
  if (!SHA.test(previousMain) || !SHA.test(head)) refuse('not-a-merge');
  try {
    git('merge-base', '--is-ancestor', previousMain, head);
  } catch {
    refuse('branch-not-up-to-date');
  }
  const files = git('diff', '--no-renames', '--name-only', '-z', previousMain, head)
    .split('\0')
    .filter(Boolean);
  if (controlPathChanged(files)) refuse('control-paths');
  const merged = api(`/repos/${repo}/commits/${head}/pulls?per_page=100`).filter(
    (pr) =>
      pr.merged_at &&
      pr.merge_commit_sha === mainSha &&
      pr.head?.sha === head &&
      pr.head?.repo?.full_name === repo &&
      pr.base?.ref === 'main'
  );
  if (merged.length !== 1) refuse('pull-request');
  const build = findBuild(repo, { component, head, hash });
  if (!build) refuse('no-verified-build');
  return { ...build, head, pullRequest: merged[0].number };
}

function report(output, fields) {
  const line = Object.entries(fields)
    .map(([key, value]) => `${key}=${value}`)
    .join('\n');
  if (output) appendFileSync(output, `${line}\n`);
}

function environment() {
  const repo = process.env.GITHUB_REPOSITORY;
  const component = process.env.COMPONENT;
  const hash = process.env.INPUT_HASH;
  const owner = process.env.GITHUB_REPOSITORY_OWNER;
  if (!/^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/.test(repo || '')) throw new Error('Invalid repository');
  if (!prebuildComponents.includes(component)) throw new Error('Unsupported prebuild component');
  if (!HASH.test(hash || '')) throw new Error('Invalid input hash');
  return { repo, component, hash, image: imageRepository(owner, component) };
}

function summary(text) {
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
}

export function adopt() {
  const { repo, component, hash, image } = environment();
  const mainSha = process.env.GITHUB_SHA;
  if (process.env.GITHUB_REF !== 'refs/heads/main' || !SHA.test(mainSha || '')) {
    throw new Error('Adoption runs only on main');
  }
  const target = `${image}:input-${hash}`;
  let result;
  try {
    if (imageExists(target)) refuse('already-prepared');
    result = verifyAdoption({ repo, mainSha, component, hash });
    const source = `${image}@${result.digest}`;
    if (labeledHash(source) !== hash) refuse('image-label');
  } catch (error) {
    if (!(error instanceof Refusal)) throw error;
    report(process.env.GITHUB_OUTPUT, { adopted: 'false', reason: error.reason });
    summary(`PR-built ${component} image not adopted: ${error.reason}; building normally.`);
    console.log(`::notice title=PR image::${component} adopted=false reason=${error.reason}`);
    return { adopted: false, reason: error.reason };
  }
  run('docker', ['buildx', 'imagetools', 'create', '--tag', target, `${image}@${result.digest}`]);
  report(process.env.GITHUB_OUTPUT, {
    adopted: 'true',
    reason: 'verified',
    digest: result.digest,
    source_run: result.runId,
    pull_request: result.pullRequest
  });
  summary(
    `Adopted the ${component} image built by PR #${result.pullRequest} run ${result.runId} attempt ${result.attempt} (${result.digest}).`
  );
  console.log(
    `::notice title=PR image::${component} adopted=true pull_request=${result.pullRequest} run=${result.runId} digest=${result.digest}`
  );
  return { adopted: true, ...result };
}

export function find() {
  const { repo, component, hash } = environment();
  const head = process.env.PR_HEAD;
  if (!SHA.test(head || '')) throw new Error('Invalid PR head');
  const build = findBuild(repo, { component, head, hash, excludeRunId: process.env.GITHUB_RUN_ID });
  report(process.env.GITHUB_OUTPUT, build ? { found: 'true', source_run: build.runId } : { found: 'false' });
  if (build) summary(`This head already has a verified ${component} image from run ${build.runId}; skipping the build.`);
  return build;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const command = process.argv[2];
  if (command === 'adopt') adopt();
  else if (command === 'find') find();
  else {
    console.error('Usage: pipeline-pr-image.mjs adopt|find');
    process.exitCode = 64;
  }
}
