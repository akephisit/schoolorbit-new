import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { access, lstat, readFile, readlink, realpath } from 'node:fs/promises';
import path from 'node:path';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { parse as parseYaml } from 'yaml';

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, '../../..');
const skillRoot = path.join(repoRoot, '.agents/skills/schoolorbit-development');

const MARKDOWN_ALLOWLIST = [
	'AGENTS.md',
	'CLAUDE.md',
	'GEMINI.md',
	'README.md',
	'TODO.md',
	'backend-admin/README.md',
	'backend-school/README.md',
	'docs/OPERATIONS.md',
	'docs/PODMAN_SETUP.md',
	'docs/README.md',
	'docs/TESTING.md',
	'frontend-admin/README.md',
	'frontend-school/README.md'
].sort();

const VENDORED_SKILL_RESOURCES = {
	'frontend-design': ['LICENSE.txt'],
	antislop: ['LICENSE', 'VERSION'],
	'antislop-ui': [
		'LICENSE-web-quality-skills',
		'references/CORE-WEB-VITALS.md',
		'references/WEB-BASELINE.md'
	],
	'antislop-human': [
		'LICENSE-web-quality-skills',
		'contrast-check.py',
		'contrast-mcp.py',
		'references/A11Y-PATTERNS.md',
		'references/WCAG.md'
	],
	'antislop-layoutmobile': [],
	'antislop-copywriting': [],
	'antislop-code': []
};

const VENDORED_MARKDOWN = Object.entries(VENDORED_SKILL_RESOURCES).flatMap(([name, resources]) =>
	['SKILL.md', ...resources]
		.filter((file) => file.endsWith('.md'))
		.map((file) => `.agents/skills/${name}/${file}`)
);

const WORKFLOW_SPEC_PATTERN =
	/^docs\/workflows\/specs\/\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*-design\.md$/;
const WORKFLOW_PLAN_PATTERN =
	/^docs\/workflows\/plans\/\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*\.md$/;
const ANTISLOP_AUDIT_PATTERN = /^anti-slop\/audit-\d{3}-\d{4}-\d{2}-\d{2}\.md$/;

function isAllowedMarkdown(relativePath) {
	return (
		MARKDOWN_ALLOWLIST.includes(relativePath) ||
		relativePath === '.agents/skills/schoolorbit-development/SKILL.md' ||
		VENDORED_MARKDOWN.includes(relativePath) ||
		WORKFLOW_SPEC_PATTERN.test(relativePath) ||
		WORKFLOW_PLAN_PATTERN.test(relativePath) ||
		ANTISLOP_AUDIT_PATTERN.test(relativePath)
	);
}

async function existingRepositoryMarkdown() {
	const { stdout } = await execFileAsync(
		'git',
		['ls-files', '--cached', '--others', '--exclude-standard', '*.md'],
		{ cwd: repoRoot }
	);
	const paths = stdout
		.split(/\r?\n/)
		.map((value) => value.trim())
		.filter(Boolean);
	const existing = [];

	for (const relativePath of paths) {
		try {
			await access(path.join(repoRoot, relativePath));
			existing.push(relativePath);
		} catch {
			// A tracked file deleted in the current worktree is not active documentation.
		}
	}

	return existing.sort();
}

function localLinkTargets(source) {
	const targets = [];
	const pattern = /!?\[[^\]]*]\(([^)]+)\)/g;

	for (const match of source.matchAll(pattern)) {
		const rawTarget = match[1].trim().replace(/^<|>$/g, '');
		const target = rawTarget.split(/\s+["']/)[0];
		if (!target || target.startsWith('#') || /^(?:https?:|mailto:|tel:)/i.test(target)) {
			continue;
		}
		targets.push(decodeURIComponent(target.split('#')[0]));
	}

	return targets;
}

function requiredSection(source, startHeading, endHeading) {
	const start = source.indexOf(startHeading);
	assert.notEqual(start, -1, `.rules must contain section: ${startHeading}`);
	const end = source.indexOf(endHeading, start + startHeading.length);
	assert.notEqual(end, -1, `.rules must contain section boundary: ${endHeading}`);
	return source.slice(start, end);
}

function assertMapping(value, label) {
	assert.ok(
		value !== null && typeof value === 'object' && !Array.isArray(value),
		`${label} must be a mapping`
	);
}

function assertNonblankString(value, label) {
	assert.equal(typeof value, 'string', `${label} must be a string`);
	assert.ok(value.trim(), `${label} must not be blank`);
}

async function assertSkillInstructions(directory) {
	const source = await readFile(path.join(directory, 'SKILL.md'), 'utf8');
	const frontmatter = source.match(/^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/);
	assert.ok(frontmatter, 'SKILL.md must start with delimited YAML frontmatter');
	const metadata = parseYaml(frontmatter[1]);
	assertMapping(metadata, 'skill frontmatter');
	assert.equal(metadata.name, path.basename(directory), 'skill name must match its directory');
	assertNonblankString(metadata.description, 'skill description');
	assert.ok(source.slice(frontmatter[0].length).trim(), 'skill must contain instructions');
}

// Exact snapshots of the high-risk review gate. A deliberate change must update these and is
// itself high-risk under the gate, so it receives independent review.
const REVIEW_GATE_SNAPSHOT = [
	'- High-risk changes require an independent read-only review of the complete candidate diff before the PR becomes ready or, without a PR, before reporting completion.',
	'High-risk means a change to authentication, sessions, cookies, CSRF/CORS, permissions or resource authorization; tenant isolation, tenant provisioning or Admin control-plane authentication, provisioning or tenant operations; breaking or authorization-relevant changes to public or generated API/permission contracts; schema, migration, backfill, deletion or data ownership; transactions, concurrency, idempotency, notification delivery or realtime/SSE/Web Push; cross-domain ownership moves or other architectural changes; secrets, PDPA, national IDs or logging of personal data; adding or upgrading dependencies or toolchains; build, deployment, proxy, Maintenance Mode or CI pipeline; raw SQL construction, HTML rendering or sanitization, file upload or storage, outbound requests, cryptography, rate limiting or exposure of personal data in responses; removal or weakening of existing test expectations, snapshots or policy guards; or these rules, the project skill and its metadata or links, the AI entry points and the documentation-policy guards.',
	'If the classification is uncertain, treat the change as high-risk.',
	'- The reviewer is a fresh subagent without inherited or forked conversation context, a separate session or a human who did not write the candidate.',
	"Give it the user's requirement, the recorded working agreement, the base and candidate commit/tree IDs, the applicable `.rules` sections and the checks already run, but not the implementer's conclusions about correctness.",
	'It reads `.rules` itself, does not edit, and reviews the complete integrated diff for correctness against the requirement, rules compliance, permission and tenant boundaries, secrets/PDPA, data preservation, operational invariants, the working agreement, and the adequacy of tests and coverage against the requirement and acceptance criteria.',
	'It reports findings with file/line evidence, severity and required correction.',
	"- Routine changes, meaning those outside the list above, use the implementer's own final review under `Consistency decisions and final review`.",
	"The implementer cannot override the list's classification.",
	'The user may still request an independent review for any change.',
	'- Self-review and advisor guidance never count as independent review.',
	'If the host cannot provide an independent reviewer for a high-risk change, treat that as a concrete blocker for readiness: report it and keep the PR in draft; mark it ready only after the user explicitly accepts the missing review.',
	'Other authorized work continues.'
].join(' ');
const SKILL_REVIEW_STEP_SNAPSHOT = [
	'4.',
	'A high-risk change requires independent read-only review before the PR becomes ready (without a PR, before reporting completion).',
	'Freeze the complete candidate and start a fresh read-only reviewer subagent, without inherited or forked conversation context, that did not write it, using the most capable offered model; a separate session or a human reviewer also qualifies.',
	'Give it the requirement, the recorded working agreement, base and candidate commit/tree IDs, applicable `.rules` sections and checks already run, not your conclusions.',
	'Keep the candidate unchanged until the review finishes; the reviewer covers the scope in `.rules`, including test and coverage adequacy.',
	'Self-review and advisor guidance are not independent review.',
	'If no independent reviewer is available, report that concrete blocker and keep the PR in draft; mark it ready only after the user explicitly accepts the missing review.',
	'Other authorized work continues.'
].join(' ');
const PROMPT_REVIEW_SENTENCE =
	'High-risk changes defined in .rules require independent read-only review of the frozen candidate before the PR becomes ready or, without a PR, before reporting completion; self-review and advisor guidance are not independent review. If none is available, report that concrete blocker and keep the PR in draft until the user explicitly accepts the missing review.';

test('project skill has valid YAML frontmatter and an instruction body', async () => {
	await assertSkillInstructions(skillRoot);
});

test('vendored skills include their resources and require explicit invocation', async () => {
	for (const [name, resources] of Object.entries(VENDORED_SKILL_RESOURCES)) {
		const directory = path.join(repoRoot, '.agents/skills', name);
		await assertSkillInstructions(directory);
		const metadata = parseYaml(await readFile(path.join(directory, 'agents/openai.yaml'), 'utf8'));
		assert.deepEqual(metadata, { policy: { allow_implicit_invocation: false } }, name);
		for (const resource of resources) {
			await access(path.join(directory, resource));
		}
	}
});

test('project skill invocation metadata has valid types and references the skill', async () => {
	const metadata = parseYaml(await readFile(path.join(skillRoot, 'agents/openai.yaml'), 'utf8'));
	assertMapping(metadata, 'agent metadata');
	assertMapping(metadata.interface, 'agent interface');
	for (const field of ['display_name', 'short_description', 'default_prompt']) {
		assertNonblankString(metadata.interface[field], `interface.${field}`);
	}
	assert.match(
		metadata.interface.default_prompt,
		new RegExp(`\\$${path.basename(skillRoot)}(?![\\w-])`),
		'default prompt must reference this skill'
	);
	if (metadata.policy !== undefined) {
		assertMapping(metadata.policy, 'agent policy');
		const implicitInvocation = metadata.policy.allow_implicit_invocation;
		assert.ok(
			implicitInvocation == null || typeof implicitInvocation === 'boolean',
			'policy.allow_implicit_invocation must be a boolean when supplied, or null'
		);
	}
});

test('project skill is exposed to Claude Code through a tracked symbolic link', async () => {
	const link = path.join(repoRoot, '.claude/skills/schoolorbit-development');
	// Fails on checkouts without symlink support (for example Windows with core.symlinks=false).
	await execFileAsync(
		'git',
		['ls-files', '--error-unmatch', '.claude/skills/schoolorbit-development'],
		{
			cwd: repoRoot
		}
	);
	assert.ok((await lstat(link)).isSymbolicLink(), 'Claude skill entry must be a symbolic link');
	assert.equal(await readlink(link), '../../.agents/skills/schoolorbit-development');
	assert.equal(await realpath(link), await realpath(skillRoot));
	const ignored = async (relativePath) => {
		try {
			await execFileAsync('git', ['check-ignore', '-q', '--no-index', relativePath], {
				cwd: repoRoot
			});
			return true;
		} catch (error) {
			if (error.code === 1) return false;
			throw error;
		}
	};
	assert.equal(await ignored('.claude/skills/schoolorbit-development'), false);
	for (const localPath of [
		'.claude/settings.local.json',
		'.claude/settings.json',
		'.claude/worktrees/example/file',
		'.claude/skills/personal/SKILL.md',
		'frontend-school/.claude/settings.local.json',
		'backend-school/crates/example/.claude/settings.local.json'
	]) {
		assert.equal(await ignored(localPath), true, `${localPath} must stay ignored`);
	}
});

test('primary agent implements and high-risk changes keep independent review', async () => {
	const [rules, skill, metadataSource, testing, claude, agents] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(skillRoot, 'SKILL.md'), 'utf8'),
		readFile(path.join(skillRoot, 'agents/openai.yaml'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8'),
		readFile(path.join(repoRoot, 'CLAUDE.md'), 'utf8'),
		readFile(path.join(repoRoot, 'AGENTS.md'), 'utf8')
	]);
	const defaultPrompt = parseYaml(metadataSource).interface.default_prompt;
	const skillFlat = skill.replace(/\s+/g, ' ');
	const testingFlat = testing.replace(/\s+/g, ' ');
	// Compare instruction text independent of line wrapping.
	const coordination = requiredSection(
		rules,
		'### Agent roles and coordination',
		'### Reports, failure recovery and completion'
	).replace(/\s+/g, ' ');
	// The approved policy replaces mandatory per-task writer/Reviewer/QA delegation; these are
	// instruction guards, not proof that a host ran separate agents.
	for (const boundary of [
		/makes routine implementation\s+edits itself/,
		/a separate writer is not required/,
		/Subagents are optional children/,
		/Explanatory\/read-only questions do not create implementation work/,
		/Explicit newer user instructions\s+and higher-priority host requirements still apply/,
		/- High-risk changes require an independent read-only review of the complete candidate diff before\s+the PR becomes ready/,
		/The implementer cannot override the list's classification/,
		/The recommended effort for high-risk work is at least high, even where the table lists lower/,
		/fresh subagent without inherited or forked conversation context, a separate session or a human who did not write the candidate/,
		/before\s+the PR becomes ready or, without a PR, before reporting completion/,
		/The user selects the primary session's model and reasoning effort/,
		/the most capable model the host offers \(for example Claude Opus in Claude Code\) at high effort/,
		/Transactions, concurrency, idempotency, migration\/data preservation, notification transport, realtime races, cross-domain ownership moves \| Xhigh/,
		/state the recommendation once before xhigh-category edits/,
		/that choice stands for the task/,
		/but not the\s+implementer's conclusions/,
		/Self-review and advisor guidance never count as independent review/,
		/cannot change\s+its own/,
		/Do not create a Backend writer for frontend-only work/,
		/only for independently useful outcomes with an agreed interface and disjoint\s+files/,
		/keep the PR in draft; mark it ready only after the user explicitly accepts the\s+missing review/,
		/exceeds the session's known setting,\s+recommend the model\/effort switch and wait for the user's choice/,
		/Give it the user's requirement, the recorded working\s+agreement/,
		/They never open\/update\s+PRs, merge, run workflows or trigger production operations/,
		/adequacy\s+of tests and coverage against the requirement and acceptance criteria/,
		/keep its inputs unchanged until the review finishes/,
		/If the classification is uncertain, treat the change as\s+high-risk/
	]) {
		assert.match(coordination, boundary);
	}
	for (const category of [
		/authentication,\s+sessions,\s+cookies,\s+CSRF\/CORS/,
		/permissions\s+or\s+resource\s+authorization/,
		/tenant\s+isolation,\s+tenant\s+provisioning\s+or\s+Admin\s+control-plane\s+authentication,\s+provisioning\s+or\s+tenant\s+operations/,
		/breaking\s+or\s+authorization-relevant\s+changes\s+to\s+public\s+or\s+generated\s+API\/permission\s+contracts/,
		/schema,\s+migration,\s+backfill,\s+deletion\s+or\s+data\s+ownership/,
		/transactions,\s+concurrency,\s+idempotency,\s+notification\s+delivery\s+or\s+realtime\/SSE\/Web\s+Push/,
		/cross-domain\s+ownership\s+moves\s+or\s+other\s+architectural\s+changes/,
		/secrets,\s+PDPA,\s+national\s+IDs\s+or\s+logging\s+of\s+personal\s+data/,
		/adding\s+or\s+upgrading\s+dependencies\s+or\s+toolchains/,
		/build,\s+deployment,\s+proxy,\s+Maintenance\s+Mode\s+or\s+CI\s+pipeline/,
		/raw\s+SQL\s+construction,\s+HTML\s+rendering\s+or\s+sanitization,\s+file\s+upload\s+or\s+storage,\s+outbound\s+requests,\s+cryptography,\s+rate\s+limiting\s+or\s+exposure\s+of\s+personal\s+data/,
		/removal\s+or\s+weakening\s+of\s+existing\s+test\s+expectations,\s+snapshots\s+or\s+policy\s+guards/,
		/these\s+rules,\s+the\s+project\s+skill\s+and\s+its\s+metadata\s+or\s+links,\s+the\s+AI\s+entry\s+points\s+and\s+the\s+documentation-policy\s+guards/
	]) {
		assert.match(coordination, category);
	}
	assert.match(
		skillFlat,
		/A high-risk change requires independent read-only review before the PR becomes ready \(without a PR, before reporting completion\)/
	);
	assert.match(
		skillFlat,
		/keep the PR in draft; mark it ready only after the\s+user explicitly accepts the missing review/
	);
	assert.match(
		defaultPrompt,
		/\. High-risk changes defined in \.rules require independent read-only review of the frozen candidate before the PR becomes ready or, without a PR, before reporting completion/
	);
	assert.match(
		defaultPrompt,
		/keep the PR in draft until the user explicitly accepts the missing review/
	);
	assert.match(
		testingFlat,
		/High-risk changes defined there require a fresh read-only independent review/
	);
	for (const entryPoint of [claude, agents]) {
		assert.match(
			entryPoint,
			/automatically follow the \[project development workflow\]\(\.\/\.agents\/skills\/schoolorbit-development\/SKILL\.md\)/
		);
	}
	const integration = requiredSection(
		rules,
		'### Git branches, worktrees, and integration',
		'### Local verification and GitHub delivery'
	);
	assert.match(
		integration,
		/Large, high-risk, or architectural changes require the approved design\/specification and implementation plan/
	);
	assert.match(
		integration,
		/For this requirement, judge risk by consequence, such as irreversible data change, security or tenant exposure, or production cutover; membership in the review list of `Independent review of high-risk changes` alone neither requires nor waives these artifacts/
	);
	for (const source of [rules, skill, defaultPrompt, testing]) {
		assert.match(source, /concrete\s+blocker/);
	}
	assert.match(
		requiredSection(
			rules,
			'### Reports, failure recovery and completion',
			'### Local verification and GitHub delivery'
		).replace(/\s+/g, ' '),
		/A blocking finding is closed only by a correction that independent review re-checks or by the user's explicit decision/
	);
	assert.match(
		skillFlat,
		/A blocking finding closes only by a re-checked correction or the user's explicit decision/
	);
	assert.match(testingFlat, /Workflow and rule changes are high-risk/);
	assert.match(skillFlat, /The primary agent implements the change itself/);
	assert.match(defaultPrompt, /Analyze, implement, verify and deliver the change yourself/);
	assert.match(
		testingFlat,
		/The primary session analyzes, implements, verifies and delivers the work itself/
	);
	for (const source of [skillFlat, defaultPrompt]) {
		assert.match(source, /recommend the switch and wait for the user's choice/);
	}
	assert.match(skillFlat, /cannot change the session's\s+model\s+or effort/);
	assert.match(defaultPrompt, /You cannot change the session's model or effort/);
	assert.match(testingFlat, /cannot switch the session's\s+model or effort/);
	assert.match(skillFlat, /Self-review and advisor guidance are not independent review/);
	assert.match(
		skillFlat,
		/fresh read-only reviewer subagent, without inherited or forked conversation context/
	);
	assert.match(testingFlat, /before ready status or, without a PR, before reporting completion/);
	assert.match(defaultPrompt, /self-review and advisor guidance are not independent review/);
	assert.match(testingFlat, /self-review and advisor guidance do not count/);
	// Scope the retired-workflow markers to agent-workflow text so domain vocabulary
	// (for example an assessment coordinator) elsewhere in these files does not trip them.
	const workflowSources = [
		requiredSection(
			rules,
			'### Automatic workflow activation',
			'### Design and Anti-slop skill assignments'
		),
		integration,
		coordination,
		requiredSection(
			rules,
			'### Reports, failure recovery and completion',
			'### Local verification and GitHub delivery'
		),
		requiredSection(
			rules,
			'### Test integrity and legitimate corrections',
			'### Selecting verification scope'
		),
		skill,
		defaultPrompt,
		requiredSection(
			testing,
			'## Local verification and GitHub delivery',
			'`./scripts/pipeline verify'
		),
		requiredSection(testing, '## Every Change', 'From the repository root:'),
		claude,
		agents
	];
	const flat = (text) => text.replace(/\s+/g, ' ').trim();
	assert.equal(
		flat(
			requiredSection(
				rules,
				'#### Independent review of high-risk changes',
				'#### Optional delegation'
			).slice('#### Independent review of high-risk changes'.length)
		),
		REVIEW_GATE_SNAPSHOT,
		'the high-risk review gate changed; update the snapshot deliberately'
	);
	assert.equal(
		flat(
			skill.slice(
				skill.indexOf('4. A high-risk change requires'),
				skill.indexOf('5. Repair failures')
			)
		),
		SKILL_REVIEW_STEP_SNAPSHOT,
		'the skill review step changed; update the snapshot deliberately'
	);
	assert.ok(
		defaultPrompt.includes(PROMPT_REVIEW_SENTENCE),
		'the default prompt review sentence changed; update the snapshot deliberately'
	);
	for (const source of workflowSources) {
		assert.doesNotMatch(
			source,
			/(?:\bSenior\b|\bCoordinator\b|QA\/Verifier|gpt-6\.\d|spawn_agent|\bQA\b|never edits|delegate every edit|delegated to a writer|implemented by a (?:delegated )?writer|regardless of size|however small|separate delegated writer)/,
			'entry points must not restore the retired mandatory team workflow'
		);
		assert.doesNotMatch(
			source,
			/(?:independent review is optional|(?<!(?:never|not|n't) )(?:skip|waive)[^.]*independent review|(?<!(?:never|not|n't) )exempt[^.]*independent review|(?:skip|waive|exempt)[^.]*independent review[^.]*\b(?:unless|except)\b|independent review[^.]*(?:may|can) be skipped|advisor[^.]*(?<!(?:never|not|n't) )counts? as independent review|optional(?:ly)?,? for (?:a )?high-risk|high-risk[^.]*(?:unless|except)[^.]*(?:small|trivial|minor)|(?<!not )switch the (?:model|session)[^.]*yourself|reviewer[^.]*or the implementer|(?:implementer|author|self)[^.]*(?:may|can) (?:act as|be|serve as) (?:the |an )?(?:independent )?reviewer)/i,
			'entry points must not weaken the high-risk review gate or the model/effort rule'
		);
	}
});

test('development workflow checks feature ancestry and coordinates latest-main integration', async () => {
	const [rules, skill, testing] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(skillRoot, 'SKILL.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8')
	]);
	const integration = requiredSection(
		rules,
		'### Git branches, worktrees, and integration',
		'### Agent roles and coordination'
	);
	assert.match(integration, /Before final acceptance, readiness and integration/);
	assert.match(integration, /primary agent fetches `origin`/);
	assert.match(integration, /git merge-base --is-ancestor origin\/main HEAD/);
	assert.match(integration, /fresh local `main` alone does not prove/);
	assert.match(
		integration,
		/pause any delegated writers[\s\S]*acknowledgements[\s\S]*save their work[\s\S]*clean tree/
	);
	assert.match(integration, /primary agent merges `origin\/main` into the feature branch/);
	assert.match(integration, /resolves semantic conflicts at their owners/);
	assert.match(integration, /repeat affected review and focused\/matrix checks/);
	assert.match(
		integration,
		/push the updated candidate and re-establish the latest-main `Pipeline gate`/
	);
	assert.match(integration, /merge controller\/protection serializes integration, rechecks latest/);
	assert.match(integration, /another feature merges meanwhile, repeat/);
	assert.match(integration, /never use a blind untested GitHub update-branch action/);
	assert.match(integration, /Concurrent distinct features need separate branches and checkouts/);
	assert.match(integration, /one checkout cannot hold two branches simultaneously/);
	assert.match(integration, /only one checkout is requested, serialize feature-writing phases/);
	for (const source of [skill, testing]) {
		assert.match(source, /git merge-base --is-ancestor origin\/main HEAD/);
		assert.match(source, /semantic\s+conflict/);
		assert.match(source, /latest-main `Pipeline gate`/);
		assert.match(source, /serialize feature-writing phases/);
	}
	const coordination = requiredSection(
		rules,
		'### Agent roles and coordination',
		'### Reports, failure recovery and completion'
	);
	assert.match(coordination, /one Rust build\/verification owner at a time/);
	assert.match(coordination, /compatible Cargo target\s+sequentially/);
	assert.match(
		coordination,
		/never run concurrent Cargo processes[\s\S]*or create per-agent targets/
	);
});

test('test integrity permits evidenced corrections while preserving regression coverage', async () => {
	const [rules, skill, testing] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(skillRoot, 'SKILL.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8')
	]);
	const integrity = requiredSection(
		rules,
		'### Test integrity and legitimate corrections',
		'### Selecting verification scope'
	);
	for (const boundary of [
		/approved behavior is unchanged, including a refactor/,
		/fix the production cause/,
		/approved behavior\/contract change/,
		/evidenced faulty or brittle test/,
		/environment\/fixture defect/,
		/Retain equivalent-or-stronger coverage/,
		/implementation-detail checks to the observable contract/,
		/implementer records the old and new requirement/,
		/expectation, fixture or snapshot change is valid/,
		/reproducer and before\/after evidence where feasible/,
		/PR[\s\S]*approved policy intentionally changed/,
		/Independent review, when required or requested, assesses test changes/,
		/Verification checks actual outcomes and regression detection/,
		/Never remove cases, weaken assertions, disable\/skip required checks, blindly bless snapshots, add retries or narrow coverage merely to get green/
	]) {
		assert.match(integrity, boundary);
	}
	assert.match(skill, /Test integrity and legitimate corrections/);
	assert.match(
		skill,
		/independent review, when required, assesses the change and verification checks actual/
	);
	assert.match(testing, /test-integrity-and-legitimate-corrections/);
	assert.match(
		testing,
		/approved workflow-policy change can legitimately replace an obsolete guard/
	);
});

test('development workflow routes reports through recovery and verified delivery to a summary', async () => {
	const [rules, skill, testing] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(skillRoot, 'SKILL.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8')
	]);
	const completion = requiredSection(
		rules,
		'### Reports, failure recovery and completion',
		'### Local verification and GitHub delivery'
	);
	// These guards check instruction boundaries, not live agent behavior or delivery success.
	for (const boundary of [
		/Subagent reports are handoffs to the primary agent/,
		/failed required check or blocking review finding starts a repair loop/,
		/primary agent\s+diagnoses the cause, fixes it at its authoritative owner/,
		/obtains affected independent review again/,
		/Recommend raising effort or a more capable model when diagnosis stalls; do not repeat\s+guesses/,
		/Reviewers never fix source; review acceptance stays separate from the implementer/,
		/A failure existing on main is not by itself a reason to stop/,
		/A draft PR[^.]*is not a stopping condition/,
		/Ordinary implementation requests include PR delivery and eligible trusted-team integration/,
		/track CI and automatic merge to a verified terminal result/,
		/Do not invent a deployment when the planner selects none/,
		/concise user-facing summary/,
		/actual model\/reasoning settings or fallbacks used and which subagents ran/,
		/whether\s+independent review ran/,
		/known causes and resolutions/,
		/remaining blockers, limitations or work/,
		/blocked handoff must not claim the task is complete/
	]) {
		assert.match(completion, boundary);
	}
	assert.match(skill, /Reports, failure recovery\s+and completion/);
	assert.match(skill, /Repair failures and blocking findings yourself/);
	assert.match(testing, /\.\.\/\.rules#reports-failure-recovery-and-completion/);
	assert.match(testing, /Static checks alone do not establish\s+that these scenarios ran/);
});

test('Markdown scope permits only approved skill files and named workflow artifacts', () => {
	const accepted = [
		'.agents/skills/schoolorbit-development/SKILL.md',
		'.agents/skills/frontend-design/SKILL.md',
		'.agents/skills/antislop-human/references/WCAG.md',
		'docs/workflows/specs/2026-07-26-admin-auth-design.md',
		'docs/workflows/plans/2026-07-26-admin-auth.md',
		'anti-slop/audit-001-2026-07-26.md'
	];
	const rejected = [
		'.agents/skills/another-skill/SKILL.md',
		'.agents/skills/schoolorbit-development/README.md',
		'.agents/skills/frontend-design/README.md',
		'.agents/skills/antislop-human/references/extra.md',
		'docs/workflows/README.md',
		'docs/workflows/specs/admin-auth-design.md',
		'docs/workflows/specs/2026-07-26-admin-auth.md',
		'docs/workflows/plans/admin-auth.md',
		'docs/workflows/notes/2026-07-26-admin-auth.md',
		'docs/another-plan.md',
		'anti-slop/README.md',
		'anti-slop/audit-1-2026-07-26.md',
		'anti-slop/audit-0001-2026-07-26.md',
		'anti-slop/audit-001-2026-07-26-follow-up.md',
		'anti-slop/archive/audit-001-2026-07-26.md'
	];

	for (const relativePath of accepted) {
		assert.equal(isAllowedMarkdown(relativePath), true, `must allow ${relativePath}`);
	}
	for (const relativePath of rejected) {
		assert.equal(isAllowedMarkdown(relativePath), false, `must reject ${relativePath}`);
	}
});

test('repository Markdown is limited to canonical docs, skill files and approved artifacts', async () => {
	const existing = await existingRepositoryMarkdown();
	const missingCanonical = MARKDOWN_ALLOWLIST.filter(
		(relativePath) => !existing.includes(relativePath)
	);
	const unexpected = existing.filter((relativePath) => !isAllowedMarkdown(relativePath));

	assert.deepEqual(missingCanonical, []);
	assert.deepEqual(unexpected, []);
});

test('repository Markdown local links resolve', async () => {
	const broken = [];

	for (const relativePath of await existingRepositoryMarkdown()) {
		const source = await readFile(path.join(repoRoot, relativePath), 'utf8');
		for (const target of localLinkTargets(source)) {
			const resolved = path.resolve(repoRoot, path.dirname(relativePath), target);
			try {
				await access(resolved);
			} catch {
				broken.push(`${relativePath} -> ${target}`);
			}
		}
	}

	assert.deepEqual(broken, []);
});

test('project rules own durable development and verification workflows', async () => {
	const rules = await readFile(path.join(repoRoot, '.rules'), 'utf8');
	const required = [
		'## 0. Rule Ownership and Documentation Policy',
		'## 1. Required Analysis Workflow',
		'## 2. Adding or Changing a Feature',
		'## 4. Permissions and Resource Authorization',
		'## 5. API Contracts',
		'## 6. Database Migrations',
		'## 7. Frontend: SvelteKit 3 / Svelte 5',
		'## 9. Security, PDPA, and Logging',
		'## 11. Verification Matrix',
		'### Canonical replacements and data preservation',
		'TODO.md',
		'docs/workflows/specs/',
		'docs/workflows/plans/',
		'contracts/permissions.json',
		'npm run generate:permissions',
		'npm run check:permissions',
		'npm run test:permissions',
		'npm run generate:api-contracts',
		'npm run check:api-contracts',
		'npm run test:api-contracts',
		'podman-compose.yml` is the sole production Compose owner',
		'Persisted legacy data is migration input, not a runtime compatibility requirement.',
		'expand → migrate/backfill → reconcile → switch consumers → contract/cleanup',
		'Legacy runtime compatibility is not a default requirement.',
		'./scripts/pipeline verify --scope auto',
		'git diff --check'
	];

	for (const value of required) {
		assert.ok(rules.includes(value), `.rules must contain: ${value}`);
	}

	const pipeline = await readFile(path.join(repoRoot, 'scripts/pipeline.mjs'), 'utf8');
	const deployment = await readFile(path.join(repoRoot, 'scripts/verify_deployment.sh'), 'utf8');
	assert.match(pipeline, /'--test', 'database_execution_architecture'/);
	assert.match(pipeline, /'--test', 'static_architecture'/);
	for (const command of [
		'bats scripts/tests/installer',
		'shellcheck -x',
		'shfmt -d -i 4 -ci',
		'node --test frontend-school/tests/static/deployment-installer.test.mjs'
	]) {
		assert.ok(deployment.includes(command), `Owned deployment runner must retain: ${command}`);
	}

	const canonicalPolicy = requiredSection(
		rules,
		'### Canonical replacements and data preservation',
		'## 3. Backend: Rust, Axum, SQLx'
	);
	assert.match(canonicalPolicy, /do not silently discard values/);
	assert.match(canonicalPolicy, /owner, exact scope, removal condition, and cleanup step/);
	assert.match(canonicalPolicy, /PDPA requirements/);

	const migrationPolicy = requiredSection(
		rules,
		'## 6. Database Migrations',
		'## 7. Frontend: SvelteKit 3 / Svelte 5'
	);
	assert.match(migrationPolicy, /every database-changing phase/);
	assert.match(migrationPolicy, /blocks both consumer cutover and destructive cleanup/);
	assert.match(migrationPolicy, /never discard or guess data or expose raw rows, PII/);

	const deploymentPolicy = requiredSection(
		rules,
		'## 10. Deployment Constraints',
		'## 11. Verification Matrix'
	);
	assert.match(deploymentPolicy, /approved rollout or rollback window/);
	assert.match(deploymentPolicy, /Record this decision, the compatible schema boundary/);

	const verificationPolicy = requiredSection(
		rules,
		'## 11. Verification Matrix',
		'Static-test ownership:'
	);
	assert.match(
		verificationPolicy,
		/refusal of both consumer cutover and destructive cleanup before evidence is complete/
	);
	assert.match(verificationPolicy, /preventing removed legacy contracts and runtime fallbacks/);
});

test('development rules require candid evidence-based recommendations', async () => {
	const rules = await readFile(path.join(repoRoot, '.rules'), 'utf8');
	const workflow = requiredSection(
		rules,
		'## 1. Required Analysis Workflow',
		'## 2. Adding or Changing a Feature'
	);

	assert.match(workflow, /### Recommendation and decision quality/);
	assert.match(workflow, /evidence-based, candid recommendations/);
	assert.match(workflow, /Do not agree merely[^.]*mirror[^.]*flatter/);
	assert.match(
		workflow,
		/correctness, performance, security, maintainability, operability, and delivery risk/
	);
	assert.match(workflow, /Do not prefer a smaller diff solely[^.]*larger coherent change/);
	assert.match(workflow, /Larger scope is not inherently better/);
	assert.match(workflow, /Avoid speculative rewrites and unrelated refactors/);
	assert.match(workflow, /tradeoffs[^.]*evidence[^.]*migration or rollback[^.]*verification/);
});

test('backend school workspace rules and verification commands are canonical', async () => {
	const [rules, testing, backendReadme] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8'),
		readFile(path.join(repoRoot, 'backend-school/README.md'), 'utf8')
	]);

	for (const source of [rules, testing]) {
		assert.match(source, /cargo check --workspace --all-targets/);
	}
	assert.match(rules, /backend-school\/crates\/school-permissions\/src\/registry\.rs/);
	assert.match(rules, /backend-school\/crates\/school-migrations\/src\/lib\.rs/);
	assert.match(rules, /cohesive owner/i);
	assert.match(rules, /compile-scope/i);
	assert.match(testing, /cargo test -p school-permissions/);
	assert.match(testing, /cargo test -p school-migrations/);
	assert.match(backendReadme, /\[Testing\]\(\.\.\/docs\/TESTING\.md\)/);
	assert.match(testing, /BACKEND_SCHOOL_TEST_BIN=seed_sandbox/);
});

test('canonical docs own the school session and cutover contract', async () => {
	const [rules, testing, operations, podmanSetup, backendReadme, todo] = await Promise.all([
		readFile(path.join(repoRoot, '.rules'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/OPERATIONS.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/PODMAN_SETUP.md'), 'utf8'),
		readFile(path.join(repoRoot, 'backend-school/README.md'), 'utf8'),
		readFile(path.join(repoRoot, 'TODO.md'), 'utf8')
	]);

	assert.match(rules, /AuthenticatedSession/);
	assert.match(rules, /__Host-schoolorbit_session/);
	assert.match(rules, /SESSION_HMAC_KEY/);
	assert.doesNotMatch(rules, /current_user_tenant_context_from_claims/);
	assert.match(testing, /X-CSRF-Token/);
	assert.match(testing, /session-security\.spec\.ts/);
	assert.doesNotMatch(operations, /SCHOOL_ROLLBACK_JWT_SECRET/);
	assert.match(operations, /thirty-day|30-day/i);
	assert.match(podmanSetup, /SESSION_HMAC_KEY/);
	assert.match(backendReadme, /SESSION_HMAC_KEY/);
	assert.doesNotMatch(todo, /\bAUTH-001\b/);

	const auth002 = todo.match(/AUTH-002[\s\S]*?(?=\n- \[[ x]\] \*\*|\n##|$)/)?.[0] ?? '';
	assert.match(auth002, /\/api\/auth\/me\/profile/);
	assert.match(auth002, /default `\/api\/auth\/me` minimization is complete/i);
});

test('operations document owns the coordinated school release contract', async () => {
	const operations = await readFile(path.join(repoRoot, 'docs/OPERATIONS.md'), 'utf8');
	const podmanSetup = await readFile(path.join(repoRoot, 'docs/PODMAN_SETUP.md'), 'utf8');

	assert.match(operations, /deploy-school-release\.yml/);
	assert.match(operations, /frontend-only/);
	assert.match(operations, /backend-only/);
	assert.match(operations, /full release/);
	assert.match(operations, /\/deployment-status/);
	assert.match(operations, /10 seconds/);
	assert.match(operations, /reload/i);
	assert.doesNotMatch(operations, /deploy-backend-school\.yml/);
	assert.doesNotMatch(operations, /deploy-all-schools\.yml/);
	assert.doesNotMatch(operations, /SCHOOL_API_KEEP_MAINTENANCE/);
	assert.match(podmanSetup, /pipeline\.yml/);
});

test('canonical docs own the school-font rollout and lifecycle contract', async () => {
	const [operations, testing] = await Promise.all([
		readFile(path.join(repoRoot, 'docs/OPERATIONS.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8')
	]);

	assert.match(operations, /040_school_font_library\.sql/);
	assert.match(operations, /legacy certificate template fonts must be empty/i);
	assert.match(operations, /school_font[\s\S]*private/i);
	assert.match(operations, /fix forward|fail-forward/i);
	assert.match(operations, /reference-safe|reference count/i);
	assert.match(operations, /reconciler/i);
	assert.match(testing, /--package school-fonts/);
	assert.match(testing, /school-font-library\.spec\.ts/);
	assert.match(testing, /certificate-lifecycle\.spec\.ts/);
	assert.match(testing, /survives campaign purge/i);
});

test('canonical docs own the academic cutover boundaries and unfinished lifecycle work', async () => {
	const [testing, operations, todo] = await Promise.all([
		readFile(path.join(repoRoot, 'docs/TESTING.md'), 'utf8'),
		readFile(path.join(repoRoot, 'docs/OPERATIONS.md'), 'utf8'),
		readFile(path.join(repoRoot, 'TODO.md'), 'utf8')
	]);

	assert.match(testing, /Academic Core migration rehearsal/);
	for (const migration of ['041', '042', '043', '044', '045']) {
		assert.match(testing, new RegExp(`migration_${migration}|through ${migration}`));
	}
	assert.match(testing, /system::handlers::migration::tests/);
	assert.match(testing, /discovery does not equal execution/i);
	assert.match(testing, /PostgreSQL compatibility/i);
	assert.match(testing, /Gradebook and results cutover rehearsal/);
	assert.match(testing, /migration_060/);
	assert.match(testing, /gradebook_results_status/);

	assert.match(operations, /Academic Core Phase B cleanup and rollback boundary/);
	assert.match(operations, /academicCoreCutover[\s\S]*cleanupCompleted/);
	assert.doesNotMatch(operations, /\/internal\/academic-core\/reconcile-all/);
	assert.match(operations, /one-time preflight command[\s\S]*retired/i);
	assert.match(operations, /first accepted\s+write[\s\S]*snapshot rollback boundary/i);
	assert.match(operations, /after the first\s+write[\s\S]*do not deploy the old app/i);
	assert.match(operations, /Gradebook and results cutover/);
	assert.match(operations, /gradebookResultsCutover[\s\S]*cutoverCompleted/);

	const sch002 = todo.match(/SCH-002[\s\S]*?(?=\n- \[[ x]\] \*\*|\n##|$)/)?.[0] ?? '';
	assert.match(sch002, /completed Gradebook/);
	assert.match(sch002, /term close\/reopen/);
	assert.match(sch002, /GPA\/GPAX/);
	assert.match(sch002, /annual closure/);
	assert.match(sch002, /promotion exceptions/);
	assert.match(sch002, /Thai academic documents/);
	assert.doesNotMatch(sch002, /still owns Gradebook\/results/);
});

test('development rules own route data loading and navigation performance', async () => {
	const rules = await readFile(path.join(repoRoot, '.rules'), 'utf8');

	assert.match(rules, /### Route data loading and navigation performance/);
	assert.match(rules, /\+page\.ts.*\+layout\.ts[\s\S]*primary route data/);
	assert.match(rules, /load event's `fetch`/);
	assert.match(rules, /academic context in menu destinations/);
	assert.match(
		rules,
		/Resolve required academic year and term before normal menu preload and navigation/
	);
	assert.match(rules, /URL repair is a fallback for direct, stale, or external links/);
	assert.match(rules, /independently renderable UI region/);
	assert.match(rules, /route-wide `\/page-view`/);
	assert.match(rules, /typed in-flight/);
	assert.match(rules, /real data dependency/);
	assert.match(rules, /visible independent region reads[\s\S]*concurrently/);
	assert.match(rules, /refreshAll\(\)/);
	assert.match(rules, /cache[\s\S]*tenant[\s\S]*invalidation/);
});

test('development rules require efficient measured SQL reads', async () => {
	const rules = await readFile(path.join(repoRoot, '.rules'), 'utf8');

	assert.match(rules, /minimize database round trips/);
	assert.match(rules, /N\+1/);
	assert.match(rules, /set-based/);
	assert.match(rules, /tenant pool capacity/);
	assert.match(rules, /EXPLAIN \(ANALYZE, BUFFERS\)/);
});
