#!/usr/bin/env node
// Provenance owner for PR-prebuilt backend images. See docs/OPERATIONS.md
// ("PR-prebuilt backend image") for the trust boundary this enforces.
//
//   find   (PR run)   report an earlier successful run of this exact PR head that
//                     already published a matching image, so the build can be skipped.
//   adopt  (main run) verify a build of the merged PR head and tag it input-<hash>.
//
// Run artifacts are only pointers to candidate digests. Trust comes from the
// GitHub-signed build provenance (who built it, from which merge candidate) checked
// against main's own Git history, plus the input-hash label. Neither command ever
// fails its job: any miss or error writes adopted=false / found=false with a bounded
// reason and the caller builds normally.
import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { controlPathChanged, prebuildBlocked, prebuildComponents } from './pipeline-policy.mjs';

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

// Every external call is bounded, so a hung API, registry or Sigstore lookup falls back
// to the ordinary build instead of holding the release until the job times out.
const run = (command, args, options = {}) =>
  execFileSync(command, args, {
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: 60_000,
    killSignal: 'SIGKILL',
    ...options
  });
const api = (route) => JSON.parse(run('gh', ['api', route]) || '{}');
const pages = (route) => JSON.parse(run('gh', ['api', '--paginate', '--slurp', route]) || '[]');
const git = (...args) => run('git', args).trim();
const isAncestor = (ancestor, descendant) => {
  try {
    git('merge-base', '--is-ancestor', ancestor, descendant);
    return true;
  } catch {
    return false;
  }
};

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
    writeFileSync(
      archive,
      execFileSync('gh', ['api', `/repos/${repo}/actions/artifacts/${artifact.id}/zip`], {
        maxBuffer: 1024 * 1024,
        timeout: 60_000,
        killSignal: 'SIGKILL'
      })
    );
    try {
      // Isolated mode in an empty directory: the checkout's files (for example a
      // repository-root zipfile.py) can never shadow the standard library here.
      execFileSync(
        'python3',
        [
          '-I',
          '-c',
          'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.namelist()==[sys.argv[3]]; assert z.getinfo(sys.argv[3]).file_size<65536; open(sys.argv[2],"wb").write(z.read(sys.argv[3]))',
          archive,
          output,
          name
        ],
        { cwd: temp, stdio: ['ignore', 'ignore', 'ignore'], timeout: 60_000, killSignal: 'SIGKILL' }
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

// A candidate digest published by a run's own successful build, bound to its latest
// attempt. This is a pointer only; adoption trusts the signed provenance instead.
function publishedBuild(repo, entry, { component, head, hash }) {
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
  if (!valid || manifest.inputHash !== hash) return null;
  return { runId: entry.id, attempt: entry.run_attempt, digest: manifest.digest };
}

export function* publishedBuilds(repo, { component, head, hash, excludeRunId }) {
  for (const entry of headRuns(repo, head, excludeRunId)) {
    const build = publishedBuild(repo, entry, { component, head, hash });
    if (build) yield build;
  }
}

function imageDigest(reference) {
  try {
    const output = run('docker', ['buildx', 'imagetools', 'inspect', reference]);
    return output.match(/^Digest:\s*(sha256:[0-9a-f]{64})\s*$/m)?.[1] ?? 'unknown';
  } catch (error) {
    if (/manifest unknown|not found|404 Not Found/i.test(String(error.stderr || ''))) return null;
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
  try {
    const inspected = JSON.parse(
      run('docker', ['buildx', 'imagetools', 'inspect', reference, '--format', '{{json .Image}}'])
    );
    return imageLabels(inspected)?.['org.schoolorbit.input-hash'] ?? null;
  } catch {
    return null;
  }
}

// The GitHub-signed certificate names the workflow, trigger and the exact merge
// candidate the PR run checked out; a workflow cannot forge these fields.
export function signedCandidates(results, { repo, pullRequest }) {
  if (!Array.isArray(results)) return [];
  return results
    .map((result) => result?.verificationResult?.signature?.certificate)
    .filter(
      (certificate) =>
        certificate?.buildTrigger === 'pull_request' &&
        certificate.sourceRepositoryURI === `https://github.com/${repo}` &&
        certificate.sourceRepositoryRef === `refs/pull/${pullRequest}/merge` &&
        certificate.buildSignerURI === `https://github.com/${repo}/${PIPELINE_PATH}@refs/pull/${pullRequest}/merge` &&
        certificate.runnerEnvironment === 'github-hosted' &&
        SHA.test(certificate.sourceRepositoryDigest || '')
    )
    .map((certificate) => certificate.sourceRepositoryDigest);
}

// Main side, for one candidate digest. The signed merge candidate must merge the
// exact PR head into a commit of main's own history, so the workflow that built it
// is main's orchestration (the head changed no control path).
function provenanceVerified({ repo, image, digest, head, previousMain, pullRequest }) {
  let results;
  try {
    results = JSON.parse(
      run('gh', [
        'attestation',
        'verify',
        `oci://${image}@${digest}`,
        '--repo',
        repo,
        '--signer-workflow',
        `${repo}/${PIPELINE_PATH}`,
        '--source-ref',
        `refs/pull/${pullRequest}/merge`,
        '--deny-self-hosted-runners',
        '--format',
        'json'
      ])
    );
  } catch {
    return false;
  }
  for (const candidate of signedCandidates(results, { repo, pullRequest })) {
    let commit;
    try {
      commit = api(`/repos/${repo}/git/commits/${candidate}`);
    } catch {
      continue;
    }
    const parents = (commit.parents || []).map((parent) => parent.sha);
    if (commit.sha !== candidate || parents.length !== 2 || parents[1] !== head) continue;
    if (!SHA.test(parents[0] || '') || !isAncestor(parents[0], previousMain)) continue;
    return true;
  }
  return false;
}

export function verifyAdoption({ repo, image, mainSha, component, hash }) {
  const parents = git('rev-list', '--parents', '-n', '1', mainSha).split(' ');
  if (parents[0] !== mainSha || parents.length !== 3) refuse('not-a-merge');
  const [, previousMain, head] = parents;
  if (!SHA.test(previousMain) || !SHA.test(head)) refuse('not-a-merge');
  if (!isAncestor(previousMain, head)) refuse('branch-not-up-to-date');
  const files = git('diff', '--no-renames', '--name-only', '-z', previousMain, head)
    .split('\0')
    .filter(Boolean);
  if (controlPathChanged(files)) refuse('control-paths');
  if (files.some(prebuildBlocked)) refuse('blocked-input');
  const merged = api(`/repos/${repo}/commits/${head}/pulls?per_page=100`).filter(
    (pr) =>
      pr.merged_at &&
      pr.merge_commit_sha === mainSha &&
      pr.head?.sha === head &&
      pr.head?.repo?.full_name === repo &&
      pr.base?.ref === 'main'
  );
  if (merged.length !== 1) refuse('pull-request');
  const pullRequest = merged[0].number;
  let published = false;
  for (const build of publishedBuilds(repo, { component, head, hash })) {
    published = true;
    if (labeledHash(`${image}@${build.digest}`) !== hash) continue;
    if (!provenanceVerified({ repo, image, digest: build.digest, head, previousMain, pullRequest })) continue;
    return { ...build, head, pullRequest };
  }
  refuse(published ? 'provenance' : 'no-published-build');
}

function report(fields) {
  if (!process.env.GITHUB_OUTPUT) return;
  const line = Object.entries(fields)
    .map(([key, value]) => `${key}=${value}`)
    .join('\n');
  appendFileSync(process.env.GITHUB_OUTPUT, `${line}\n`);
}

function summary(text) {
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n`);
}

function environment() {
  const repo = process.env.GITHUB_REPOSITORY;
  const component = process.env.COMPONENT;
  const hash = process.env.INPUT_HASH;
  if (!/^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/.test(repo || '')) throw new Error('Invalid repository');
  if (!prebuildComponents.includes(component)) throw new Error('Unsupported prebuild component');
  if (!HASH.test(hash || '')) throw new Error('Invalid input hash');
  return { repo, component, hash, image: imageRepository(process.env.GITHUB_REPOSITORY_OWNER, component) };
}

// A bounded, single-line reason for an unexpected failure; never the raw output.
const errorReason = (error) =>
  `error:${String(error?.message || 'unknown').split('\n')[0].replace(/[^A-Za-z0-9 ._:/-]/g, '').slice(0, 120)}`;

export function adopt() {
  if (process.env.GITHUB_REF !== 'refs/heads/main' || !SHA.test(process.env.GITHUB_SHA || '')) {
    throw new Error('Adoption runs only on main');
  }
  let component = process.env.COMPONENT;
  let result;
  try {
    const context = environment();
    component = context.component;
    const target = `${context.image}:input-${context.hash}`;
    if (imageDigest(target)) refuse('already-prepared');
    result = verifyAdoption({ ...context, mainSha: process.env.GITHUB_SHA });
    const source = `${context.image}@${result.digest}`;
    // A carbon copy keeps the PR digest, which release retention then protects.
    run('docker', ['buildx', 'imagetools', 'create', '--prefer-index=false', '--tag', target, source]);
    const tagged = imageDigest(target);
    if (tagged !== result.digest) {
      // Only a concurrent writer of the tag can cause this; never vouch for its content.
      console.log(`::warning title=PR image::input tag digest ${tagged} differs from ${result.digest}`);
      refuse('tag-mismatch');
    }
  } catch (error) {
    const reason = error instanceof Refusal ? error.reason : errorReason(error);
    report({ adopted: 'false', reason });
    summary(`PR-built ${component} image not adopted: ${reason}; building normally.`);
    console.log(`::notice title=PR image::${component} adopted=false reason=${reason}`);
    return { adopted: false, reason };
  }
  report({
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

// PR side: skipping a rebuild is only an optimization. Main verifies provenance
// independently, so a bad pointer here can only cost a main rebuild, never trust.
export function find() {
  let build = null;
  try {
    const { repo, component, hash, image } = environment();
    const head = process.env.PR_HEAD;
    if (!SHA.test(head || '')) throw new Error('Invalid PR head');
    for (const candidate of publishedBuilds(repo, { component, head, hash, excludeRunId: process.env.GITHUB_RUN_ID })) {
      if (labeledHash(`${image}@${candidate.digest}`) === hash) {
        build = candidate;
        break;
      }
    }
  } catch (error) {
    console.log(`::notice title=PR image::earlier build lookup failed (${errorReason(error)}); building`);
    build = null;
  }
  report(build ? { found: 'true', source_run: build.runId } : { found: 'false' });
  if (build) summary(`This head already has a published image from run ${build.runId}; skipping the build.`);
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
