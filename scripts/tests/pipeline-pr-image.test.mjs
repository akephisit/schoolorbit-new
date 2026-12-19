import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync, existsSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { imageLabels } from '../lib/pipeline-pr-image.mjs';
import { prebuildSelection } from '../lib/pipeline-policy.mjs';

const root = path.resolve(import.meta.dirname, '../..');
const script = path.join(root, 'scripts/lib/pipeline-pr-image.mjs');
const repo = 'team/school';
const hash = 'a'.repeat(64);
const digest = `sha256:${'b'.repeat(64)}`;
const image = 'ghcr.io/team/schoolorbit-backend-school';

// A real Git history: main, a PR branch and the two-parent merge that main releases.
function history(dir, { prFile = 'backend-school/src/main.rs', fastForward = false, behind = false } = {}) {
  const repoDir = path.join(dir, 'repo');
  mkdirSync(repoDir);
  const git = (...args) => execFileSync('git', args, { cwd: repoDir, encoding: 'utf8' }).trim();
  git('init', '-q', '-b', 'main');
  git('config', 'user.email', 'ci@example.invalid');
  git('config', 'user.name', 'CI');
  mkdirSync(path.join(repoDir, 'backend-school/src'), { recursive: true });
  mkdirSync(path.join(repoDir, '.github/workflows'), { recursive: true });
  writeFileSync(path.join(repoDir, 'backend-school/src/main.rs'), 'fn main() {}\n');
  writeFileSync(path.join(repoDir, '.github/workflows/pipeline.yml'), 'name: Pipeline\n');
  git('add', '.');
  git('commit', '-q', '-m', 'base');
  const base = git('rev-parse', 'HEAD');
  git('checkout', '-q', '-b', 'side');
  writeFileSync(path.join(repoDir, '.github/workflows/pipeline.yml'), 'name: Hostile\n');
  git('commit', '-qam', 'side branch with other workflows');
  const side = git('rev-parse', 'HEAD');
  git('checkout', '-q', 'main');
  git('checkout', '-q', '-b', 'feature');
  mkdirSync(path.dirname(path.join(repoDir, prFile)), { recursive: true });
  writeFileSync(path.join(repoDir, prFile), 'changed\n');
  git('add', '.');
  git('commit', '-q', '-m', 'feature');
  const head = git('rev-parse', 'HEAD');
  git('checkout', '-q', 'main');
  if (behind) {
    // main moved on after the PR branched, so the merged head was not up to date.
    writeFileSync(path.join(repoDir, 'backend-school/src/other.rs'), 'later\n');
    git('add', '.');
    git('commit', '-q', '-m', 'later main');
  }
  git('merge', '-q', fastForward ? '--ff-only' : '--no-ff', '-m', 'Merge pull request #7', 'feature');
  return { repoDir, head, base, side, main: git('rev-parse', 'HEAD') };
}

function fixture(t, options = {}) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'pipeline-pr-image-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const bin = path.join(dir, 'bin');
  mkdirSync(bin);
  const { repoDir, head, main, base, side } = history(dir, options);
  const routes = { attestations: {} };
  const zip = (id, body, name = 'backend-school.json') => {
    const file = path.join(dir, `${id}.zip`);
    execFileSync(
      'python3',
      ['-c', 'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1],"w"); z.writestr(sys.argv[2],sys.stdin.read()); z.close()', file, name],
      { input: typeof body === 'string' ? body : JSON.stringify(body) }
    );
    routes[`/repos/${repo}/actions/artifacts/${id}/zip`] = { binary: file };
  };
  writeFileSync(
    path.join(bin, 'gh'),
    `#!/usr/bin/env node
const fs=require('node:fs');
const routes=JSON.parse(fs.readFileSync(process.env.FAKE_ROUTES,'utf8'));
const args=process.argv.slice(2);
fs.appendFileSync(process.env.FAKE_LOG,JSON.stringify(['gh',...args])+'\\n');
if(args[0]==='attestation'){const subject=args[2].split('@')[1];const entry=routes.attestations?.[subject];if(!entry){console.error('no attestations');process.exit(1)}process.stdout.write(JSON.stringify(entry));process.exit(0)}
const route=args.find(a=>a.startsWith('/repos/'));
const response=routes[route];
if(response===undefined){console.error('Unexpected API '+route);process.exit(90)}
if(response.binary)process.stdout.write(fs.readFileSync(response.binary));else process.stdout.write(JSON.stringify(response));
`,
    { mode: 0o755 }
  );
  writeFileSync(
    path.join(bin, 'docker'),
    `#!/usr/bin/env node
const fs=require('node:fs');
const args=process.argv.slice(2);
fs.appendFileSync(process.env.FAKE_LOG,JSON.stringify(['docker',...args])+'\\n');
const state=JSON.parse(fs.readFileSync(process.env.FAKE_DOCKER,'utf8'));
if(args[2]==='inspect'&&args.includes('--format')){if(state.labelError){console.error(state.labelError);process.exit(1)}process.stdout.write(JSON.stringify(state.inspected));process.exit(0)}
if(args[2]==='inspect'){if(state.inspectError){console.error(state.inspectError);process.exit(1)}if(state.exists){process.stdout.write('Name: x\\nDigest: '+(state.taggedDigest||state.exists)+'\\n');process.exit(0)}console.error('ERROR: manifest unknown');process.exit(1)}
if(args[2]==='create'){state.exists=args[args.length-1].split('@')[1];fs.writeFileSync(process.env.FAKE_DOCKER,JSON.stringify(state));process.exit(0)}
process.exit(91);
`,
    { mode: 0o755 }
  );
  const docker = { exists: false, inspected: { config: { Labels: { 'org.schoolorbit.input-hash': hash } } } };
  const env = {
    ...process.env,
    PATH: `${bin}:${process.env.PATH}`,
    FAKE_ROUTES: path.join(dir, 'routes.json'),
    FAKE_DOCKER: path.join(dir, 'docker.json'),
    FAKE_LOG: path.join(dir, 'calls.jsonl'),
    GITHUB_REPOSITORY: repo,
    GITHUB_REPOSITORY_OWNER: 'team',
    GITHUB_REF: 'refs/heads/main',
    GITHUB_SHA: main,
    GITHUB_RUN_ID: '500',
    GITHUB_OUTPUT: path.join(dir, 'outputs'),
    GITHUB_STEP_SUMMARY: path.join(dir, 'summary'),
    COMPONENT: 'backend-school',
    INPUT_HASH: hash
  };
  const exec = (command, extra = {}) => {
    writeFileSync(env.FAKE_ROUTES, JSON.stringify(routes));
    writeFileSync(env.FAKE_DOCKER, JSON.stringify(docker));
    return spawnSync('node', [script, command], { cwd: repoDir, env: { ...env, ...extra }, encoding: 'utf8' });
  };
  const outputs = () =>
    existsSync(env.GITHUB_OUTPUT)
      ? Object.fromEntries(
          readFileSync(env.GITHUB_OUTPUT, 'utf8').trim().split('\n').map((line) => line.split('='))
        )
      : {};
  const calls = () =>
    existsSync(env.FAKE_LOG) ? readFileSync(env.FAKE_LOG, 'utf8').trim().split('\n').map(JSON.parse) : [];
  return { routes, zip, docker, exec, outputs, calls, head, main, base, side, repoDir };
}

function runEntry(id, head, overrides = {}) {
  return {
    id,
    path: '.github/workflows/pipeline.yml',
    event: 'pull_request',
    head_sha: head,
    repository: { full_name: repo },
    head_repository: { full_name: repo },
    status: 'completed',
    conclusion: 'success',
    run_attempt: 1,
    ...overrides
  };
}

// A successful PR run whose own Prebuild job published a matching manifest.
function verifiedRun(f, id, { artifactId = id + 1000, attempt = 1, manifest = {}, jobs, artifact = {}, run = {} } = {}) {
  f.routes[`/repos/${repo}/actions/runs/${id}/attempts/${attempt}/jobs?per_page=100`] = [
    {
      jobs: jobs ?? [
        { name: 'Pipeline gate', conclusion: 'success', run_attempt: attempt, head_sha: f.head },
        { name: 'Prebuild backend-school', conclusion: 'success', run_attempt: attempt, head_sha: f.head }
      ]
    }
  ];
  f.routes[`/repos/${repo}/actions/runs/${id}/artifacts?per_page=100`] = [
    { artifacts: [{ id: artifactId, name: 'pr-image-backend-school', expired: false, workflow_run: { id }, ...artifact }] }
  ];
  f.zip(artifactId, {
    schemaVersion: 1,
    component: 'backend-school',
    inputHash: hash,
    digest,
    prHead: f.head,
    runId: String(id),
    attempt,
    ...manifest
  });
  return runEntry(id, f.head, { run_attempt: attempt, ...run });
}

function mergedPull(f, overrides = {}) {
  f.routes[`/repos/${repo}/commits/${f.head}/pulls?per_page=100`] = [
    {
      number: 7,
      merged_at: '2026-12-18T00:00:00Z',
      merge_commit_sha: f.main,
      head: { sha: f.head, repo: { full_name: repo } },
      base: { ref: 'main' },
      ...overrides
    }
  ];
}

function runsRoute(f, runs) {
  f.routes[
    `/repos/${repo}/actions/workflows/pipeline.yml/runs?event=pull_request&head_sha=${f.head}&per_page=100`
  ] = [{ workflow_runs: runs }];
}

const candidate = 'c'.repeat(40);

// GitHub-signed provenance: PR #7's merge candidate merges the head into main history.
function signed(f, { subject = digest, certificate = {}, parents } = {}) {
  f.routes.attestations[subject] = [
    {
      verificationResult: {
        signature: {
          certificate: {
            buildTrigger: 'pull_request',
            sourceRepositoryURI: `https://github.com/${repo}`,
            sourceRepositoryRef: 'refs/pull/7/merge',
            sourceRepositoryDigest: candidate,
            buildSignerURI: `https://github.com/${repo}/.github/workflows/pipeline.yml@refs/pull/7/merge`,
            runnerEnvironment: 'github-hosted',
            ...certificate
          }
        }
      }
    }
  ];
  f.routes[`/repos/${repo}/git/commits/${candidate}`] = {
    sha: candidate,
    parents: (parents ?? [f.base, f.head]).map((sha) => ({ sha }))
  };
}

function adoptable(t, options) {
  const f = fixture(t, options);
  mergedPull(f);
  runsRoute(f, [verifiedRun(f, 21)]);
  signed(f);
  return f;
}

test('main adopts the merged PR head image only after every provenance check', (t) => {
  const f = adoptable(t);
  const result = f.exec('adopt');
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(f.outputs(), {
    adopted: 'true',
    reason: 'verified',
    digest,
    source_run: '21',
    pull_request: '7'
  });
  const create = f.calls().find((call) => call[0] === 'docker' && call[3] === 'create');
  assert.deepEqual(create.slice(4), ['--prefer-index=false', '--tag', `${image}:input-${hash}`, `${image}@${digest}`]);
  const verify = f.calls().find((call) => call[0] === 'gh' && call[1] === 'attestation');
  assert.deepEqual(verify.slice(3), [
    `oci://${image}@${digest}`,
    '--repo',
    repo,
    '--signer-workflow',
    `${repo}/.github/workflows/pipeline.yml`,
    '--source-ref',
    'refs/pull/7/merge',
    '--deny-self-hosted-runners',
    '--format',
    'json'
  ]);
});

const refusals = [
  ['already-prepared', (f) => (f.docker.exists = true)],
  ['control-paths', null, { prFile: '.github/workflows/pipeline.yml' }],
  ['control-paths', null, { prFile: 'scripts/lib/pipeline-policy.mjs' }],
  ['not-a-merge', null, { fastForward: true }],
  ['branch-not-up-to-date', null, { behind: true }],
  ['blocked-input', null, { prFile: 'backend-school/Dockerfile' }],
  ['blocked-input', null, { prFile: '.node-version' }],
  ['pull-request', (f) => mergedPull(f, { base: { ref: 'release' } })],
  ['pull-request', (f) => mergedPull(f, { merge_commit_sha: 'c'.repeat(40) })],
  ['pull-request', (f) => mergedPull(f, { head: { sha: f.head, repo: { full_name: 'fork/school' } } })],
  ['pull-request', (f) => mergedPull(f, { merged_at: null })],
  ['no-published-build', (f) => runsRoute(f, [])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { run: { conclusion: 'failure' } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { run: { event: 'workflow_dispatch' } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { run: { head_repository: { full_name: 'fork/school' } } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { manifest: { inputHash: 'd'.repeat(64) } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { manifest: { runId: '22' } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { manifest: { attempt: 2 } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { manifest: { prHead: 'e'.repeat(40) } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { manifest: { digest: 'sha256:short' } })])],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { artifact: { expired: true } })])],
  [
    'no-published-build',
    (f) =>
      runsRoute(f, [
        verifiedRun(f, 21, {
          jobs: [
            { name: 'Pipeline gate', conclusion: 'success', run_attempt: 1, head_sha: f.head },
            { name: 'Prebuild backend-school', conclusion: 'success', run_attempt: 1, head_sha: 'e'.repeat(40) }
          ]
        })
      ])
  ],
  [
    'no-published-build',
    (f) =>
      runsRoute(f, [
        verifiedRun(f, 21, {
          jobs: [
            { name: 'Pipeline gate', conclusion: 'success', run_attempt: 1, head_sha: f.head },
            { name: 'Prebuild backend-school', conclusion: 'success', run_attempt: 2, head_sha: f.head }
          ]
        })
      ])
  ],
  ['no-published-build', (f) => runsRoute(f, [verifiedRun(f, 21, { artifact: { workflow_run: { id: 99 } } })])],
  [
    'no-published-build',
    (f) =>
      runsRoute(f, [
        verifiedRun(f, 21, {
          jobs: [
            { name: 'Pipeline gate', conclusion: 'success', run_attempt: 1, head_sha: f.head },
            { name: 'Prebuild backend-school', conclusion: 'failure', run_attempt: 1, head_sha: f.head }
          ]
        })
      ])
  ],
  [
    'no-published-build',
    (f) =>
      runsRoute(f, [
        verifiedRun(f, 21, {
          jobs: [{ name: 'Pipeline gate', conclusion: 'success', run_attempt: 1, head_sha: f.head }]
        })
      ])
  ],
  ['provenance', (f) => (f.docker.inspected = { config: { Labels: { 'org.schoolorbit.input-hash': 'f'.repeat(64) } } })],
  ['provenance', (f) => (f.docker.inspected = { 'linux/arm64': { config: { Labels: {} } } })],
  ['provenance', (f) => (f.docker.labelError = 'ERROR: manifest unknown')],
  ['provenance', (f) => delete f.routes.attestations[digest]],
  ['provenance', (f) => signed(f, { certificate: { sourceRepositoryRef: 'refs/pull/8/merge' } })],
  ['provenance', (f) => signed(f, { certificate: { buildTrigger: 'push' } })],
  ['provenance', (f) => signed(f, { certificate: { runnerEnvironment: 'self-hosted' } })],
  [
    'provenance',
    (f) =>
      signed(f, {
        certificate: {
          buildSignerURI: `https://github.com/${repo}/.github/workflows/other.yml@refs/pull/7/merge`
        }
      })
  ],
  ['provenance', (f) => signed(f, { certificate: { sourceRepositoryURI: 'https://github.com/fork/school' } })],
  // A run of the same head against a hostile base branch: its candidate is not on main.
  ['provenance', (f) => signed(f, { parents: [f.side, f.head] })],
  ['provenance', (f) => signed(f, { parents: [f.base, 'e'.repeat(40)] })],
  ['provenance', (f) => signed(f, { parents: [f.base] })],
  ['provenance', (f) => delete f.routes[`/repos/${repo}/git/commits/${candidate}`]]
];

for (const [reason, mutate, options] of refusals) {
  test(`adoption refuses ${reason} and leaves main to build normally (${refusals.findIndex((entry) => entry[1] === mutate && entry[2] === options)})`, (t) => {
    const f = adoptable(t, options);
    mutate?.(f);
    const result = f.exec('adopt');
    assert.equal(result.status, 0, result.stderr);
    assert.deepEqual(f.outputs(), { adopted: 'false', reason });
    assert.equal(f.calls().some((call) => call[0] === 'docker' && call[3] === 'create'), false);
  });
}

test('repository files cannot shadow the archive reader in find or adopt', (t) => {
  for (const command of ['find', 'adopt']) {
    const f = adoptable(t);
    const marker = path.join(f.repoDir, 'shadowed');
    writeFileSync(path.join(f.repoDir, 'zipfile.py'), `open(${JSON.stringify(marker)}, 'w').write('ran')\nraise SystemExit(0)\n`);
    const extra = command === 'find' ? { GITHUB_REF: 'refs/pull/7/merge', PR_HEAD: f.head, GITHUB_RUN_ID: '999' } : {};
    const result = f.exec(command, extra);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(existsSync(marker), false, `${command} executed repository code`);
    assert.equal(f.outputs()[command === 'find' ? 'found' : 'adopted'], 'true');
  }
});

test('a malformed manifest archive disqualifies only that run', (t) => {
  const f = adoptable(t);
  const bad = verifiedRun(f, 30, { artifactId: 3030 });
  f.zip(3030, 'not json');
  runsRoute(f, [bad, verifiedRun(f, 21)]);
  const result = f.exec('adopt');
  assert.equal(result.status, 0, result.stderr);
  assert.equal(f.outputs().source_run, '21');
});

test('a newer run that reused the head image points adoption at the run that built it', (t) => {
  const f = adoptable(t);
  f.routes[`/repos/${repo}/actions/runs/40/attempts/1/jobs?per_page=100`] = [
    {
      jobs: [
        { name: 'Pipeline gate', conclusion: 'success', run_attempt: 1, head_sha: f.head },
        { name: 'Prebuild backend-school', conclusion: 'success', run_attempt: 1, head_sha: f.head }
      ]
    }
  ];
  f.routes[`/repos/${repo}/actions/runs/40/artifacts?per_page=100`] = [{ artifacts: [] }];
  runsRoute(f, [runEntry(40, f.head), verifiedRun(f, 21)]);
  const result = f.exec('adopt');
  assert.equal(result.status, 0, result.stderr);
  assert.equal(f.outputs().source_run, '21');
});

test('registry and API failures fall back to the ordinary build', (t) => {
  for (const mutate of [
    (f) => (f.docker.inspectError = 'ERROR: unexpected status 500'),
    (f) => delete f.routes[`/repos/${repo}/commits/${f.head}/pulls?per_page=100`]
  ]) {
    const f = adoptable(t);
    mutate(f);
    const result = f.exec('adopt');
    assert.equal(result.status, 0, result.stderr);
    assert.equal(f.outputs().adopted, 'false');
    assert.match(f.outputs().reason, /^error:/);
    assert.equal(f.calls().some((call) => call[0] === 'docker' && call[3] === 'create'), false);
  }
});

test('adoption makes a carbon copy and never vouches for a tag that drifted', (t) => {
  const f = adoptable(t);
  assert.equal(f.exec('adopt').status, 0);
  const create = f.calls().find((call) => call[0] === 'docker' && call[3] === 'create');
  assert.ok(create.includes('--prefer-index=false'));
  const drift = adoptable(t);
  drift.docker.taggedDigest = `sha256:${'9'.repeat(64)}`;
  const result = drift.exec('adopt');
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(drift.outputs(), { adopted: 'false', reason: 'tag-mismatch' });
  assert.match(result.stdout, /::warning title=PR image::input tag digest/);
});

test('adoption never runs outside main', (t) => {
  const f = adoptable(t);
  const result = f.exec('adopt', { GITHUB_REF: 'refs/pull/7/merge' });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Adoption runs only on main/);
});

test('a PR run reuses an earlier verified build of its exact head and never its own run', (t) => {
  const f = fixture(t);
  runsRoute(f, [verifiedRun(f, 500), verifiedRun(f, 21)]);
  const result = f.exec('find', { GITHUB_REF: 'refs/pull/7/merge', PR_HEAD: f.head });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(f.outputs(), { found: 'true', source_run: '21' });
});

test('a PR lookup failure only means building again', (t) => {
  const f = fixture(t);
  const result = f.exec('find', { GITHUB_REF: 'refs/pull/7/merge', PR_HEAD: f.head });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(f.outputs(), { found: 'false' });
});

test('a PR run builds when no earlier run of its head published a matching image', (t) => {
  const f = fixture(t);
  runsRoute(f, [verifiedRun(f, 21, { manifest: { inputHash: 'd'.repeat(64) } })]);
  const result = f.exec('find', { GITHUB_REF: 'refs/pull/7/merge', PR_HEAD: f.head });
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(f.outputs(), { found: 'false' });
});

test('image labels are read from a manifest or the amd64 entry of an index', () => {
  const labels = { 'org.schoolorbit.input-hash': hash };
  assert.deepEqual(imageLabels({ config: { Labels: labels } }), labels);
  assert.deepEqual(imageLabels({ 'linux/amd64': { config: { Labels: labels } } }), labels);
  assert.equal(imageLabels({ 'linux/arm64': { config: { Labels: labels } } }), null);
  assert.equal(imageLabels(null), null);
});

test('only backend-school runtime changes without control paths are prebuilt', () => {
  assert.deepEqual(prebuildSelection(['backend-school/src/main.rs']), ['backend-school']);
  assert.deepEqual(prebuildSelection(['backend-school/src/main.rs', '.github/workflows/pipeline.yml']), []);
  assert.deepEqual(prebuildSelection(['backend-school/src/main.rs', 'scripts/lib/pipeline-policy.mjs']), []);
  assert.deepEqual(prebuildSelection(['frontend-school/src/app.html']), []);
  assert.deepEqual(prebuildSelection(['backend-admin/src/main.rs']), []);
  assert.deepEqual(prebuildSelection(['docs/OPERATIONS.md']), []);
  assert.deepEqual(prebuildSelection(['backend-school/src/main.rs', 'backend-school/Dockerfile']), []);
  assert.deepEqual(prebuildSelection(['backend-school/src/main.rs', '.node-version']), []);
});
