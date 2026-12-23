import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  mkdtempSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync,
  rmSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import {
  classify,
  components,
  git,
  inputHash,
  makePlan,
  suites,
} from "../lib/pipeline-policy.mjs";
import { trustedRun, validateState } from "../lib/pipeline-state.mjs";

test("UI, service, docs, tests and control changes have separate verification/deployment scopes", () => {
  assert.deepEqual(
    classify(["frontend-school/src/routes/+page.svelte"]).verify,
    ["documentation", "frontend-school"],
  );
  assert.deepEqual(
    classify([
      "backend-school/crates/school-navigation-http/src/handlers/admin.rs",
    ]).deploy,
    ["backend-school"],
  );
  assert.deepEqual(classify(["backend-admin/src/main.rs"]).deploy, [
    "backend-admin",
  ]);
  assert.ok(
    classify([
      "backend-school/crates/school-auth-context/src/origin.rs",
    ]).verify.includes("frontend-school"),
  );
  assert.deepEqual(
    classify(["backend-school/crates/school-auth-context/src/origin.rs"]).deploy,
    ["backend-school"],
  );
  assert.deepEqual(classify(["frontend-admin/tests/login.test.ts"]).deploy, []);
  assert.deepEqual(classify(["README.md"]).deploy, []);
  assert.ok(
    classify(["scripts/test_backend_admin.sh"]).verify.includes(
      "backend-admin",
    ),
  );
  assert.ok(
    classify(["scripts/test_school_database_suite.sh"]).verify.includes(
      "backend-school",
    ),
  );
  assert.deepEqual(classify([".github/workflows/pipeline.yml"]).deploy, []);
  assert.deepEqual(classify([".github/workflows/pipeline.yml"]).verify, suites);
  assert.deepEqual(classify(["contracts/openapi/school-api.json"]).deploy, [
    "backend-school",
    "frontend-school",
  ]);
  assert.deepEqual(classify(["backend-school/src/api_contract.rs"]).deploy, [
    "backend-school",
    "frontend-school",
  ]);
  assert.deepEqual(classify(["new-unmapped-owner/input.json"]).verify, suites);
  assert.throws(() => classify(["../outside"]), /Invalid/);
});

test("the exact Node toolchain pin selects its frontend artifacts and Node verification consumers explicitly", () => {
  const selected = classify([".node-version"]);
  assert.deepEqual(selected.verify, [
    "documentation",
    "deployment",
    "contracts",
    "frontend-admin",
    "frontend-school",
  ]);
  assert.deepEqual(selected.deploy, ["frontend-admin", "frontend-school"]);
  assert.deepEqual(selected.unknown, []);
});

test("the exact Rust toolchain pin selects only backend artifacts and its verification consumers explicitly", () => {
  const selected = classify(["rust-toolchain.toml"]);
  assert.deepEqual(selected.verify, [
    "documentation",
    "deployment",
    "contracts",
    "backend-admin",
    "backend-school",
  ]);
  assert.deepEqual(selected.deploy, ["backend-admin", "backend-school"]);
  assert.deepEqual(selected.unknown, []);
});

test("Rust permission selections verify their consumers and deploy only with changed generated Rust", () => {
  const input = "scripts/permission-code-consumers.json";
  assert.deepEqual(classify([input]), {
    verify: ["documentation", "contracts", "backend-school"],
    deploy: [],
    unknown: [],
  });
  assert.deepEqual(
    classify([
      input,
      "backend-school/crates/school-attendance/src/permission_codes_generated.rs",
    ]).deploy,
    ["backend-school"],
  );
});

function fixture(t) {
  const root = mkdtempSync(path.join(os.tmpdir(), "pipeline-policy-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  execFileSync("git", ["init", "-q", root]);
  execFileSync("git", ["-C", root, "config", "user.name", "Fixture"]);
  execFileSync("git", [
    "-C",
    root,
    "config",
    "user.email",
    "fixture@example.invalid",
  ]);
  for (const part of components) {
    mkdirSync(path.join(root, part));
    writeFileSync(path.join(root, part, "input.txt"), part);
  }
  const commit = () => {
    git(root, "add", ".");
    git(root, "commit", "-qm", "Fixture input");
    return git(root, "rev-parse", "HEAD");
  };
  const base = commit();
  const state = {
    components: Object.fromEntries(
      components.map((part) => [
        part,
        { sha: base, inputHash: inputHash(root, base, part) },
      ]),
    ),
  };
  return { root, base, state, commit };
}

test("School contract generators select verification and retain accepted artifact hashes", (t) => {
  const verify = [
    "documentation",
    "contracts",
    "backend-school",
    "frontend-school",
  ];
  const f = fixture(t);
  const hashes = Object.fromEntries(
    components.map((part) => [part, f.state.components[part].inputHash]),
  );
  const scripts = path.join(f.root, "scripts");
  mkdirSync(scripts);
  let base = f.base;
  for (const name of ["generate-api-contracts", "generate-permissions"]) {
    assert.deepEqual(classify([`scripts/tests/${name}.test.mjs`]), {
      verify,
      deploy: [],
      unknown: [],
    });
    writeFileSync(path.join(scripts, `${name}.mjs`), "// generator edit");
    const head = f.commit();
    const plan = makePlan({ ...f, base, head });
    assert.deepEqual(plan.verify, verify, name);
    assert.deepEqual(plan.build, [], name);
    assert.deepEqual(plan.deploy, [], name);
    assert.deepEqual(plan.hashes, hashes, name);
    assert.deepEqual(plan.unknown, [], name);
    base = head;
  }
});

test("School permission Rust registry and generator changes deploy only the backend", (t) => {
  const f = fixture(t);
  const registry = "backend-school/crates/school-permissions/src";
  const verify = [
    "documentation",
    "contracts",
    "backend-school",
    "frontend-school",
  ];
  const registryFiles = [`${registry}/registry.rs`, `${registry}/registry_generated.rs`];
  for (const file of registryFiles) {
    assert.deepEqual(classify([file]), {
      verify,
      deploy: ["backend-school"],
      unknown: [],
    });
  }
  for (const file of [...registryFiles, "scripts/generate-permissions.mjs"]) {
    const target = path.join(f.root, file);
    mkdirSync(path.dirname(target), { recursive: true });
    writeFileSync(target, "// changed permission tooling");
  }
  const plan = makePlan({ ...f, head: f.commit() });
  assert.deepEqual(plan.verify, verify);
  assert.deepEqual(plan.build, ["backend-school"]);
  assert.deepEqual(plan.deploy, ["backend-school"]);
  assert.equal(
    plan.hashes["frontend-school"],
    f.state.components["frontend-school"].inputHash,
  );
  assert.deepEqual(plan.reasons["frontend-school"], []);
  assert.deepEqual(plan.reasons["backend-school"], [
    "unaccepted-runtime-paths",
    "changed-artifact-inputs",
  ]);
});

test("generated School frontend contracts stay queued across a later generator edit", (t) => {
  for (const [output, generator] of [
    [
      "frontend-school/src/lib/permissions/registry.generated.ts",
      "scripts/generate-permissions.mjs",
    ],
    [
      "frontend-school/src/lib/api/generated/school-api.ts",
      "scripts/generate-api-contracts.mjs",
    ],
  ]) {
    const f = fixture(t);
    for (const file of [output, generator]) {
      mkdirSync(path.dirname(path.join(f.root, file)), { recursive: true });
    }
    writeFileSync(path.join(f.root, output), "// changed generated contract");
    const queued = f.commit();
    assert.deepEqual(
      makePlan({ ...f, head: queued }).deploy,
      ["frontend-school"],
      output,
    );
    writeFileSync(path.join(f.root, generator), "// generator edit");
    const head = f.commit();
    const plan = makePlan({ ...f, base: queued, head });
    assert.deepEqual(plan.build, ["frontend-school"], output);
    assert.deepEqual(plan.deploy, ["frontend-school"], output);
    assert.deepEqual(plan.reasons["frontend-school"], [
      "unaccepted-runtime-paths",
      "changed-artifact-inputs",
    ]);
    f.state.components["frontend-school"] = {
      sha: queued,
      inputHash: inputHash(f.root, queued, "frontend-school"),
    };
    assert.deepEqual(makePlan({ ...f, base: queued, head }).deploy, [], output);
  }
});

test("canonical Node pin content invalidates only frontend artifacts, including caches from before the pin", (t) => {
  const f = fixture(t);
  const pin = path.join(f.root, ".node-version");
  writeFileSync(pin, "24.22.0\n");
  let previous = f.base;
  for (const version of ["24.22.0", "24.23.0"]) {
    writeFileSync(pin, `${version}\n`);
    const head = f.commit();
    for (const part of components) {
      assert.equal(
        inputHash(f.root, head, part) !== inputHash(f.root, previous, part),
        part.startsWith("frontend-"),
        part,
      );
    }
    assert.deepEqual(makePlan({ ...f, head }).build, [
      "frontend-admin",
      "frontend-school",
    ]);
    previous = head;
  }
});

test("committed Rust pin content invalidates only backend artifacts and ignores the working tree toolchain", (t) => {
  const f = fixture(t);
  const pin = path.join(f.root, "rust-toolchain.toml");
  let previous = f.base;
  for (const version of ["1.100.0", "1.101.0"]) {
    writeFileSync(pin, `[toolchain]\nchannel = "${version}"\n`);
    const head = f.commit();
    const committedHashes = Object.fromEntries(
      components.map((part) => [part, inputHash(f.root, head, part)]),
    );
    // Planning an exact revision must never read another checkout's local pin.
    writeFileSync(pin, '[toolchain]\nchannel = "nightly"\n');
    for (const part of components) {
      assert.equal(inputHash(f.root, head, part), committedHashes[part], part);
      assert.equal(
        inputHash(f.root, head, part) !== inputHash(f.root, previous, part),
        part.startsWith("backend-"),
        part,
      );
    }
    const plan = makePlan({ ...f, head });
    assert.deepEqual(plan.build, ["backend-admin", "backend-school"]);
    assert.deepEqual(plan.unknown, []);
    for (const part of components) {
      f.state.components[part] = {
        sha: head,
        inputHash: inputHash(f.root, head, part),
      };
    }
    assert.deepEqual(makePlan({ ...f, base: head, head }).build, []);
    previous = head;
  }
});

test("deployment tooling changes reconcile both frontend owners while retaining existing compiled artifacts", (t) => {
  for (const file of [
    "scripts/deployment_tooling.mjs",
    ".github/actions/setup-deployment-tooling/action.yml",
  ]) {
    const f = fixture(t);
    mkdirSync(path.dirname(path.join(f.root, file)), { recursive: true });
    writeFileSync(path.join(f.root, file), "// changed deployment tooling");
    const head = f.commit();
    const plan = makePlan({ ...f, head });
    assert.deepEqual(plan.deploy, ["frontend-admin", "frontend-school"]);
    assert.deepEqual(plan.verify, [
      "documentation",
      "deployment",
      "frontend-admin",
      "frontend-school",
    ]);
    for (const component of components)
      assert.equal(
        inputHash(f.root, head, component),
        inputHash(f.root, f.base, component),
      );
    f.state.components["frontend-admin"] = {
      sha: head,
      inputHash: inputHash(f.root, head, "frontend-admin"),
    };
    assert.deepEqual(makePlan({ ...f, head }).deploy, ["frontend-school"]);
  }
});

test("accepted per-component baselines retain queued changes across merges and retries", (t) => {
  const f = fixture(t);
  writeFileSync(
    path.join(f.root, "frontend-school/input.txt"),
    "first frontend edit",
  );
  const first = f.commit();
  let plan = makePlan({ ...f, head: first });
  assert.deepEqual(plan.deploy, ["frontend-school"]);
  assert.deepEqual(plan.reasons["frontend-school"], [
    "unaccepted-runtime-paths",
    "changed-artifact-inputs",
  ]);
  assert.deepEqual(plan.reasons["backend-school"], []);
  assert.ok(!plan.verify.includes("backend-school"));
  writeFileSync(
    path.join(f.root, "backend-admin/input.txt"),
    "next backend edit",
  );
  const second = f.commit();
  plan = makePlan({ ...f, base: first, head: second });
  assert.deepEqual(plan.deploy, ["backend-admin", "frontend-school"]);
  f.state.components["frontend-school"] = {
    sha: first,
    inputHash: inputHash(f.root, first, "frontend-school"),
  };
  plan = makePlan({ ...f, base: first, head: second });
  assert.deepEqual(plan.deploy, ["backend-admin"]);
  assert.deepEqual(
    makePlan({ ...f, head: second, scope: "frontend-admin" }).deploy,
    ["backend-admin", "frontend-admin"],
  );
});

test("reporting and orchestration retain artifact hashes; real build recipes invalidate only their owners", (t) => {
  for (const [file, owners] of [
    [".github/workflows/prepare.yml", []],
    ["scripts/lib/pipeline-build-cache.mjs", []],
    [".github/workflows/pipeline.yml", []],
    [".github/workflows/backend-build-benchmark.yml", []],
    [".github/workflows/backend-http-boundary-experiment.yml", []],
    ["scripts/backend_benchmark_source.sh", []],
    ["scripts/validate_backend_benchmark_source.py", []],
    ["scripts/benchmark_backend_build.sh", []],
    ["scripts/benchmark_http_boundaries.sh", []],
    ["scripts/pipeline.mjs", []],
    [
      ".github/actions/build-backend-image/action.yml",
      ["backend-admin", "backend-school"],
    ],
    [
      ".github/actions/build-frontend-bundle/action.yml",
      ["frontend-admin", "frontend-school"],
    ],
  ]) {
    const f = fixture(t);
    mkdirSync(path.dirname(path.join(f.root, file)), { recursive: true });
    writeFileSync(path.join(f.root, file), "changed recipe or report");
    const head = f.commit();
    const plan = makePlan({ ...f, head });
    assert.deepEqual(plan.deploy, owners, file);
    for (const part of components) {
      assert.equal(
        inputHash(f.root, head, part) !== f.state.components[part].inputHash,
        owners.includes(part),
        `${file}: ${part}`,
      );
    }
  }
});

test("component release changes keep pending siblings and never invalidate their compiled artifacts", (t) => {
  for (const [file, owners] of [
    [".github/workflows/deploy-backend-admin.yml", ["backend-admin"]],
    [".github/workflows/deploy-frontend-admin.yml", ["frontend-admin"]],
    ["scripts/lib/pipeline-admin-worker.mjs", ["frontend-admin"]],
    [
      ".github/workflows/deploy-school-release.yml",
      ["backend-school", "frontend-school"],
    ],
    [
      "scripts/lib/pipeline-remote/school-deploy-backend.sh",
      ["backend-school"],
    ],
    [
      "scripts/lib/pipeline-remote/school-storage-rollout.sh",
      ["backend-school"],
    ],
    [
      "scripts/lib/pipeline-remote/storage-namespace-input.sh",
      ["backend-school"],
    ],
    [
      "scripts/lib/pipeline-remote/school-verify-release.sh",
      ["backend-school", "frontend-school"],
    ],
    ["scripts/lib/pipeline-remote/admin-deploy.sh", ["backend-admin"]],
  ]) {
    const f = fixture(t);
    mkdirSync(path.dirname(path.join(f.root, file)), { recursive: true });
    writeFileSync(path.join(f.root, file), "changed deployment");
    const head = f.commit();
    const plan = makePlan({ ...f, head });
    assert.deepEqual(plan.deploy, owners, file);
    assert.deepEqual(
      plan.verify,
      suites,
      "control changes retain broad local verification",
    );
    for (const part of components)
      assert.equal(
        inputHash(f.root, head, part),
        f.state.components[part].inputHash,
      );
    f.state.components[owners[0]].sha = head;
    assert.deepEqual(
      makePlan({ ...f, head }).deploy,
      owners.slice(1),
      "only acceptance clears queued runtime work",
    );
  }
  assert.deepEqual(
    classify(["scripts/lib/pipeline-remote/maintenance.sh"]).deploy,
    components,
  );
  assert.deepEqual(
    classify([".github/workflows/release.yml"]).deploy,
    components,
  );
});

test("Worker bundling recipe changes rebuild both frontend artifacts without invalidating backend images", (t) => {
  const f = fixture(t);
  mkdirSync(path.join(f.root, "scripts"));
  writeFileSync(
    path.join(f.root, "scripts/prepare_frontend_worker.mjs"),
    "// changed bundling recipe",
  );
  const head = f.commit();
  for (const component of components) {
    const changed =
      inputHash(f.root, head, component) !==
      inputHash(f.root, f.base, component);
    assert.equal(changed, component.startsWith("frontend-"), component);
  }
  const plan = makePlan({ ...f, head });
  assert.deepEqual(plan.deploy, ["frontend-admin", "frontend-school"]);
  assert.deepEqual(plan.verify, [
    "documentation",
    "deployment",
    "frontend-admin",
    "frontend-school",
  ]);
});

test("an older unrelated component baseline cannot recompile an already accepted backend for a frontend edit", (t) => {
  const f = fixture(t);
  writeFileSync(
    path.join(f.root, "backend-school/input.txt"),
    "accepted backend change",
  );
  const backend = f.commit();
  f.state.components["backend-school"] = {
    sha: backend,
    inputHash: inputHash(f.root, backend, "backend-school"),
  };
  writeFileSync(
    path.join(f.root, "frontend-admin/input.txt"),
    "next frontend edit",
  );
  const head = f.commit();
  const plan = makePlan({ ...f, base: backend, head });
  assert.deepEqual(plan.deploy, ["frontend-admin"]);
  assert.deepEqual(plan.verify, ["documentation", "frontend-admin"]);
});

test("cold or divergent state reconciles every affected component; tests do not invalidate runtime artifacts", (t) => {
  const f = fixture(t);
  assert.deepEqual(
    makePlan({ ...f, head: f.base, state: null }).deploy,
    components,
  );
  mkdirSync(path.join(f.root, "backend-school/tests"));
  writeFileSync(
    path.join(f.root, "backend-school/tests/check.rs"),
    "// fixture",
  );
  const head = f.commit();
  assert.equal(
    inputHash(f.root, head, "backend-school"),
    inputHash(f.root, f.base, "backend-school"),
  );
  assert.deepEqual(makePlan({ ...f, head }).deploy, []);
  const accepted = {
    components: Object.fromEntries(
      components.map((part) => [
        part,
        { sha: head, inputHash: inputHash(f.root, head, part) },
      ]),
    ),
  };
  const manual = makePlan({
    ...f,
    base: head,
    head,
    state: accepted,
    scope: "frontend-admin",
  });
  assert.deepEqual(manual.deploy, ["frontend-admin"]);
  assert.deepEqual(manual.verify, ["documentation", "frontend-admin"]);
  assert.notEqual(
    inputHash(f.root, head, "frontend-school", {
      backend: "https://different.invalid",
    }),
    inputHash(f.root, head, "frontend-school"),
  );
  assert.throws(
    () => makePlan({ ...f, head, scope: "unsafe" }),
    /Invalid requested scope/,
  );
});

test("accepted artifact provenance rejects forks, other workflows, failed runs and corrupt baselines", () => {
  const run = {
    id: 42,
    repository: { full_name: "team/school" },
    head_repository: { full_name: "team/school" },
    head_branch: "main",
    event: "push",
    path: ".github/workflows/pipeline.yml",
    conclusion: "success",
    head_sha: "a".repeat(40),
  };
  assert.ok(trustedRun(run, "team/school", "pipeline.yml"));
  for (const changed of [
    { event: "pull_request" },
    { conclusion: "failure" },
    { path: ".github/workflows/operations.yml" },
    { head_repository: { full_name: "outside/school" } },
    { head_branch: "feature" },
  ])
    assert.ok(
      !trustedRun({ ...run, ...changed }, "team/school", "pipeline.yml"),
    );
  const state = {
    schemaVersion: 2,
    runId: "42",
    sha: run.head_sha,
    components: Object.fromEntries(
      components.map((part) => [
        part,
        {
          sha: run.head_sha,
          inputHash: "b".repeat(64),
          digest: "sha256:" + "c".repeat(64),
          artifactRunId: 42,
          bundleDigest: "c".repeat(64),
          versionId: "12345678-abcd-1234-abcd-123456789abc",
          workers: { sandbox: "12345678-abcd-1234-abcd-123456789abc" },
        },
      ]),
    ),
  };
  assert.equal(validateState(state, run), state);
  assert.throws(
    () => validateState({ ...state, runId: "43" }, run),
    /Invalid accepted/,
  );
  state.components["backend-school"].digest = "latest";
  assert.throws(() => validateState(state, run), /OCI digest/);
});

test("backend-school integration test tree selects verification without deploying or changing artifacts", (t) => {
  for (const file of [
    "backend-school/src/integration_tests.rs",
    "backend-school/src/integration_tests/attendance/services/db_tests.rs",
  ]) {
    const selected = classify([file]);
    assert.deepEqual(selected.deploy, [], file);
    assert.ok(selected.verify.includes("backend-school"), file);
    assert.ok(selected.verify.includes("contracts"), file);
  }
  // Only the exact tree is test-only; similarly named runtime modules still deploy.
  for (const file of [
    "backend-school/src/integration_tests_support.rs",
    "backend-school/src/services/cleaner.rs",
    "backend-school/crates/school-attendance/src/integration_tests/mod.rs",
  ]) {
    assert.deepEqual(classify([file]).deploy, ["backend-school"], file);
  }

  const f = fixture(t);
  const tree = path.join(f.root, "backend-school", "src", "integration_tests");
  mkdirSync(tree, { recursive: true });
  writeFileSync(path.join(f.root, "backend-school", "src", "integration_tests.rs"), "mod a;\n");
  writeFileSync(path.join(tree, "a.rs"), "#[test]\nfn a() {}\n");
  const head = f.commit();
  for (const part of components) {
    assert.equal(inputHash(f.root, head, part), f.state.components[part].inputHash, part);
  }
  const plan = makePlan({ ...f, head });
  assert.deepEqual(plan.deploy, []);
  assert.deepEqual(plan.build, []);
  assert.ok(plan.verify.includes("backend-school"));
});

test("backend-school compiles its integration test tree only under cfg(test)", () => {
  // The pipeline treats backend-school/src/integration_tests as test-only. Keep that true:
  // one cfg(test) declaration and no path/include from any other source or manifest.
  const school = path.join(import.meta.dirname, "..", "..", "backend-school");
  const outside = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      const relative = path.relative(school, full).split(path.sep).join("/");
      if (entry.isDirectory()) {
        if (["target", "tests"].includes(relative) || relative === "src/integration_tests") continue;
        walk(full);
      } else if (/\.(?:rs|toml)$/.test(entry.name) && relative !== "src/integration_tests.rs") {
        outside.push([relative, readFileSync(full, "utf8")]);
      }
    }
  };
  walk(school);
  assert.ok(outside.some(([file]) => file === "src/main.rs"));
  const declarations = outside.filter(([, text]) => /\bmod\s+integration_tests\b/.test(text));
  assert.deepEqual(declarations.map(([file]) => file), ["src/main.rs"]);
  assert.match(declarations[0][1], /#\[cfg\(test\)\]\s*\nmod integration_tests;/);
  for (const [file, text] of outside) {
    assert.doesNotMatch(
      text,
      /(?:#\[path\s*=|include(?:_str|_bytes)?!\s*\(|path\s*=)[^\n]*integration_tests/,
      file,
    );
  }
});
