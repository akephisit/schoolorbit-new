import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { access, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { promisify } from 'node:util';
import test from 'node:test';
import { parse as parseYaml } from 'yaml';
import { expandCompositeSteps, readWorkflowSource } from '../helpers/workflow-source.mjs';
import { releaseBundleFiles } from '../../../scripts/lib/pipeline-release-bundle.mjs';

const execFileAsync = promisify(execFile);
const repoRoot = path.resolve(import.meta.dirname, '../../..');
const readRepo = (file) => readWorkflowSource(repoRoot, file);
const rustToolchain = await readFile(path.join(repoRoot, 'rust-toolchain.toml'), 'utf8');
const rustVersion = rustToolchain.match(/^channel\s*=\s*"(\d+\.\d+\.\d+)"\s*$/m)?.[1];
assert.ok(rustVersion, 'the repository must pin an exact stable Rust toolchain');
const releaseId = '0123456789abcdef0123456789abcdef01234567';
const loadComposeConfig = async (file, extraArguments = []) => {
	const { stdout } = await execFileAsync(
		'docker',
		['compose', ...extraArguments, '-f', file, 'config'],
		{ cwd: repoRoot }
	);
	return parseYaml(stdout);
};

test('workflow command strings stay within the GitHub Actions 21000 character limit', async () => {
	const directory = path.join(repoRoot, '.github/workflows');
	for (const file of (await readdir(directory)).filter((name) => /\.ya?ml$/.test(name))) {
		const workflow = parseYaml(await readFile(path.join(directory, file), 'utf8'));
		for (const [jobName, job] of Object.entries(workflow.jobs ?? {})) {
			for (const step of job.steps ?? []) {
				for (const command of [step.run, step.with?.script]) {
					if (typeof command !== 'string') continue;
					assert.ok(
						command.length <= 21000,
						`${file}:${jobName}:${step.name ?? step.id} command is ${command.length} characters; extract a tracked helper`
					);
				}
			}
		}
	}
});

test('Node and Rust workflow jobs select the supported toolchains', async () => {
	const workflowDirectory = path.join(repoRoot, '.github/workflows');
	const workflowFiles = (await readdir(workflowDirectory)).filter((file) => /\.ya?ml$/.test(file));
	const nodeVersion = (await readFile(path.join(repoRoot, '.node-version'), 'utf8')).trim();
	assert.equal(nodeVersion, '24.22.0');
	const nodeCommand = /\b(?:node|npm|npx)\b/;
	const rustCommand = /^\s*(?:cargo|rustc|rustup)\s/m;

	for (const file of workflowFiles) {
		const workflow = parseYaml(await readFile(path.join(workflowDirectory, file), 'utf8'));
		for (const [jobName, job] of Object.entries(workflow.jobs ?? {})) {
			const steps = await expandCompositeSteps(repoRoot, Array.isArray(job.steps) ? job.steps : []);
			const nodeSetupIndexes = [];
			const rustSetupIndexes = [];

			for (const [stepIndex, step] of steps.entries()) {
				if (typeof step.uses === 'string' && step.uses.startsWith('actions/setup-node@')) {
					nodeSetupIndexes.push(stepIndex);
					assert.equal(step.uses, 'actions/setup-node@v6', `${file}:${jobName} setup-node action`);
					assert.equal(
						step.with?.['node-version-file'],
						'.node-version',
						`${file}:${jobName} canonical Node version file`
					);
					assert.equal(step.with?.['node-version'], undefined, 'no competing floating version');
				}
				if (typeof step.uses === 'string' && step.uses.startsWith('dtolnay/rust-toolchain@')) {
					rustSetupIndexes.push(stepIndex);
					assert.equal(
						step.uses,
						`dtolnay/rust-toolchain@${rustVersion}`,
						`${file}:${jobName} Rust version`
					);
				}
			}

			const firstNodeCommand = steps.findIndex(
				(step) => typeof step.run === 'string' && nodeCommand.test(step.run)
			);
			if (firstNodeCommand >= 0) {
				assert.ok(
					nodeSetupIndexes.some((stepIndex) => stepIndex < firstNodeCommand),
					`${file}:${jobName} must set up Node 24 before executing Node commands`
				);
			}

			const firstRustCommand = steps.findIndex(
				(step) => typeof step.run === 'string' && rustCommand.test(step.run)
			);
			if (firstRustCommand >= 0) {
				assert.ok(
					rustSetupIndexes.some((stepIndex) => stepIndex < firstRustCommand),
					`${file}:${jobName} must set up Rust ${rustVersion} before executing Rust commands`
				);
			}
		}
	}

	for (const packageFile of ['frontend-admin/package.json', 'frontend-school/package.json']) {
		const packageJson = JSON.parse(await readRepo(packageFile));
		assert.equal(packageJson.engines?.node, '>=24.0.0 <25', `${packageFile} Node engine`);
	}
});

test('single School process receives bounded directory and Calendar/Auth admission settings', async () => {
	const settings = [
		['TENANT_DIRECTORY_MAX_IN_FLIGHT', '4'],
		['TENANT_DIRECTORY_ADMISSION_TIMEOUT_MS', '1000'],
		['TENANT_BACKGROUND_MAX_TURNS', '2']
	];
	for (const file of ['compose.local.yml', 'podman-compose.yml']) {
		const compose = await readRepo(file);
		const start = compose.indexOf('  backend-school:');
		const school = compose.slice(start, compose.indexOf('  clamd:', start));
		for (const [name, fallback] of settings) {
			assert.ok(
				school.includes(`${name}`) && school.includes(`$${'{'}${name}:-${fallback}}`),
				`${file} forwards ${name}`
			);
		}
	}
	for (const file of ['.env.example', 'backend-school/.env.example']) {
		const example = await readRepo(file);
		for (const [name, fallback] of settings)
			assert.ok(example.includes(`${name}=${fallback}`), `${file} documents ${name}`);
	}
});

test('production compose never supplies a fallback value for a secret', async () => {
	// A fallback is public text: an unset production secret must stay empty so the service
	// fails closed instead of accepting a value anyone can read in the repository.
	const compose = await readRepo('podman-compose.yml');
	const fallbacks = [
		...compose.matchAll(
			/^\s*([A-Z0-9_]*(?:SECRET|KEY|TOKEN|PASSWORD)[A-Z0-9_]*):\s*\$\{\1:?-([^}]*)\}/gm
		)
	]
		.filter(([, , fallback]) => fallback !== '')
		.map(([, name]) => name);
	assert.deepEqual(fallbacks, []);
	assert.match(compose, /^\s*DEPLOY_KEY:\s*\$\{DEPLOY_KEY\}\s*$/m);
	const config = await readRepo('scripts/lib/schoolorbit-installer/config.sh');
	const vps = await readRepo('scripts/lib/schoolorbit-installer/vps.sh');
	assert.match(config, /SO_REQUIRED_SECRETS[\s\S]*DEPLOY_KEY/);
	assert.match(vps, /_dotenv_line DEPLOY_KEY/);

	// Route sync runs inside maintenance, so the backend release refuses an unusable key first.
	const deploy = await readRepo('scripts/lib/pipeline-remote/school-deploy-backend.sh');
	const keyCheck = deploy.indexOf('deploy_key="$(runtime_env_value DEPLOY_KEY)"');
	assert.ok(keyCheck > 0, 'backend release validates DEPLOY_KEY');
	assert.ok(keyCheck < deploy.indexOf('\nif ! enter_maintenance ||'));
	assert.ok(keyCheck < deploy.indexOf('\nenter_maintenance\n'));
	const guard = deploy.slice(keyCheck, deploy.indexOf('\nfi\n', keyCheck));
	assert.match(guard, /\$\{#deploy_key\}" -lt 16/);
	assert.match(guard, /change\.\?me\|replace\.\?me\|placeholder\|test-only/);
	assert.doesNotMatch(guard, /echo[^\n]*\$deploy_key/);
	for (const file of [
		'compose.local.yml',
		'.env.example',
		'backend-school/.env.example',
		'frontend-school/.env.example'
	]) {
		assert.doesNotMatch(await readRepo(file), /DEPLOY_KEY[=:][^\n]*change-me/, file);
	}
});

test('school session runtime is independent of Admin opaque sessions', async () => {
	for (const file of ['compose.local.yml', 'podman-compose.yml']) {
		const compose = await readRepo(file);
		const adminStart = compose.indexOf('  backend-admin:');
		const schoolStart = compose.indexOf('  backend-school:');
		const schoolEnd = compose.indexOf('  clamd:', schoolStart);
		assert.ok(adminStart >= 0 && schoolStart > adminStart && schoolEnd > schoolStart);

		const admin = compose.slice(adminStart, schoolStart);
		const school = compose.slice(schoolStart, schoolEnd);
		assert.doesNotMatch(admin, /JWT_SECRET/);
		assert.match(admin, /RESEND_API_KEY/);
		assert.doesNotMatch(school, /JWT_SECRET/);
		assert.doesNotMatch(school, /JWT_SECRET[^\n]*\$\{JWT_SECRET/);
		assert.match(school, /SESSION_HMAC_KEY[^\n]*\$\{SESSION_HMAC_KEY/);
		assert.match(school, /BASE_DOMAIN[^\n]*\$\{BASE_DOMAIN/);
		assert.match(school, /TRUSTED_PROXY_CIDRS/);
		assert.match(school, /SCHOOL_ALLOWED_DEV_ORIGINS/);
		if (file === 'podman-compose.yml') {
			assert.match(school, /SCHOOL_ALLOWED_DEV_ORIGINS:\s*\$\{SCHOOL_ALLOWED_DEV_ORIGINS\}/);
			assert.doesNotMatch(school, /SCHOOL_ALLOWED_DEV_ORIGINS[^\n]*\$\{[^\n]*:-\}/);
		}
	}

	const config = await readRepo('scripts/lib/schoolorbit-installer/config.sh');
	const vps = await readRepo('scripts/lib/schoolorbit-installer/vps.sh');
	assert.match(config, /SO_REQUIRED_SECRETS[\s\S]*SESSION_HMAC_KEY/);
	assert.doesNotMatch(config, /SCHOOL_ROLLBACK_JWT_SECRET/);
	assert.match(vps, /_dotenv_line SESSION_HMAC_KEY/);
	assert.doesNotMatch(vps, /SCHOOL_ROLLBACK_JWT_SECRET/);
});

test('backend-school deployment validates session runtime before compose activation', async () => {
	const workflow = await readRepo('.github/workflows/deploy-school-release.yml');
	const validatorStart = workflow.indexOf('            runtime_env_value() {');
	const exportDefinition = workflow.indexOf('            export_school_compose_env() {');
	const composeActivation = workflow.indexOf(
		'            install -m 0644 "$runtime_source" "${runtime_compose}.next"'
	);

	assert.ok(validatorStart >= 0, 'runtime environment decoder must exist');
	assert.ok(
		composeActivation > validatorStart,
		'session runtime validation must run before the canonical Compose file is activated'
	);
	const guard = workflow.slice(validatorStart, composeActivation);
	for (const name of [
		'SESSION_HMAC_KEY',
		'BASE_DOMAIN',
		'TRUSTED_PROXY_CIDRS',
		'SCHOOL_ALLOWED_DEV_ORIGINS'
	]) {
		assert.match(guard, new RegExp(`runtime_env_value ${name}`));
	}
	assert.match(guard, /\$\{#session_hmac_key\}[^\n]*-lt 32/);
	assert.doesNotMatch(guard, /admin_jwt_secret/);
	assert.doesNotMatch(guard, /school_rollback_jwt_secret/);
	assert.match(guard, /runtime_base_domain[^\n]*base_domain/);
	assert.doesNotMatch(guard, /echo[^\n]*(?:session_hmac_key|admin_jwt_secret)/);

	assert.ok(exportDefinition > validatorStart, 'the decoded runtime bridge must be defined');
	const exportDefinitionEnd = workflow.indexOf('            }', exportDefinition);
	const exportBridge = workflow.slice(exportDefinition, exportDefinitionEnd);
	for (const name of [
		'SESSION_HMAC_KEY',
		'BASE_DOMAIN',
		'TRUSTED_PROXY_CIDRS',
		'SCHOOL_ALLOWED_DEV_ORIGINS'
	]) {
		assert.match(exportBridge, new RegExp(`export ${name}=`));
	}

	const firstExport = workflow.indexOf(
		'            export_school_compose_env\n',
		exportDefinitionEnd
	);
	const composeDryRun = workflow.indexOf('            podman-compose -f', firstExport);
	const firstUnset = workflow.indexOf('            unset_school_compose_env\n', composeDryRun);
	const backendCompose = workflow.indexOf('            compose_up_quiet --no-deps backend-school');
	const secondExport = workflow.lastIndexOf(
		'            export_school_compose_env\n',
		backendCompose
	);
	const secondUnset = workflow.indexOf('            unset_school_compose_env\n', backendCompose);
	assert.ok(
		firstExport > exportDefinitionEnd && composeDryRun > firstExport && firstUnset > composeDryRun,
		'the canonical dry run must use and then clear decoded school runtime values'
	);
	assert.ok(
		secondExport > firstUnset && backendCompose > secondExport && secondUnset > backendCompose,
		'the backend replacement must use and then clear decoded school runtime values'
	);
});

test('the resolved production topology has one owner and private backend ports', async () => {
	const topology = await loadComposeConfig('podman-compose.yml', [
		'--env-file',
		'scripts/tests/installer/fixtures/runtime.env'
	]);

	for (const standalone of [
		'docker-compose.yml',
		'backend-admin/docker-compose.yml',
		'backend-school/docker-compose.yml'
	]) {
		await assert.rejects(access(path.join(repoRoot, standalone)));
	}
	assert.deepEqual(Object.keys(topology.services).sort(), [
		'backend-admin',
		'backend-school',
		'clamd',
		'nginx'
	]);
	assert.equal(topology.networks['schoolorbit-net'].name, 'schoolorbit-web');
	assert.equal(
		topology.networks['file-platform-internal'].name,
		'schoolorbit-file-platform-internal'
	);
	assert.equal(topology.networks['clamav-egress'].name, 'schoolorbit-clamav-egress');
	assert.equal(topology.volumes.clamav_signatures.name, 'schoolorbit-clamav-signatures');
	assert.equal(topology.services.nginx.depends_on, undefined);
	assert.equal(topology.services['backend-school'].depends_on, undefined);
	for (const [service, target] of [
		['backend-admin', 8080],
		['backend-school', 8081]
	]) {
		assert.deepEqual(
			topology.services[service].ports.map((port) => ({
				host: port.host_ip,
				target: port.target,
				published: String(port.published)
			})),
			[{ host: '127.0.0.1', target, published: String(target) }]
		);
	}
});

test('local and production clamd allow 3 GiB for concurrent signature reloads', async () => {
	for (const [file, extraArguments] of [
		['compose.local.yml', ['--env-file', 'scripts/tests/installer/fixtures/runtime.env']],
		['podman-compose.yml', ['--env-file', 'scripts/tests/installer/fixtures/runtime.env']]
	]) {
		const topology = await loadComposeConfig(file, extraArguments);

		assert.equal(
			topology.services.clamd.mem_limit,
			String(3 * 1024 ** 3),
			`${file} must preserve enough memory for concurrent ClamAV database reloads`
		);
	}
});

test('backend-school deployment reuses only an exact ClamAV runtime and verifies health', async () => {
	const workflow = await readRepo('.github/workflows/deploy-school-release.yml');
	const scannerStart = workflow.indexOf(
		'# The scanner gets an isolated container network and no published port.'
	);
	const scannerEnd = workflow.indexOf('\n            jq_image=', scannerStart);

	assert.ok(scannerStart >= 0 && scannerEnd > scannerStart);
	const scannerDeployment = workflow.slice(scannerStart, scannerEnd);
	assert.ok(
		releaseBundleFiles(repoRoot).includes('scripts/clamd_runtime_matches.sh'),
		'the trusted release bundle must carry the ClamAV runtime matcher'
	);
	const release = parseYaml(
		await readFile(path.join(repoRoot, '.github/workflows/deploy-school-release.yml'), 'utf8')
	);
	const deploy = release.jobs['deploy-backend'].steps.find(
		(step) => step.name === 'Deploy to Server via SSH'
	);
	assert.equal(
		deploy.with.script,
		'bash "/opt/stack/deployment/release-bundles/$RELEASE_SHA/$RELEASE_BUNDLE_SHA256/scripts/lib/pipeline-remote/school-deploy-backend.sh"'
	);
	assert.equal(deploy.env.RELEASE_BUNDLE_SHA256, '${{ inputs.release_bundle_digest }}');
	assert.ok(deploy.with.envs.split(',').includes('RELEASE_BUNDLE_SHA256'));
	const implementation = await readRepo('scripts/lib/pipeline-remote/school-deploy-backend.sh');
	assert.match(implementation, /^deployment_root=\$schoolorbit_code_root$/m);
	assert.match(workflow, /clamd_matcher="\$deployment_root\/scripts\/clamd_runtime_matches\.sh"/);
	const orderedMarkers = [
		'clamd_image=docker.io/clamav/clamav-debian:1.5.3',
		'podman pull "$clamd_image"',
		'if clamd_match_output="$("$clamd_matcher" "$clamd_image" schoolorbit-clamd)"; then',
		`printf '%s\\n' "$clamd_match_output"`,
		`printf 'clamd_action=recreated reason=%s\\n' "$clamd_reason"`,
		'if podman container exists schoolorbit-clamd; then',
		'podman stop schoolorbit-clamd',
		'podman rm schoolorbit-clamd',
		'compose_up_quiet clamd',
		'expected_clamd_memory_bytes=$((3 * 1024 * 1024 * 1024))',
		`clamd_memory_bytes="$(podman inspect --format '{{.HostConfig.Memory}}' schoolorbit-clamd)"`,
		'if [ "$clamd_memory_bytes" != "$expected_clamd_memory_bytes" ]; then',
		'scanner_ready=false'
	];
	let previousIndex = -1;
	for (const marker of orderedMarkers) {
		const markerIndex = scannerDeployment.indexOf(marker);
		assert.ok(markerIndex > previousIndex, `${marker} must appear in deployment order`);
		previousIndex = markerIndex;
	}
	assert.match(scannerDeployment, /else[\s\S]*podman stop schoolorbit-clamd[\s\S]*fi/);
	assert.doesNotMatch(scannerDeployment, /podman volume (?:rm|prune)/);
});

test('scanner creation passes PID limit to older Compose without affecting other services', async () => {
	const workflow = await readRepo('.github/workflows/deploy-school-release.yml');
	const helper = workflow.slice(
		workflow.indexOf('            compose_up_quiet() {'),
		workflow.indexOf('            validate_backend_network() {')
	);
	const compose = await readRepo('podman-compose.yml');
	const limit = compose.slice(compose.indexOf('  clamd:')).match(/pids_limit: (\d+)/)[1];
	const { stdout } = await execFileAsync(
		'bash',
		[
			'-c',
			`
set -eu
exec 3>&1
runtime_compose=/fixture/compose.yml
podman-compose() { printf '%s\\n' "$*" >&3; }
${helper}
compose_up_quiet clamd
compose_up_quiet --no-deps backend-school
compose_up_quiet nginx
`,
			'benchmark'
		],
		{ shell: false }
	);
	assert.deepEqual(stdout.trim().split('\n'), [
		`--podman-run-args=--pids-limit=${limit} -f /fixture/compose.yml up -d --no-deps clamd`,
		'-f /fixture/compose.yml up -d --no-deps backend-school',
		'-f /fixture/compose.yml up -d nginx'
	]);
	assert.match(workflow, /if \[ "\$clamd_pids_limit" != 256 \]; then\s+echo [^\n]+\s+exit 1/);
});

test('backend-school drains verified old writers and completes headless gates before isolated startup', async () => {
	const workflow = await readRepo('.github/workflows/deploy-school-release.yml');
	const rollout = await readRepo('scripts/lib/pipeline-remote/school-storage-rollout.sh');
	const cutover = workflow.indexOf('school-storage-rollout.sh" cutover');
	const start = workflow.indexOf('compose_up_quiet --no-deps backend-school', cutover);
	assert.ok(cutover > workflow.indexOf('Activate School API maintenance'));
	assert.ok(start > cutover);
	assert.ok(rollout.indexOf('podman stop "$backend"') < rollout.indexOf('podman rm "$backend"'));
	assert.ok(rollout.indexOf('old_writer_still_running') < rollout.indexOf('podman rm "$backend"'));
	assert.ok(
		rollout.indexOf('podman rm "$backend"') < rollout.indexOf('schoolorbit-web migrate-tenants')
	);
	assert.ok(
		rollout.indexOf('schoolorbit-web migrate-tenants') <
			rollout.indexOf('schoolorbit-web storage-namespace check-admin')
	);
	assert.match(rollout, /old_writer_still_exists/);
	assert.doesNotMatch(
		workflow,
		/podman rm --force schoolorbit-backend-school|podman update .*schoolorbit-backend-school/
	);
	assert.doesNotMatch(workflow, /^\s*compose_up_quiet backend-school\s*$/m);
	assert.doesNotMatch(rollout, /podman start|podman-compose.*up/);
});

test('headless migration failure reports safe aggregate diagnostics without private routing or process stderr', async () => {
	const rollout = await readRepo('scripts/lib/pipeline-remote/school-storage-rollout.sh');
	assert.match(rollout, /report_aggregate "\$output"/);
	assert.match(rollout, /with_entries\(select\(\.key/);
	assert.match(rollout, /type == "number"/);
	assert.match(rollout, /storage_binding_database_failed/);
	assert.match(rollout, /storage_binding_active_claim/);
	assert.match(rollout, /headless_command_failed/);
	assert.doesNotMatch(rollout, /cat "\$scratch\/command-error"|cat "\$output"/);
	assert.match(rollout, /R2_ACCOUNT_ID=/);
	assert.match(rollout, /R2_PUBLIC_BUCKET_NAME=/);
	assert.match(rollout, /R2_PRIVATE_BUCKET_NAME=/);
	assert.doesNotMatch(rollout, /\{\{json \.Config\}\}/);
});

test('School deployment remains in maintenance until exact current157 and retained owner cutovers pass', async () => {
	const deployment = await readRepo('.github/workflows/deploy-school-release.yml');
	const compatibility = await readRepo('scripts/test_postgres_compatibility.sh');
	const migrationHandler = await readRepo('backend-school/src/system/handlers/migration.rs');
	const cutoverAudit = await readRepo(
		'backend-school/crates/school-academic-results/src/services/cutover.rs'
	);
	const smoke = await readRepo('scripts/smoke_test.sh');

	assert.match(
		compatibility,
		/cargo test integration_tests::academic::core::schema_tests::migration_060/
	);
	assert.match(compatibility, /TEST_DATABASE_URL/);
	assert.match(migrationHandler, /gradebook_results_cutover/);
	assert.match(migrationHandler, /gradebookResultsCutover/);
	assert.match(cutoverAudit, /GRADEBOOK_RESULTS_REQUIRED_TABLES_PRESENT/);
	assert.match(cutoverAudit, /GRADEBOOK_RESULTS_PERMISSION_DEFINITIONS_PRESENT/);

	const verification = deployment
		.slice(
			deployment.indexOf('migration_status_started='),
			deployment.indexOf('unset internal_api_secret')
		)
		.replace(/\\(?=")/g, '');
	assert.match(verification, /\.gradebookResultsCutover\.migrationVersion == 60/);
	assert.match(verification, /\.gradebookResultsCutover\.status == "cutoverCompleted"/);
	assert.match(verification, /\.gradebookResultsCutover\.passed == true/);
	assert.match(verification, /all\(\.gradebookResultsCutover\.checks\[\]; \.passed == true\)/);
	assert.match(migrationHandler, /currentOperationsCutover/);
	assert.match(verification, /\.currentOperationsCutover\.migrationVersion == 157/);
	assert.match(verification, /\.currentOperationsCutover\.status == "cutoverCompleted"/);
	assert.match(verification, /\.currentOperationsCutover\.passed == true/);
	assert.match(
		verification,
		/\.currentOperationsCutover\.checks \| type == "array" and length == 8/
	);
	assert.match(
		verification,
		/all\(\.currentOperationsCutover\.checks\[\]; \.passed == true and \.mismatchCount == 0\)/
	);
	assert.deepEqual(
		[...verification.matchAll(/"(CURRENT_[A-Z_]+)"/g)].map((match) => match[1]),
		[
			'CURRENT_CATALOG_PINS_PRESERVED',
			'CURRENT_DELIVERY_GRAPH_RECONCILED',
			'CURRENT_FACTS_PRESERVED',
			'CURRENT_LEGACY_SCHEMA_REMOVED',
			'CURRENT_SCOPE_GUARDS_ENABLED',
			'CURRENT_SUPERVISION_PRESERVED',
			'CURRENT_TEACHERS_RECONCILED',
			'CURRENT_TIMETABLE_IDS_RECONCILED'
		]
	);
	assert.doesNotMatch(
		verification,
		/deliveryTimetableCutover|assessmentCurrentCutover|migrationVersion == (?:88|151)/
	);

	assert.match(verification, /maintenance remains enabled/);

	for (const endpoint of [
		'/api/academic/gradebook/subjects?academicYearId=',
		'/api/academic/learner-evaluations/subjects?academicYearId=',
		'/api/academic/results/readiness?academicYearId='
	]) {
		assert.ok(smoke.includes(endpoint), `authenticated smoke must probe ${endpoint}`);
	}
});

test('academic smoke reads nullable current timetables and bounds HTTP and native WS to the exact context', async () => {
	const smoke = await readRepo('scripts/smoke_test.sh'),
		openapi = JSON.parse(await readRepo('contracts/openapi/school-api.json'));
	const year = '00000000-0000-0000-0000-000000000001',
		term = '00000000-0000-0000-0000-000000000002',
		other = '00000000-0000-0000-0000-000000000003',
		id = '00000000-0000-0000-0000-000000000004';
	const current = {
		id,
		academicYearId: year,
		academicTermId: term,
		bellScheduleId: '00000000-0000-0000-0000-000000000005',
		rowVersion: 1,
		createdAt: '2026-05-01T00:00:00Z',
		updatedAt: '2026-05-01T00:00:00Z'
	};
	const directory = await mkdtemp(path.join(os.tmpdir(), 'schoolorbit-current-smoke-'));
	try {
		await writeFile(
			path.join(directory, 'context.json'),
			JSON.stringify({
				success: true,
				data: {
					defaultAcademicYearId: year,
					defaultAcademicTermId: term,
					years: [{ isVisible: true, id: year, year: 2569, name: '2569', status: 'active' }],
					terms: [term, other].map((id, index) => ({
						isVisible: true,
						id,
						academicYearId: year,
						sequence: index + 1,
						code: String(index + 1),
						name: `Term ${index + 1}`,
						termType: 'regular',
						includedInYearResult: true,
						blocksYearClosure: true,
						status: index ? 'planning' : 'active'
					}))
				}
			})
		);
		await writeFile(
			path.join(directory, 'current.json'),
			JSON.stringify({ success: true, data: current })
		);
		await writeFile(
			path.join(directory, 'workspace.json'),
			JSON.stringify({
				success: true,
				data: { timetable: current, deliveryRowVersion: 1, totalBlockCount: 0 }
			})
		);
		const start = smoke.indexOf('run_academic_context_smoke() {'),
			end = smoke.indexOf('# Academic Core maintenance read-only smoke end', start);
		assert.ok(start >= 0 && end > start);
		const program = `
 tmp_dir=$1
 timetable_websocket_smoke(){ printf 'WS\\t%s\\t%s\\t%s\\t%s\\n' "$2" "$3" "$4" "$5" >>"$tmp_dir/requests"; }
 academic_context_get(){
  printf 'GET\\t%s\\t%s\\n' "$1" "$3" >>"$tmp_dir/requests"
  case "$1" in
   context) cp "$tmp_dir/context.json" "$tmp_dir/academic-$1.body" ;;
   timetable-1) cp "$tmp_dir/current.json" "$tmp_dir/academic-$1.body" ;;
   timetable-2) printf '%s' '{"success":true,"data":null}' >"$tmp_dir/academic-$1.body" ;;
   timetable-workspace-1) cp "$tmp_dir/workspace.json" "$tmp_dir/academic-$1.body" ;;
  esac
 }
 pass(){ :; }
 fail(){ printf '%s\\n' "$1" >&2; exit 1; }
 ${smoke.slice(start, end)}
 run_academic_context_smoke
 `;
		const { stdout } = await execFileAsync('bash', [
			'-euc',
			program,
			'current-smoke-test',
			directory
		]);
		const requests = (await readFile(path.join(directory, 'requests'), 'utf8'))
			.trim()
			.split('\n')
			.map((line) => line.split('\t'));
		const gets = requests.filter(([kind, key]) => kind === 'GET' && /^timetable-\d+$/.test(key));
		assert.equal(gets.length, 2);
		for (const [index, [, key, href]] of gets.entries()) {
			const url = new URL(href, 'https://school.test');
			assert.equal(url.pathname, '/api/academic/timetable');
			assert.deepEqual(Object.fromEntries(url.searchParams), {
				academicTermId: index ? other : term
			});
			assert.equal(key, `timetable-${index + 1}`);
		}
		const workspace = requests.filter(
			([kind, key]) => kind === 'GET' && key.startsWith('timetable-workspace-')
		);
		assert.equal(workspace.length, 1);
		const url = new URL(workspace[0][2], 'https://school.test');
		assert.equal(url.pathname, '/api/academic/timetable-blocks/workspace');
		assert.deepEqual(Object.fromEntries(url.searchParams), {
			academicYearId: year,
			academicTermId: term,
			timetableId: id
		});
		for (const field of openapi.paths[url.pathname].get.parameters.filter(
			(parameter) => parameter.in === 'query' && parameter.required
		))
			assert.ok(url.searchParams.has(field.name));
		const sockets = requests.filter(([kind]) => kind === 'WS');
		assert.deepEqual(sockets, [
			['WS', year, term, '', ''],
			['WS', year, term, id, path.join(directory, 'academic-timetable-workspace-1.body')],
			['WS', year, other, '', '']
		]);
		assert.ok(
			requests.findIndex(([kind, , selected]) => kind === 'WS' && selected === term) <
				requests.findIndex(([kind, key]) => kind === 'GET' && key === 'timetable-1')
		);
		assert.match(
			stdout,
			/SKIP academic current timetable context 2: no current timetable; current-room protocol unrun\./
		);
		assert.doesNotMatch(
			program,
			/timetable-versions|timetableVersionId|deliveryVersionId|\/publish|\/clone/
		);
		for (const invalid of [
			[current],
			{ ...current, academicTermId: other },
			{ ...current, rowVersion: 0 },
			{ ...current, id: 'not-a-uuid' }
		]) {
			await writeFile(path.join(directory, 'requests'), '');
			await writeFile(
				path.join(directory, 'current.json'),
				JSON.stringify({ success: true, data: invalid })
			);
			await assert.rejects(
				execFileAsync('bash', ['-euc', program, 'invalid-current-smoke', directory]),
				(error) => error.code === 1 && error.stderr.includes('expected an exact singleton or null')
			);
			assert.doesNotMatch(
				await readFile(path.join(directory, 'requests'), 'utf8'),
				/timetable-workspace-/,
				'invalid evidence cannot authorize a current-room read'
			);
		}
	} finally {
		await rm(directory, { recursive: true, force: true });
	}
});

test('backend-school deployment validates the admin network alias before maintenance activation', async () => {
	const workflow = await readRepo('.github/workflows/deploy-school-release.yml');
	const adminNetworkValidation = workflow.indexOf(
		'            validate_backend_network schoolorbit-backend-admin backend-admin'
	);
	const maintenanceActivation = workflow.indexOf(
		'            cp "$maintenance_proxy_source" "$proxy_target"'
	);

	assert.ok(
		adminNetworkValidation >= 0,
		'the admin container alias must be validated before Nginx reloads'
	);
	assert.ok(
		maintenanceActivation > adminNetworkValidation,
		'the admin network alias must be validated before the maintenance proxy is activated'
	);
});

test('backend aliases exist before startup and validation cannot rewire live connections', async () => {
	const compose = parseYaml(await readRepo('podman-compose.yml'));
	for (const service of ['backend-admin', 'backend-school']) {
		const aliases = compose.services[service].networks['schoolorbit-net'].aliases;
		assert.ok(aliases.includes(service));
		assert.ok(aliases.includes(`schoolorbit-${service}`));
	}
	const helper = await readRepo(
		'scripts/lib/schoolorbit-installer/remote/ensure_container_network.sh'
	);
	assert.doesNotMatch(helper, /podman\s+network\s+(?:connect|disconnect)/);
	assert.doesNotMatch(helper, /podman\s+(?:restart|stop|start|rm)\b/);
});

test('backend workflows use the read-only shared network alias gate', async () => {
	for (const workflowPath of [
		'.github/workflows/deploy-backend-admin.yml',
		'.github/workflows/deploy-school-release.yml'
	]) {
		const workflow = await readRepo(workflowPath);
		const uploadedHelper = workflow.indexOf(
			'scripts/lib/schoolorbit-installer/remote/ensure_container_network.sh'
		);
		const sourcedHelper = workflow.indexOf('. "$network_helper_source"');
		const firstValidation = workflow.indexOf('validate_backend_network ');

		assert.ok(uploadedHelper >= 0, `${workflowPath} must upload the shared network helper`);
		assert.ok(sourcedHelper > uploadedHelper, `${workflowPath} must source the uploaded helper`);
		assert.ok(
			firstValidation > sourcedHelper,
			`${workflowPath} must load the helper before using it`
		);
		assert.doesNotMatch(
			workflow,
			/podman network disconnect -f schoolorbit-web "\$container"[^\n]*\|\| true/
		);
	}
});

test('the proxy renderer substitutes only a validated base domain', async (t) => {
	const temporary = await mkdtemp(path.join(os.tmpdir(), 'schoolorbit-nginx-'));
	t.after(() => rm(temporary, { recursive: true, force: true }));
	const output = path.join(temporary, 'school.conf');

	await execFileAsync(path.join(repoRoot, 'scripts/render_nginx_config.sh'), [
		path.join(repoRoot, 'nginx-configs/school-api.conf.template'),
		output,
		'example.test',
		releaseId,
		'ready'
	]);

	const rendered = await readFile(output, 'utf8');
	assert.match(rendered, /server_name school-api\.example\.test;/);
	assert.match(rendered, /\(\[\\w-\]\+\\\.\)\?example\\\.test/);
	assert.match(rendered, /ssl_certificate \/etc\/nginx\/ssl\/schoolorbit-origin\.pem;/);
	assert.match(rendered, /ssl_certificate_key \/etc\/nginx\/ssl\/schoolorbit-origin\.key;/);
	assert.doesNotMatch(rendered, /\$\{BASE_DOMAIN(?:_REGEX)?\}/);
	assert.doesNotMatch(rendered, /schoolorbit\.app/);
});

test('school proxy status stays reachable and identifies the coordinated release', async (t) => {
	const temporary = await mkdtemp(path.join(os.tmpdir(), 'schoolorbit-release-status-'));
	t.after(() => rm(temporary, { recursive: true, force: true }));

	for (const [template, status] of [
		['nginx-configs/school-api.conf.template', 'ready'],
		['nginx-configs/school-api.maintenance.conf.template', 'maintenance']
	]) {
		const output = path.join(temporary, `${status}.conf`);
		await execFileAsync(path.join(repoRoot, 'scripts/render_nginx_config.sh'), [
			path.join(repoRoot, template),
			output,
			'example.test',
			releaseId,
			status,
			'0'.repeat(64)
		]);
		const rendered = await readFile(output, 'utf8');
		assert.match(rendered, /location = \/deployment-status/);
		assert.match(rendered, /return 200/);
		assert.match(rendered, /Cache-Control[^\n]*no-store/);
		assert.match(rendered, new RegExp(`"status":"${status}"`));
		assert.match(rendered, new RegExp(`"releaseId":"${releaseId}"`));
		assert.match(rendered, /"retryAfterSeconds":10/);
		assert.doesNotMatch(rendered, /\$\{(?:RELEASE_ID|DEPLOYMENT_STATUS)\}/);
	}

	const maintenance = await readFile(path.join(temporary, 'maintenance.conf'), 'utf8');
	assert.match(maintenance, /if \(\$request_method = OPTIONS\)[\s\S]*return 204/);
	assert.match(maintenance, /return 503 '\{"success":false,"error":"maintenance"/);
	assert.match(maintenance, /Retry-After "10"/);
});

test('school proxy renderer rejects a missing or invalid release contract', async (t) => {
	const temporary = await mkdtemp(path.join(os.tmpdir(), 'schoolorbit-release-invalid-'));
	t.after(() => rm(temporary, { recursive: true, force: true }));
	const output = path.join(temporary, 'school.conf');
	await writeFile(output, 'known-good\n');

	for (const args of [
		['example.test'],
		['example.test', 'main', 'ready'],
		['example.test', releaseId, 'deploying']
	]) {
		await assert.rejects(
			execFileAsync(path.join(repoRoot, 'scripts/render_nginx_config.sh'), [
				path.join(repoRoot, 'nginx-configs/school-api.conf.template'),
				output,
				...args
			]),
			(error) => error.code === 64
		);
		assert.equal(await readFile(output, 'utf8'), 'known-good\n');
	}
});

test('the proxy renderer rejects an invalid domain without replacing its output', async (t) => {
	const temporary = await mkdtemp(path.join(os.tmpdir(), 'schoolorbit-nginx-invalid-'));
	t.after(() => rm(temporary, { recursive: true, force: true }));
	const output = path.join(temporary, 'school.conf');
	await writeFile(output, 'known-good\n');

	await assert.rejects(
		execFileAsync(path.join(repoRoot, 'scripts/render_nginx_config.sh'), [
			path.join(repoRoot, 'nginx-configs/school-api.conf.template'),
			output,
			'Example Test'
		]),
		(error) => error.code === 64 && error.stderr === 'Invalid base domain\n'
	);
	assert.equal(await readFile(output, 'utf8'), 'known-good\n');
});

test('school proxy permits and exposes the memory-only CSRF header', async () => {
	for (const file of [
		'nginx-configs/school-api.conf.template',
		'nginx-configs/school-api.maintenance.conf.template'
	]) {
		const source = await readRepo(file);
		const allowHeaderLines = source
			.split('\n')
			.filter((line) => line.includes('Access-Control-Allow-Headers'));
		assert.ok(allowHeaderLines.length > 0, `${file} must define allowed CORS headers`);
		for (const line of allowHeaderLines) assert.match(line, /X-CSRF-Token/);
		assert.match(source, /Access-Control-Expose-Headers[^\n]*X-CSRF-Token/);
	}
});

test('backend workflows deploy the canonical target and verify the selected origin', async () => {
	for (const file of [
		'.github/workflows/deploy-backend-admin.yml',
		'.github/workflows/deploy-school-release.yml'
	]) {
		const workflow = await readRepo(file);
		assert.match(workflow, /podman-compose\.yml/);
		assert.match(workflow, /scripts\/render_nginx_config\.sh/);
		assert.doesNotMatch(workflow, /install_origin_root|--cacert|--insecure/);
		assert.match(await readRepo('.github/workflows/pipeline.yml'), /deployment_id/);
		assert.match(await readRepo('scripts/release_preflight.mjs'), /RUNTIME_DEPLOY_ENABLED/);
		assert.match(workflow, /--resolve/);
		assert.match(workflow, /\/opt\/stack\/deployment/);
		assert.match(workflow, /podman-compose -f "\$\{runtime_compose\}\.next" --dry-run up -d/);
		assert.match(
			workflow,
			/legacy_proxy_target=\/opt\/stack\/nginx\/conf\.d\/(?:admin|school)-api\.\$\{base_domain\}\.conf/
		);
		assert.match(workflow, /proxy_previous_target="\$proxy_target"/);
		assert.match(workflow, /rm -f "\$proxy_previous_target"/);
		assert.match(workflow, /compose_up_quiet\(\)/);
		assert.match(workflow, /podman-compose -f "\$runtime_compose" up -d "\$@" >\/dev\/null 2>&1/);
		assert.match(workflow, /validate_backend_network\(\)/);
		assert.match(workflow, /validate_nginx_config_with_retry\(\)/);
		assert.ok(
			(workflow.match(/validate_nginx_config_with_retry/g) ?? []).length >= 3,
			`${file} must retry Nginx validation during activation and recovery`
		);
		assert.match(
			workflow,
			/schoolorbit_validate_container_network_aliases \\\n\s+schoolorbit-web "\$container" "\$service_alias" "\$container" schoolorbit-nginx/
		);
		assert.match(workflow, /podman rm schoolorbit-nginx >\/dev\/null 2>&1 \|\| true/);
		assert.match(workflow, /timeout 180 bash/);
		assert.match(workflow, /grep -lF "server_name/);
		const parent = await readRepo('.github/workflows/pipeline.yml');
		assert.match(parent, /group: schoolorbit-production/);
		const definition = parseYaml(workflow);
		const remoteSteps = Object.values(definition.jobs).flatMap((job) =>
			(job.steps ?? []).filter((step) => /^appleboy\/(?:scp|ssh)-action@/.test(step.uses ?? ''))
		);
		assert.ok(remoteSteps.length > 0);
		for (const step of remoteSteps) {
			assert.equal(step.with.port, '${{ secrets.SERVER_PORT }}');
		}
		assert.doesNotMatch(workflow, /backend-(?:admin|school)\/docker-compose\.yml/);
		assert.doesNotMatch(workflow, /file-platform-runtime/);
		assert.doesNotMatch(workflow, /"\$\{runtime_compose\}\.next" config/);
		assert.doesNotMatch(workflow, /curl[^\n]*https:\/\/(?:admin-api|school-api)\.schoolorbit\.app/);
	}
});

test('backend image workflows pass the selected cache policy to the hashed build recipe', async () => {
	const d = parseYaml(await readRepo('.github/workflows/prepare.yml'));
	const steps = d.jobs.prepare.steps;
	const caller = steps.find((x) => x.name === 'Build selected OCI image');
	assert.equal(caller.uses, './.github/actions/build-backend-image');
	assert.match(caller.if, /startsWith\(matrix.component, 'backend-'\)/);
	const build = (await expandCompositeSteps(repoRoot, [caller])).find(
		(x) => x.uses === 'docker/build-push-action@v7' && x.with?.target === 'runtime'
	);
	assert.equal(build.with['cache-from'], '${{ inputs.cache_from }}');
	assert.equal(build.with['cache-to'], '${{ inputs.cache_to }}');
	assert.equal(caller.with.cache_from, '${{ steps.backend-cache.outputs.from }}');
	assert.equal(caller.with.cache_to, '${{ steps.backend-cache.outputs.to }}');
	assert.equal(
		steps.find((step) => step.id === 'backend-cache').run,
		'node scripts/lib/pipeline-build-cache.mjs'
	);
	assert.equal(build.with.platforms, 'linux/amd64');
	assert.ok(steps.some((x) => x.uses === 'docker/setup-buildx-action@v4'));
	const policy = await readRepo('scripts/lib/pipeline-policy.mjs');
	assert.match(policy, /'backend-admin'/);
	assert.match(policy, /'backend-school'/);
});

test('artifact-producing commands stay in the hashed recipe actions instead of reporting orchestration', async () => {
	const workflow = parseYaml(await readRepo('.github/workflows/prepare.yml'));
	const steps = workflow.jobs.prepare.steps;
	assert.ok(steps.some((step) => step.uses === './.github/actions/build-frontend-bundle'));
	assert.ok(steps.some((step) => step.uses === './.github/actions/build-backend-image'));
	assert.ok(
		!steps.some((step) => /npm (?:ci|run build)|cargo (?:rustc|build)/.test(step.run || ''))
	);
	const publisher = steps.find((step) => step.id === 'cargo-snapshot-publisher');
	assert.match(publisher.if, /github.ref == 'refs\/heads\/main'/);
	assert.match(publisher.if, /SCHOOL_CARGO_SNAPSHOT_ENABLED == 'true'/);
	assert.match(
		publisher.if,
		/github.event_name == 'push'.*github.event_name == 'workflow_dispatch'/
	);
	for (const step of steps.filter((step) => step.uses === 'docker/build-push-action@v7')) {
		if (step.id === 'cargo-snapshot-export') {
			assert.equal(step.with.target, 'cargo-snapshot');
			assert.equal(step.if, "steps.cargo-snapshot-publisher.outcome == 'success'");
			assert.notEqual(step['continue-on-error'], true, 'Cargo-reachable export must be strict');
			assert.notEqual(step.with.push, true);
		} else if (step.id === 'cargo-snapshot-build') {
			assert.equal(step.with.context, '${{ runner.temp }}/cargo-snapshot-export');
			assert.equal(step.if, "steps.cargo-snapshot-metadata.outcome == 'success'");
			assert.equal(step.with.push, true);
			assert.equal(
				step['continue-on-error'],
				true,
				'Only the scratch data carrier push is optional'
			);
			assert.equal(step.with.target, undefined);
			assert.equal(step.with['build-args'], undefined);
			assert.equal(step.with['build-contexts'], undefined);
			assert.equal(step.with['secret-envs'], undefined);
		} else {
			assert.equal(
				step.with.target,
				'build-timings',
				'Only evidence and guarded data export/push may remain outside the artifact recipe'
			);
			assert.notEqual(step.with.push, true);
		}
	}

	const frontend = parseYaml(
		await readFile(path.join(repoRoot, '.github/actions/build-frontend-bundle/action.yml'), 'utf8')
	);
	assert.ok(frontend.runs.steps.some((step) => step.run === 'npm ci'));
	assert.ok(frontend.runs.steps.some((step) => step.run === 'npm run build'));
	assert.ok(
		frontend.runs.steps.some((step) => step.run === 'node scripts/prepare_frontend_worker.mjs')
	);
});

test('backend runtime images use deterministic builders without ownership copy-up', async () => {
	const images = new Map([
		['backend-admin', 'backend-admin'],
		['backend-school', 'backend-school']
	]);
	assert.match(rustToolchain, /^\[toolchain\]$/m);
	assert.match(rustToolchain, /^profile\s*=\s*"minimal"\s*$/m);
	assert.match(rustToolchain, /^components\s*=\s*\["rustfmt", "clippy"\]\s*$/m);
	const rustBuilder = `FROM docker.io/library/rust:${rustVersion}-slim-bookworm@sha256:7c7d4eb4d05b7781187a327809466cfddf29753f6defdc3d19a0e291951b7a37 AS base`;

	for (const [directory, binary] of images) {
		const dockerfile = await readRepo(`${directory}/Dockerfile`);
		const runtimeStage = dockerfile.match(/^FROM \S+ AS runtime$/m);
		assert.ok(runtimeStage, 'the runtime stage must exist');
		const runtime = dockerfile.slice(runtimeStage.index);
		const userCreate = runtime.indexOf('useradd -m -u 1000 appuser');
		const binaryCopy = runtime.indexOf(
			`COPY --chown=1000:1000 --from=builder /app/target/release/${binary} /app/${binary}`
		);

		assert.match(dockerfile, /^# syntax=docker\/dockerfile:1\.10$/m);
		assert.ok(dockerfile.split('\n').includes(rustBuilder), `${directory} matches the Rust pin`);
		if (binary === 'backend-school') {
			assert.match(
				runtimeStage[0],
				/^FROM docker\.io\/library\/debian:bookworm-slim@sha256:7c7b2c966bc9ee8cedfeef67e0e279108992c77681fa595db4a9d65c06ccc587 AS runtime$/
			);
		} else {
			assert.equal(runtimeStage[0], 'FROM debian:bookworm-slim AS runtime');
		}
		assert.match(dockerfile, /cargo install cargo-chef --version 0\.1\.78 --locked/);
		if (binary === 'backend-admin') {
			assert.match(
				dockerfile,
				/RUN cargo chef cook --release --recipe-path recipe\.json \\\n\s+&& cargo clean --release --package backend-admin\nCOPY \. \./,
				'clean dummy package artifacts before copying and building the real application'
			);
			assert.match(dockerfile, /sccache-v0\.17\.0-x86_64-unknown-linux-musl\.tar\.gz/);
			assert.match(
				dockerfile,
				/--checksum=sha256:67c4a96dd237c1f518f6b36083f270f9976d516f1e57fce891755ea782e50006/
			);
			assert.match(
				dockerfile,
				/--mount=type=secret,id=sccache_gha_url,target=\/run\/secrets\/sccache_gha_url/
			);
			assert.match(
				dockerfile,
				/--mount=type=secret,id=sccache_gha_token,target=\/run\/secrets\/sccache_gha_token/
			);
			assert.doesNotMatch(dockerfile, /--mount=type=secret[^\n]*,env=/);
			assert.match(dockerfile, /ACTIONS_RESULTS_URL="\$\(cat \/run\/secrets\/sccache_gha_url\)"/);
			assert.match(
				dockerfile,
				/ACTIONS_RUNTIME_TOKEN="\$\(cat \/run\/secrets\/sccache_gha_token\)"/
			);
			assert.match(dockerfile, /SCCACHE_GHA_ENABLED=on/);
			assert.match(dockerfile, /ACTIONS_CACHE_SERVICE_V2=true/);
			assert.match(dockerfile, new RegExp(`SCCACHE_GHA_VERSION=schoolorbit-${binary}`));
			assert.match(dockerfile, /SCCACHE_IGNORE_SERVER_IO_ERROR=1/);
			assert.match(
				dockerfile,
				new RegExp(
					`cargo build --release --locked --bin ${binary}${binary === 'backend-admin' ? ' --bin create_admin' : ''} --timings`
				)
			);
		} else {
			const release = await readRepo('backend-school/scripts/build_release.sh');
			assert.match(dockerfile, /bash scripts\/build_release\.sh dependencies/);
			assert.match(
				dockerfile,
				/bash scripts\/build_release\.sh dependencies\n\nFROM dependencies AS fresh-builder\nCOPY \. \.[\s\S]*?bash scripts\/build_release\.sh\n/,
				'complete dependency preparation before copying and compiling the real application'
			);
			assert.match(release, /cargo chef cook --release --recipe-path recipe.json/);
			assert.match(
				dockerfile,
				/sccache\/archive\/c037e117c7625a2668633574028a6addf2a96a6e\.tar\.gz/
			);
			assert.match(
				dockerfile,
				/--checksum=sha256:6d445dc788b9f51d131d193d9ab466e76425b39f7df079f0dfddcac3222f7eb5/
			);
			assert.match(dockerfile, /ARG SCHOOL_COMPILER_CACHE=off/);
			assert.match(dockerfile, /bash scripts\/build_release\.sh/);
			assert.match(
				release,
				/^\s+cargo rustc --release --locked --bin backend-school --timings --message-format=json-render-diagnostics -- -C lto=off -C "linker=\$PWD\/scripts\/release_linker\.sh" \| tee "\$metrics_dir\/cargo-artifacts\.jsonl"$/m
			);
			assert.match(
				release,
				/^set -euo pipefail$/m,
				'JSON tee must preserve compiler failure status'
			);
			assert.match(release, /SCCACHE_GHA_VERSION=schoolorbit-backend-school/);
			assert.match(release, /ACTIONS_CACHE_SERVICE_V2=true/);
			assert.match(release, /SCCACHE_IGNORE_SERVER_IO_ERROR=1/);
			assert.match(release, /--show-stats --stats-format=json/);
			assert.doesNotMatch(release, /set -[a-z]*x/);
			assert.match(dockerfile, /COPY --from=builder .*sccache-stats\.json/);
		}
		assert.match(dockerfile, /FROM scratch AS build-timings/);
		assert.match(
			dockerfile,
			/COPY --from=builder \/app\/target\/cargo-timings\/cargo-timing\.html \/cargo-timing\.html/
		);
		assert.ok(userCreate >= 0, `${directory} must create the runtime user`);
		assert.ok(binaryCopy > userCreate, `${directory} must create the runtime user before copying`);
		assert.match(runtime, /COPY --chown=1000:1000 migrations \.\/migrations/);
		assert.doesNotMatch(runtime, /RUN[^\n]*chown|chown -R/);
		assert.doesNotMatch(runtime, /sccache|cargo-timing/);
	}
});

test('backend workflows export Cargo timings and pass compiler cache credentials as secrets', async () => {
	const d = parseYaml(await readRepo('.github/workflows/prepare.yml'));
	const steps = d.jobs.prepare.steps;
	for (const name of [
		'Build selected OCI image',
		'Export compiler evidence',
		'Export Cargo snapshot data through the strict compiler graph'
	]) {
		const caller = steps.find((x) => x.name === name);
		const expanded = await expandCompositeSteps(repoRoot, [caller]);
		const step = expanded.find(
			(x) =>
				x.uses === 'docker/build-push-action@v7' &&
				['runtime', 'build-timings', 'cargo-snapshot'].includes(x.with?.target)
		);
		assert.ok(step, `${name} must have a compiler consumer`);
		for (const preflight of expanded.filter(
			(x) => x.uses === 'docker/build-push-action@v7' && x.with?.target === 'snapshot-restored'
		)) {
			assert.equal(
				preflight.with['secret-envs'],
				undefined,
				'Cache data preflight stays secret-free'
			);
		}
		assert.match(step.with['secret-envs'], /sccache_gha_url=ACTIONS_RESULTS_URL/);
		assert.match(step.with['secret-envs'], /sccache_gha_token=ACTIONS_RUNTIME_TOKEN/);
		assert.doesNotMatch(step.with['build-args'], /TOKEN|URL/);
	}
	assert.equal(
		steps.find((x) => x.name === 'Export compiler evidence').with.target,
		'build-timings'
	);
	assert.match(steps.find((x) => x.name === 'Publish compiler evidence').with.path, /timings-/);
	assert.ok(
		steps.find((x) => x.name === 'Publish compiler evidence').with['if-no-files-found'] === 'error'
	);
});

test('backend workflows clean only bounded SchoolOrbit image history after acceptance', async () => {
	const source = await readRepo('scripts/lib/pipeline-remote/maintenance.sh');
	const pipeline = await readRepo('.github/workflows/release.yml');
	assert.match(pipeline, /Verify all proxy smoke while maintenance remains enabled/);
	assert.match(pipeline, /Publish selected accepted image aliases/);
	assert.doesNotMatch(source, /podman (?:system|volume|container|image) prune/);
	const cleanup = await readRepo('scripts/prune_runtime_images.sh');
	assert.match(cleanup, /podman ps -a --no-trunc/);
	assert.match(cleanup, /latest/);
});

test('backend workflows emit bounded deployment phase timings', async () => {
	for (const file of [
		'.github/workflows/deploy-backend-admin.yml',
		'.github/workflows/deploy-school-release.yml'
	]) {
		const workflow = await readRepo(file);
		assert.match(workflow, /scripts\/lib\/schoolorbit-installer\/remote\/deployment_timing\.sh/);
		assert.match(workflow, /\. "\$timing_helper_source"/);
		assert.match(workflow, /schoolorbit_timer_now/);
		assert.match(workflow, /schoolorbit_timer_report image_pull/);
		assert.match(workflow, /schoolorbit_timer_report backend_readiness/);
		assert.doesNotMatch(workflow, /deployment_timing[^\n]*(?:SECRET|TOKEN|PASSWORD|KEY|Env)/i);
	}
});

function assertRetentionSecretIsolation(definition, retentionSource) {
	const job = definition.jobs.retain;
	const guards = job.steps.filter(
		(step) => step.uses === './.github/actions/owned-cleanup-interlock'
	);
	assert.equal(guards.length, 1, 'retention requires exactly one canonical interlock step');
	assert.deepEqual(guards[0], {
		name: 'Refuse an active or unresolved owned cleanup',
		uses: './.github/actions/owned-cleanup-interlock',
		with: {
			host: '${{ secrets.SERVER_IP }}',
			username: '${{ secrets.SERVER_USER }}',
			port: '${{ secrets.SERVER_PORT }}',
			key: '${{ secrets.SSH_PRIVATE_KEY }}'
		}
	});
	const guardIndex = job.steps.indexOf(guards[0]);
	const pruneIndex = job.steps.findIndex((step) => step.env?.PACKAGE_NAME);
	assert.ok(pruneIndex > guardIndex, 'the readonly interlock must precede pruning');

	const remaining = structuredClone(definition);
	remaining.jobs.retain.steps.splice(guardIndex, 1);
	const deploymentSecrets = /(?:SERVER_|SSH_|DATABASE_|R2_|CLOUDFLARE_|JWT_|INTERNAL_API_SECRET)/;
	assert.doesNotMatch(JSON.stringify(remaining), deploymentSecrets);
	assert.doesNotMatch(retentionSource, deploymentSecrets);
}

test('GHCR retention is bounded and dry-run by default with one readonly interlock', async () => {
	const workflow = await readRepo('.github/workflows/maintenance.yml');
	const retention = await readRepo('scripts/prune_ghcr_versions.mjs');

	assert.match(workflow, /schedule:\s*\n\s*- cron:/);
	assert.match(workflow, /workflow_dispatch:[\s\S]*dry_run:[\s\S]*default: true/);
	assert.match(workflow, /permissions:\s*\n\s*contents: read\s*\n\s*packages: write/);
	assert.match(workflow, /GHCR_RETENTION_ENABLED/);
	assert.match(workflow, /github\.event_name == 'schedule'/);
	assert.match(workflow, /inputs\.dry_run == false/);
	assert.match(workflow, /schoolorbit-backend-admin/);
	assert.match(workflow, /schoolorbit-backend-school/);
	assert.match(workflow, /uses: actions\/setup-node@v6/);
	assert.match(workflow, /node-version-file: \.node-version/);
	assert.match(workflow, /node scripts\/prune_ghcr_versions\.mjs/);
	const retentionJob = parseYaml(workflow).jobs.retain;
	assert.deepEqual(retentionJob.strategy.matrix.include, [
		{ package: 'schoolorbit-backend-admin', keep: 30 },
		{ package: 'schoolorbit-backend-school', keep: 30 },
		{ package: 'schoolorbit-backend-school-cargo-cache', keep: 2 },
		{ package: 'schoolorbit-backend-school-cache', keep: 2 }
	]);
	const retentionStep = retentionJob.steps.find((step) => step.env?.PACKAGE_NAME);
	assert.equal(retentionStep.env.KEEP, '${{ matrix.keep }}');
	assert.match(retentionStep.run, /--keep "\$KEEP"/);
	assert.equal(
		retentionStep.env.EXECUTE,
		"${{ (github.event_name == 'schedule' && ((matrix.package == 'schoolorbit-backend-school-cache' || matrix.package == 'schoolorbit-backend-school-cargo-cache') || vars.GHCR_RETENTION_ENABLED == 'true')) || (github.event_name == 'workflow_dispatch' && inputs.dry_run == false) }}"
	);
	assert.match(workflow, /--execute/);
	assert.match(workflow, /GITHUB_TOKEN: \$\{\{ secrets\.GITHUB_TOKEN \}\}/);
	assertRetentionSecretIsolation(parseYaml(workflow), retention);

	assert.match(retention, /\^\[0-9a-f\]\{40\}\$/);
	assert.match(retention, /tags\.includes\('latest'\)/);
	assert.match(retention, /MAX_DELETIONS = 100/);
	assert.match(retention, /method: 'DELETE'/);
	assert.match(retention, /method = 'GET'/);
});

test('GHCR retention rejects secret leaks outside its dedicated interlock', async () => {
	const definition = parseYaml(await readRepo('.github/workflows/maintenance.yml'));
	const retention = await readRepo('scripts/prune_ghcr_versions.mjs');
	const mutations = [
		(copy) => {
			copy.env = { DATABASE_URL: '${{ secrets.DATABASE_URL }}' };
		},
		(copy) => {
			copy.jobs.retain.env = { R2_ACCOUNT_ID: '${{ secrets.R2_ACCOUNT_ID }}' };
		},
		(copy) => {
			copy.jobs.retain.steps.find((step) => step.env?.PACKAGE_NAME).env.SSH_PRIVATE_KEY =
				'${{ secrets.SSH_PRIVATE_KEY }}';
		},
		(copy) => {
			copy.jobs.retain.steps.find(
				(step) => step.uses === './.github/actions/owned-cleanup-interlock'
			).env = { INTERNAL_API_SECRET: '${{ secrets.INTERNAL_API_SECRET }}' };
		},
		(copy) => {
			const guard = copy.jobs.retain.steps.find(
				(step) => step.uses === './.github/actions/owned-cleanup-interlock'
			);
			guard.with.host = '${{ secrets.SERVER_USER }}';
		},
		(copy) => {
			copy.jobs.retain.steps.push(
				structuredClone(
					copy.jobs.retain.steps.find(
						(step) => step.uses === './.github/actions/owned-cleanup-interlock'
					)
				)
			);
		},
		(copy) => {
			const index = copy.jobs.retain.steps.findIndex(
				(step) => step.uses === './.github/actions/owned-cleanup-interlock'
			);
			copy.jobs.retain.steps.push(copy.jobs.retain.steps.splice(index, 1)[0]);
		}
	];
	for (const mutate of mutations) {
		const copy = structuredClone(definition);
		mutate(copy);
		assert.throws(() => assertRetentionSecretIsolation(copy, retention));
	}
	assert.throws(() => assertRetentionSecretIsolation(definition, `${retention}\n// JWT_SECRET`));
});

test('local verification retains every API, architecture and database consumer gate', async () => {
	const d = parseYaml(await readRepo('.github/workflows/pipeline.yml'));
	const runner = await readRepo('scripts/pipeline.mjs');
	const database = await readRepo('scripts/test_school_database_suite.sh');
	assert.equal(d.jobs.verify, undefined);
	assert.deepEqual(d.jobs.gate.needs, ['plan', 'prepare']);
	assert.match(runner, /cargo.*'fmt'.*'--all'/);
	assert.match(runner, /'check', '--workspace', '--all-targets'/);
	for (const target of ['database_execution_architecture', 'static_architecture']) {
		assert.match(runner, new RegExp(`run\\('cargo',\\s*\\['test',[^\\]]*'--test',\\s*'${target}'`));
	}
	assert.match(runner, /'api_contract::tests'/);
	assert.match(runner, /generate-api-contracts.mjs.*--check/);
	assert.match(runner, /export-openapi/);
	assert.match(runner, /'-i', `PATH=/);
	assert.match(database, /curriculum_revision_schema_tests/);
	assert.match(database, /--package school-navigation/);
	assert.match(database, /purge_rejects_admission_logo_and_question_bank_file_consumers/);
	assert.doesNotMatch(
		JSON.stringify(d.jobs),
		/pipeline verify|pipeline prime|verification_evidence/
	);
});

test('local permission verification retains generated contracts and frontend consumers', async () => {
	const runner = await readRepo('scripts/pipeline.mjs');
	assert.match(runner, /generate-permissions.mjs.*--check/);
	assert.match(runner, /generate-permissions.test.mjs/);
	assert.match(runner, /test:static/);
	assert.match(runner, /'npm', \['run', 'check'/);
});

test('frontend deployments keep environment values out of committed Worker configuration', async () => {
	const wrangler = JSON.parse(await readRepo('frontend-admin/wrangler.json'));
	assert.equal(wrangler.account_id, undefined);
	assert.equal(wrangler.vars, undefined);

	const admin = await readRepo('.github/workflows/deploy-frontend-admin.yml');
	assert.doesNotMatch(admin, /INTERNAL_API_SECRET|secrets-file/);
	assert.match(admin, /versions upload --config wrangler\.deploy\.json/);
	assert.match(admin, /vars\.BACKEND_ADMIN_URL/);
	assert.match(admin, /vars\.BASE_DOMAIN/);
	assert.match(admin, /vars\.CLOUDFLARE_ACCOUNT_ID/);
	assert.match(admin, /wrangler\.deploy\.json/);
	assert.match(await readRepo('scripts/release_preflight.mjs'), /FRONTEND_DEPLOY_ENABLED/);
	const adminWorkerConfig = admin.slice(
		admin.indexOf('- name: Create environment-specific deployment configuration'),
		admin.indexOf('- name: Read locked Wrangler version')
	);
	assert.match(adminWorkerConfig, /PUBLIC_API_URL: \$\{\{ vars\.BACKEND_ADMIN_URL \}\}/);
	assert.match(adminWorkerConfig, /vars:\{PUBLIC_API_URL:\$admin_api\}/);

	for (const file of [
		'.github/workflows/deploy-school-release.yml',
		'.github/workflows/deploy-school-tenant.yml'
	]) {
		const workflow = await readRepo(file);
		assert.match(workflow, /vars\.BASE_DOMAIN/);
		assert.match(workflow, /vars\.BACKEND_SCHOOL_URL/);
		assert.match(workflow, /vars\.CLOUDFLARE_ACCOUNT_ID/);
		assert.match(workflow, /jq -n/);
		assert.doesNotMatch(workflow, /\.schoolorbit\.app\/\*/);
		assert.doesNotMatch(
			workflow,
			/secrets\.(?:BACKEND_SCHOOL_URL|VAPID_PUBLIC_KEY|CLOUDFLARE_ACCOUNT_ID)/
		);
	}
});

test('explicit Admin Worker recreation holds the production lock and prepares before maintenance/deletion', async () => {
	const operations = parseYaml(await readRepo('.github/workflows/operations.yml'));
	const job = operations.jobs['recreate-admin-frontend'];
	assert.match(job.if, /refs\/heads\/main/);
	assert.deepEqual(job.concurrency, {
		group: 'schoolorbit-production',
		'cancel-in-progress': false
	});
	assert.equal(job.uses, './.github/workflows/recreate-admin-frontend.yml');
	const workflow = parseYaml(
		await readFile(path.join(repoRoot, '.github/workflows/recreate-admin-frontend.yml'), 'utf8')
	);
	assert.deepEqual(Object.keys(workflow.on), ['workflow_call']);
	const steps = workflow.jobs.recreate.steps;
	const prepare = steps.findIndex((step) => step.run?.includes('pipeline-admin-recreate.mjs'));
	const maintenance = steps.findIndex((step) =>
		step.with?.script?.endsWith('maintenance.sh enter')
	);
	const deletion = steps.findIndex((step) =>
		step.run?.endsWith('pipeline-admin-worker.mjs delete')
	);
	assert.ok(prepare >= 0 && maintenance > prepare && deletion > maintenance);
	assert.equal(steps[deletion].env.ADMIN_WORKER_RECREATE, 'true');
	assert.doesNotMatch(
		JSON.stringify(workflow),
		/ADMIN_MIGRATION_DATABASE_URL|DATABASE_URL|--migrate-admin|force=true/
	);
	const admin = await readRepo('.github/workflows/deploy-frontend-admin.yml');
	assert.doesNotMatch(admin, /redirect_domain|custom_domain:true/);
});

test('runtime diagnostics preserve baseline checks and emit only collector aggregates from logs', async () => {
	const workflow = await readRepo('.github/workflows/runtime-diagnostics.yml');

	assert.match(workflow, /workflow_call/);
	assert.match(workflow, /State\.ExitCode/);
	assert.match(workflow, /State\.OOMKilled/);
	assert.match(workflow, /NetworkSettings\.Networks/);
	assert.match(workflow, /\.Aliases/);
	assert.match(workflow, /podman port schoolorbit-nginx/);
	assert.match(workflow, /podman exec schoolorbit-nginx nginx -t/);
	assert.match(workflow, /nginx:stable-alpine nginx -t/);
	assert.match(workflow, /pg_stat_activity/);
	assert.match(workflow, /'nginx_restarts=[^']*'\s*\\\s*schoolorbit-nginx\s*\|\| true/);
	assert.match(workflow, /if \[ -r \/opt\/stack\/\.env \]; then/);
	assert.match(workflow, /if \[ -n "\$PGDATABASE" \]; then/);
	assert.match(workflow, /schoolorbit_runtime_env_value DATABASE_URL/);
	assert.match(workflow, /postgres:18\.6-alpine@sha256:/);
	assert.match(workflow, /podman run --rm -e PGDATABASE/);
	assert.doesNotMatch(workflow, /psql "\$|postgres:17|sed -n 's\/\^DATABASE_URL/);
	assert.match(workflow, /database_activity=status_unavailable reason=database_url_missing/);
	assert.match(workflow, /podman info --format '\{\{\.Store\.GraphRoot\}\}'/);
	assert.match(workflow, /df -P "\$graph_root"/);
	assert.match(workflow, /podman system df/);
	assert.match(workflow, /podman system df -v/);
	assert.match(workflow, /runtime_sha_images repository=/);
	assert.match(workflow, /length\(\$2\) == 40/);
	assert.match(workflow, /\$2 !~ \/\[\^0-9a-f\]\//);
	assert.doesNotMatch(workflow, /\$2 ~ \/\^\[0-9a-f\]\{40\}\$\//);
	assert.doesNotMatch(workflow, /Config\.Env/);
	assert.doesNotMatch(workflow, /podman logs/);
	assert.match(workflow, /source: scripts\/lib\/pipeline-runtime-observations\.py/);
	assert.match(
		workflow,
		/'python3 -B \/opt\/stack\/deployment\/scripts\/lib\/pipeline-runtime-observations\.py'/
	);
	assert.match(workflow, /if: github\.ref == 'refs\/heads\/main'/);
	assert.match(workflow, /timeout --signal=TERM --kill-after=5s 90s/);
	assert.match(workflow, /BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes/);
	assert.match(workflow, /UserKnownHostsFile="\$known_hosts"/);
	assert.match(workflow, /trap 'rm -rf -- "\$ssh_directory"' EXIT/);
	assert.match(workflow, /unset SSH_PRIVATE_KEY/);
	assert.doesNotMatch(workflow, /capture_stdout|GITHUB_OUTPUT/);
	assert.match(workflow, /pipeline-runtime-observation-artifacts\.py runtime/);
	assert.match(workflow, /pipeline-runtime-observation-artifacts\.py probe/);
	const artifact = workflow
		.split('name: Retain validated aggregate JSON')[1]
		.split('      - name:')[0];
	assert.match(artifact, /uses: actions\/upload-artifact@v4/);
	assert.match(artifact, /retention-days: 3/);
	assert.match(artifact, /runtime-observation-artifacts\/runtime\.json/);
	assert.match(artifact, /runtime-observation-artifacts\/tenant-probe\.json/);
	assert.doesNotMatch(artifact, /key|stderr|report\.json|\*/);
	assert.match(workflow, /run_tenant_probe:\s*type: boolean\s*default: false/);
	assert.match(workflow, /if: github\.ref == 'refs\/heads\/main' && inputs\.run_tenant_probe/);
	assert.match(workflow, /--tenant-probe/);
	const observations = await readRepo('scripts/lib/pipeline-runtime-observations.py');
	assert.match(observations, /"podman", "logs", "--since", "15m", "--tail"/);
	assert.match(observations, /MAX_BYTES = 4 \* 1024 \* 1024/);
	assert.match(observations, /MAX_GROUPS = 256/);
	assert.doesNotMatch(observations, /print\((?:raw|line|error|output|fields)\)/);
	assert.doesNotMatch(workflow, /curl[^\n]*-[^\n]*k/);
});

test('local installer verification enforces shell provider topology and workflow guards', async () => {
	const runner = await readRepo('scripts/verify_deployment.sh');
	for (const command of [
		'shellcheck',
		'shfmt -d -i 4 -ci',
		'bats scripts/tests/installer',
		'deployment-installer.test.mjs',
		'migration-completion-gate.test.mjs',
		'r2-cors.test.mjs',
		'docker compose -f podman-compose.yml config --quiet',
		'rhysd/actionlint:1.7.7'
	])
		assert.ok(runner.includes(command), command);
	const testing = await readRepo('docs/TESTING.md');
	for (const tool of ['ShellCheck', 'shfmt', 'Bats', 'envsubst', 'jq'])
		assert.ok(testing.includes(tool), tool);
});

test('Cockpit management stays loopback-only, secret-safe, and documented', async () => {
	const [
		installer,
		bootstrap,
		cockpitRemote,
		cloudflareTunnel,
		phases,
		operations,
		setup,
		testing,
		rules
	] = await Promise.all([
		readRepo('scripts/schoolorbit-installer'),
		readRepo('scripts/lib/schoolorbit-installer/remote/bootstrap.sh'),
		readRepo('scripts/lib/schoolorbit-installer/remote/configure_cockpit.sh'),
		readRepo('scripts/lib/schoolorbit-installer/cloudflare_tunnel.sh'),
		readRepo('scripts/lib/schoolorbit-installer/phases.sh'),
		readRepo('docs/OPERATIONS.md'),
		readRepo('docs/PODMAN_SETUP.md'),
		readRepo('docs/TESTING.md'),
		readRepo('.rules')
	]);

	assert.match(installer, /source "\$INSTALLER_LIBRARY\/cloudflare_tunnel\.sh"/);
	assert.match(installer, /configure-cockpit --resume RUN_ID/);
	assert.match(installer, /rollback-cockpit --run-id RUN_ID/);
	assert.match(bootstrap, /SCHOOLORBIT_CLOUDFLARED_VERSION=2026\.7\.3/);
	assert.match(bootstrap, /049777d30f9bf93da6df8bbe31383460eb2aa51a832c6551824d56f9fcc55974/);
	assert.match(bootstrap, /d3ea7d22dd337b465da33d6bc1c4b3cfd381407447a2a7d29542c19783430db3/);
	assert.doesNotMatch(bootstrap, /ufw allow (?:9090|"?\$\{?COCKPIT)/);
	assert.match(cockpitRemote, /ListenStream=127\.0\.0\.1:9090/);
	assert.match(cockpitRemote, /--token-file \/etc\/cloudflared\/schoolorbit-cockpit\.token/);
	assert.match(cockpitRemote, /disallowed_content.*root/);
	assert.match(cloudflareTunnel, /http:\/\/127\.0\.0\.1:9090/);
	assert.doesNotMatch(cloudflareTunnel, /DELETE[^\n]*cfd_tunnel/);
	assert.match(phases, /ROLLBACK COCKPIT \$SO_CF_COCKPIT_HOSTNAME/);

	for (const value of [
		'configure-cockpit',
		'rollback-cockpit',
		'server.schoolorbit.app',
		'SCHOOLORBIT_SERVER_PASSWORD',
		'schoolorbit',
		'127.0.0.1:9090'
	]) {
		assert.ok(operations.includes(value), `operations must contain ${value}`);
		assert.ok(setup.includes(value), `setup must contain ${value}`);
	}
	assert.match(operations, /public login|publicly reachable login/i);
	assert.match(setup, /Cloudflare Tunnel/);
	assert.doesNotMatch(setup, /https:\/\/<server-ip>:9090/);
	for (const batsFile of ['cockpit_provider.bats', 'cockpit_remote.bats']) {
		assert.ok(testing.includes(batsFile), `testing must contain ${batsFile}`);
	}
	assert.match(rules, /Cockpit management/);
});

test('durable operations docs describe the guarded replacement VPS path', async () => {
	const [operations, setup, adminReadme] = await Promise.all([
		readRepo('docs/OPERATIONS.md'),
		readRepo('docs/PODMAN_SETUP.md'),
		readRepo('frontend-admin/README.md')
	]);

	for (const value of [
		'RUNTIME_DEPLOY_ENABLED',
		'FRONTEND_DEPLOY_ENABLED',
		'migrate-vps --resume',
		'rollback-dns --run-id',
		'CUTOVER',
		'ROLLBACK',
		'publicly trusted',
		'certificate_expiry'
	]) {
		assert.ok(operations.includes(value), `operations must contain ${value}`);
	}
	assert.match(setup, /schoolorbit-installer migrate-vps/);
	assert.match(setup, /Full \(strict\)/);
	assert.match(setup, /schoolorbit-web/);
	assert.match(setup, /Certbot/);
	assert.match(adminReadme, /repository variables/);
	assert.match(adminReadme, /no internal-service credentials/);
	assert.match(adminReadme, /never owns production credentials or URLs/);
});

test('completed personnel migration hooks are retired while all-tenant deployment stays gated', async () => {
	const release = await readRepo('.github/workflows/deploy-school-release.yml');
	const handler = await readRepo('backend-school/src/system/handlers/migration.rs');
	const routes = await readRepo('backend-school/src/app.rs');
	for (const source of [release, handler.split('#[cfg(test)]')[0], routes]) {
		assert.doesNotMatch(
			source,
			/personnel_preflight|personnel_cutover|personnelCutover|personnel-preflight/
		);
	}
	const rollout = await readRepo('scripts/lib/pipeline-remote/school-storage-rollout.sh');
	assert.match(rollout, /schoolorbit-web migrate-tenants/);
	assert.match(rollout, /schoolorbit-web storage-namespace check-admin/);
	assert.doesNotMatch(release, /\/internal\/migrate-all/);
	assert.match(release, /\/internal\/migration-status/);
	assert.ok(release.includes('.migration_version == \\$latest'));
	assert.match(release, /\.migrated == \.total_schools/);
	assert.match(release, /\.pending == 0 and \.failed == 0 and \.outdated == 0/);
	assert.match(
		release,
		/Tenant migration or cutover audit verification failed; maintenance remains enabled/
	);
	assert.match(handler, /for school in schools/);
	assert.match(handler, /migrate_single_school\(&state, &subdomain, &db_url, latest_version\)/);
});
