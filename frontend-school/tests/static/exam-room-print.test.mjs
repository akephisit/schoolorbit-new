import assert from 'node:assert/strict';
import { readdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import {
	admitCardsPrintDocument,
	escapeHtml,
	examRoomPrintDocument
} from '../../src/lib/admission/exam-room-print.ts';

// Applicant-controlled values reach these documents from the public admission form.
const payload = `<img src=x onerror="alert('x')"><script>alert(1)</script>&`;
const escaped =
	'&lt;img src=x onerror=&quot;alert(&#39;x&#39;)&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;&amp;';

const group = {
	examRoomId: 'room-1',
	roomName: `ห้อง ${payload}`,
	buildingName: `อาคาร ${payload}`,
	capacity: 30,
	seats: [
		{
			seatNumber: 1,
			examId: `E-${payload}`,
			applicationId: 'app-1',
			applicationNumber: 'A-1',
			fullName: `ด.ช.${payload}`,
			nationalId: `ID-${payload}`,
			trackName: `สาย ${payload}`
		},
		{
			seatNumber: 2,
			applicationId: 'app-2',
			applicationNumber: 'A-2',
			fullName: 'ด.ญ.ทดสอบ',
			nationalId: 'ID-2'
		}
	]
};

function scriptCount(html) {
	return html.match(/<script/g)?.length ?? 0;
}

test('escapeHtml neutralizes every HTML metacharacter and missing values', () => {
	assert.equal(escapeHtml(payload), escaped);
	assert.equal(escapeHtml(undefined), '');
	assert.equal(escapeHtml(null), '');
	assert.equal(escapeHtml(12), '12');
});

test('room print document escapes applicant, room and round values', () => {
	const html = examRoomPrintDocument(`รอบ ${payload}`, group);
	assert.doesNotMatch(html, /<img/);
	assert.equal(scriptCount(html), 1, 'only the fixed print script remains executable');
	for (const value of [
		`<h2>รอบ ${escaped}</h2>`,
		`<title>รายชื่อ ห้อง ${escaped}</title>`,
		`<strong>ห้อง ${escaped}</strong> (อาคาร ${escaped})`,
		`<td>E-${escaped}</td>`,
		`<td>ด.ช.${escaped}</td>`,
		`<td>ID-${escaped}</td>`,
		`<td>สาย ${escaped}</td>`,
		'<td>A-2</td>',
		'รวม 2 คน'
	]) {
		assert.ok(html.includes(value), value);
	}
});

test('admit cards escape applicant, room, round and date values', () => {
	const html = admitCardsPrintDocument(`รอบ ${payload}`, `วัน ${payload}`, [group]);
	assert.doesNotMatch(html, /<img/);
	assert.equal(scriptCount(html), 1, 'only the fixed print script remains executable');
	for (const value of [
		`margin-bottom:10px">รอบ ${escaped}</div>`,
		`font-weight:600">ด.ช.${escaped}</td>`,
		`font-size:15px">E-${escaped}</td>`,
		`font-weight:600">สาย ${escaped}</td>`,
		`font-weight:600">ห้อง ${escaped}</td>`,
		`<td>วัน ${escaped}</td>`,
		'font-weight:600">-</td>'
	]) {
		assert.ok(html.includes(value), value);
	}
});

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const repoRoot = path.resolve(projectRoot, '..');

async function sourceFiles(directory) {
	const files = [];
	for (const entry of await readdir(directory, { withFileTypes: true })) {
		const full = path.join(directory, entry.name);
		if (entry.isDirectory()) files.push(...(await sourceFiles(full)));
		else if (/\.(?:svelte|ts|js)$/.test(entry.name)) files.push(full);
	}
	return files;
}

// Any API that parses a string as HTML. Bracket access and `+=` are matched too.
const RAW_HTML_SINK =
	/\{@html|\b(?:inner|outer)HTML\b|insertAdjacentHTML|setHTMLUnsafe|createContextualFragment|\bsrcdoc\b|parseFromString\s*\([^)]*text\/html|\[\s*['"`]write(?:ln)?['"`]\s*\]/;
// Every `.write(` call site, including aliased or line-split receivers, must be one of these
// exact statements: the two escaped print documents, or binary file-transfer stream writes.
const ALLOWED_WRITES = new Map([
	[
		'frontend-school/src/routes/(app)/staff/academic/admission/[id]/exam-rooms/+page.svelte',
		[
			'w.document.write(examRoomPrintDocument(round?.name, group));',
			'w.document.write(admitCardsPrintDocument(round?.name, examDate, seatGroups));'
		]
	],
	[
		'frontend-school/src/lib/tools/file-transfer-storage.ts',
		[
			'await this.manifest!.write(record);',
			'await this.offsets!.write(offset);',
			'await stream.write(bytes);'
		]
	]
]);

test('raw HTML sinks only receive the escaped exam-room print documents', async () => {
	const violations = [];
	const files = [
		...(await sourceFiles(path.join(repoRoot, 'frontend-school/src'))),
		...(await sourceFiles(path.join(repoRoot, 'frontend-admin/src')))
	];
	for (const file of files) {
		const source = await readFile(file, 'utf8');
		const relative = path.relative(repoRoot, file).split(path.sep).join('/');
		if (RAW_HTML_SINK.test(source)) violations.push(`${relative}: raw HTML sink`);
		const allowed = ALLOWED_WRITES.get(relative) ?? [];
		const lines = source.split('\n');
		for (const match of source.matchAll(/\.\s*write(?:ln)?\s*\(/g)) {
			const line = source.slice(0, match.index).split('\n').length - 1;
			// A receiver split across lines puts `.write(` at the start of the next line.
			const statement = lines.slice(Math.max(0, line - 1), line + 1).map((text) => text.trim());
			if (!allowed.includes(statement[statement.length - 1])) {
				violations.push(`${relative}:${line + 1}: ${statement.join(' ')}`);
			}
		}
	}
	assert.deepEqual(violations, []);
});

test('every value interpolated into the print documents is escaped', async () => {
	const source = await readFile(
		path.join(projectRoot, 'src/lib/admission/exam-room-print.ts'),
		'utf8'
	);
	// Composed fragments are built from escaped values; the seat count is a number.
	const composed = new Set([
		'rows',
		'cards',
		'building',
		'PRINT_ON_LOAD',
		'group.seats.length',
		"'script'"
	]);
	const unescaped = [...source.matchAll(/\$\{([^}]*)\}/g)]
		.map((match) => match[1].trim())
		.filter((value) => !value.startsWith('escapeHtml(') && !composed.has(value));
	assert.deepEqual(unescaped, []);
});
