import { expect, test, type Route } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { decodePDFRawStream, PDFArray, PDFDocument, PDFRawStream } from 'pdf-lib';
import type {
	SupervisionObservation,
	SupervisionObservationReview,
	SupervisionTeacherStatusRow,
	SupervisionTemplateItem
} from '../../src/lib/api/supervision';
import {
	firstCycle,
	id,
	mock,
	navigate,
	path,
	savedPeriod,
	nextYear,
	templateId,
	year
} from './fixtures/supervision-route-data';

test.use({ serviceWorkers: 'block', colorScheme: 'dark', viewport: { width: 390, height: 888 } });

const resource = `/api/supervision/observations/${id(30)}`;
const reviewPath = `${resource}/review`;
const mine = `${path('mine')}&academicTermId=${id(8)}`;
const observedAt = '2026-11-24T03:20:00Z';
const schoolLogo = id(900);
const ownPermissions = ['supervision.request.own', 'supervision.read.own'];

function reply(route: Route, data: unknown, status = 200) {
	return route.fulfill({
		status,
		contentType: 'application/json',
		body: JSON.stringify(status < 400 ? { success: true, data } : { success: false, error: data })
	});
}

function reviewFor(observation: SupervisionObservation): SupervisionObservationReview {
	const metadata = { createdAt: observedAt, updatedAt: observedAt };
	const section = {
		id: id(300),
		templateId,
		title: 'การจัดกิจกรรมการเรียนรู้',
		sortOrder: 1,
		...metadata
	};
	const ratings: SupervisionTemplateItem[] = Array.from({ length: 29 }, (_, index) => ({
		id: id(400 + index),
		sectionId: section.id,
		label: index === 0 ? 'อธิบายวิธีแก้สมการ' : `คำถามประเมินรายการ ${index + 1}`,
		itemType: 'rating',
		required: index !== 28,
		sortOrder: index + 1,
		...metadata
	}));
	const note: SupervisionTemplateItem = {
		...ratings[0],
		id: id(599),
		itemType: 'text',
		required: false,
		sortOrder: 30,
		label: 'ความคิดเห็นและข้อเสนอแนะ'
	};
	const evaluatorResults = [5, 4].map((rating, index) => ({
		evaluatorId: id(601 + index),
		evaluatorUserId: id(701 + index),
		evaluatorDisplayName: ['ผู้นิเทศหนึ่ง', 'ผู้นิเทศสอง'][index],
		roleLabel: 'ครูพี่เลี้ยง',
		status: 'submitted' as const,
		averageRating: rating,
		responses: [
			...ratings.slice(0, -1).map((item, row) => ({
				templateItemId: item.id,
				ratingScore: row === 0 ? rating : 5
			})),
			{
				templateItemId: note.id,
				textResponse:
					index === 0
						? [
								'ให้ฝึกใช้คำถามปลายเปิด',
								...Array.from(
									{ length: 28 },
									() =>
										'ทดลองใช้คำถามที่เปิดโอกาสให้ผู้เรียนอธิบายวิธีคิดด้วยภาษาของตนเองและยกตัวอย่างก่อนสรุปบทเรียน'
								),
								'จบข้อเสนอแนะ'
							].join('\n\n')
						: 'ชวนผู้เรียนอธิบายเหตุผล'
			}
		]
	}));
	return {
		observation: {
			...observation,
			actions: [
				{
					id: id(39),
					observationId: observation.id,
					actorUserId: observation.observedUserId,
					actionKind: 'acknowledged_with_comment',
					createdAt: '2026-11-25T08:45:00Z',
					comment: 'รับทราบและจะปรับบทเรียน'
				}
			],
			periods: [
				savedPeriod({
					id: id(72),
					position: 2,
					observedAt: '2026-11-24T04:10:00Z',
					endsAt: '2026-11-24T05:00:00Z',
					lessonSnapshot: { subjectName: 'คณิตศาสตร์เพิ่มเติม', periodLabel: 'คาบ 4' }
				}),
				savedPeriod({
					id: id(71),
					position: 1,
					observedAt,
					endsAt: '2026-11-24T04:10:00Z',
					lessonSnapshot: {
						subjectName: 'คณิตศาสตร์พื้นฐาน',
						classroomLabel: 'ม.3/1',
						periodLabel: 'คาบ 3'
					}
				})
			]
		},
		template: {
			id: templateId,
			title: 'แบบประเมินตัวอย่าง',
			ratingMin: 1,
			ratingMax: 5,
			sections: [{ ...section, items: [note, ...ratings.toReversed()] }],
			steps: [],
			status: 'active',
			...metadata
		},
		evaluatorResults,
		itemSummaries: ratings.slice(0, -1).map((item, index) => ({
			templateItemId: item.id,
			averageRating: index === 0 ? 4.5 : 5,
			responseCount: 2
		})),
		averageRating: 4.98
	};
}

async function verifyReport(pdfPath: string) {
	const pdf = await PDFDocument.load(readFileSync(pdfPath));
	expect(pdf.getPageCount()).toBeGreaterThan(1);
	const operators = pdf.getPages().map((page) => {
		const contents = page.node.Contents();
		const streams = contents instanceof PDFArray ? contents.asArray() : [contents];
		expect(page.getWidth()).toBeCloseTo(595.28, 1);
		expect(page.getHeight()).toBeCloseTo(841.89, 1);
		return streams
			.map((entry) => {
				if (!entry) throw new Error('Missing downloaded PDF content');
				const stream = pdf.context.lookup(entry);
				if (!(stream instanceof PDFRawStream)) throw new Error('Expected a PDF content stream');
				return Buffer.from(decodePDFRawStream(stream).decode()).toString();
			})
			.join('\n');
	});
	const tick = /2\.8 6\.05 m\s+5\.25 8\.55 l\s+10\.25 3\.05 l/gu;
	expect(operators.join('\n')).toMatch(tick);
	const text = execFileSync('pdftotext', ['-layout', pdfPath, '-'], { encoding: 'utf8' });
	const plain = text.replace(/[\s\u200b]/gu, '');
	for (const label of [
		'แบบนิเทศการจัดการเรียนรู้',
		'โรงเรียนตัวอย่าง',
		'ปีการศึกษา2569',
		'ภาคเรียนที่1',
		'คณิตศาสตร์พื้นฐาน',
		'คณิตศาสตร์เพิ่มเติม',
		'10:20–11:10',
		'11:10–12:00',
		'ระดับคุณภาพ',
		'4.50',
		'139.50/145',
		'96.21%',
		'ผู้นิเทศหนึ่ง',
		'ผู้นิเทศสอง',
		'ให้ฝึกใช้คำถามปลายเปิด',
		'จบข้อเสนอแนะ',
		'ชวนผู้เรียนอธิบายเหตุผล',
		'รับทราบและจะปรับบทเรียน',
		'ลงชื่อ'
	])
		expect(plain).toContain(label);
	expect(plain.indexOf('คณิตศาสตร์พื้นฐาน')).toBeLessThan(plain.indexOf('คณิตศาสตร์เพิ่มเติม'));
	expect(plain.indexOf('อธิบายวิธีแก้สมการ')).toBeLessThan(plain.indexOf('คำถามประเมินรายการ2'));
	const rubricPages = text.split('\f').filter((page) => page.includes('คำถามประเมินรายการ'));
	expect(rubricPages.length).toBeGreaterThan(1);
	for (const rubric of rubricPages) expect(rubric).toContain('หัวข้อการประเมิน');
	for (const [index, sheet] of text.split('\f').slice(0, pdf.getPageCount()).entries()) {
		const scoreCount = sheet
			.split('\n')
			.filter((line) =>
				/^\s*(?:คำถามประเมินรายการ \d+|อธิบายวิธีแก้สมการ)\s+(?:4\.00|5\.00)\s*$/u.test(line)
			).length;
		const qualityMark = sheet.includes('90% ขึ้นไป = ดีมาก') ? 1 : 0;
		expect(Array.from(operators[index].matchAll(tick))).toHaveLength(scoreCount + qualityMark);
		if (qualityMark) expect(sheet).toContain('เกณฑ์สรุประดับคุณภาพ');
	}
	const fonts = execFileSync('pdffonts', [pdfPath], { encoding: 'utf8' });
	expect(fonts).toMatch(/THSarabunNew/);
}

test('Mine exposes the summary and retryable portrait PDF only after acknowledgement', async ({
	page
}, testInfo) => {
	const api = await mock(page, {
		term: true,
		observationStatus: 'published',
		canManage: false,
		permissions: ownPermissions
	});
	let reads = 0;
	let logoRequests = 0;
	let release = () => {};
	const renderGate = new Promise<void>((resolve) => {
		release = resolve;
	});
	await page.route(`**${reviewPath}`, async (route) => {
		reads++;
		if (reads === 2) return reply(route, reviewFor({ ...api.observation(), status: 'published' }));
		if (reads === 3) await renderGate;
		return reply(route, reviewFor(api.observation()));
	});
	await page.route('**/api/school/public', (route) =>
		reply(route, { schoolName: 'ตัวอย่าง', logoFileId: schoolLogo })
	);
	await page.route(`**/api/public/files/${schoolLogo}/delivery`, (route) =>
		reply(route, { url: 'https://public-files.example.test/crest.png' })
	);
	await page.route('https://public-files.example.test/crest.png', (route) => {
		logoRequests++;
		return route.fulfill({
			contentType: 'image/png',
			headers: { 'access-control-allow-origin': '*' },
			body: readFileSync(new URL('../../static/notification-badge.png', import.meta.url))
		});
	});

	await page.goto(mine);
	const own = page.locator('[data-supervision-own-list]');
	const summary = own.getByRole('link', { name: 'ดูข้อมูลสรุป', exact: true });
	const download = own.getByRole('button', { name: 'ดาวน์โหลด PDF', exact: true });
	await expect(own.getByRole('button', { name: 'รับทราบผล', exact: true })).toBeVisible();
	await expect(summary).toHaveCount(0);
	await expect(download).toHaveCount(0);
	expect(reads).toBe(0);
	await own.getByRole('button', { name: 'รับทราบผล', exact: true }).click();
	await page.getByRole('button', { name: 'ยืนยันรับทราบ' }).click();
	await expect(summary).toBeVisible();
	await expect(download).toBeVisible();

	await summary.click();
	const results = page.getByTestId('supervision-review');
	await expect(results).toContainText('96.21%');
	await expect(results).toContainText('4.50');
	await expect(results).toContainText('รับทราบและจะปรับบทเรียน');
	await expect(results.getByRole('button', { name: 'ดาวน์โหลด PDF', exact: true })).toBeVisible();
	await expect(page.getByRole('link', { name: 'นิเทศของฉัน', exact: true })).toHaveAttribute(
		'href',
		/academicTermId=/
	);
	await page.getByRole('link', { name: 'นิเทศของฉัน', exact: true }).click();
	await download.click();
	await expect(own.getByRole('alert')).toContainText('ผลนิเทศที่เสร็จสิ้น');
	expect(logoRequests).toBe(0);

	const delivered = page.waitForEvent('download');
	await download.click();
	await expect(own.getByRole('button', { name: 'กำลังเตรียม PDF…' })).toBeDisabled();
	await expect.poll(() => reads).toBe(3);
	release();
	const file = await delivered;
	expect(file.suggestedFilename()).toMatch(/\.pdf$/);
	const pdfPath = testInfo.outputPath('teaching-supervision-example.pdf');
	await file.saveAs(pdfPath);
	await verifyReport(pdfPath);
	expect(logoRequests).toBe(1);
	expect(api.writes).toEqual([`POST ${resource}/acknowledge`]);
});

test('Overview reaches completed and legacy reports behind a newer pending booking', async ({
	page
}) => {
	await page.setViewportSize({ width: 1440, height: 920 });
	await page.emulateMedia({ colorScheme: 'light' });
	const api = await mock(page, { term: true, observationStatus: 'acknowledged' });
	const latest: SupervisionTeacherStatusRow = {
		teacherId: id(20),
		teacherDisplayName: 'ครู ในคิว',
		organizationUnitNames: [],
		evaluatorNames: [],
		nextStepLabel: 'รออนุมัติ',
		observationId: id(46),
		status: 'requested'
	};
	const reportRows = [
		latest,
		{
			...latest,
			teacherId: id(22),
			teacherDisplayName: 'ครู เสร็จแล้ว',
			observationId: id(44),
			status: 'completed'
		}
	];
	await page.route(`**/api/supervision/reports/cycles/${firstCycle}/teacher-status`, (route) =>
		reply(route, { items: reportRows })
	);
	const historyQueries: URLSearchParams[] = [];
	let failHistory = true;
	await page.route(
		(url) => url.pathname === '/api/supervision/observations' && url.searchParams.has('status'),
		(route) => {
			const params = new URL(route.request().url()).searchParams;
			historyQueries.push(params);
			if (failHistory && params.get('status') === 'acknowledged') {
				failHistory = false;
				return reply(route, 'ลองใหม่', 503);
			}
			const base = api.observation();
			return reply(route, {
				items: [
					{
						...base,
						id: params.get('status') === 'completed' ? id(34) : base.id,
						status: params.get('status'),
						periods: [
							savedPeriod({
								lessonSnapshot: {
									subjectName:
										params.get('status') === 'completed' ? 'รายงานปัจจุบัน' : 'รายงานเดิม'
								}
							})
						]
					},
					{
						...base,
						id: id(35),
						observedUserId: id(99),
						periods: [savedPeriod({ lessonSnapshot: { subjectName: 'วิชาที่อยู่นอกขอบเขตแถว' } })]
					}
				]
			});
		}
	);
	await page.goto(`${path('overview', year, firstCycle)}&academicTermId=${id(8)}`);
	const pending = page.getByRole('row', { name: /ครู ในคิว/ });
	const complete = page.getByRole('row', { name: /ครู เสร็จแล้ว/ });
	await expect(complete.getByRole('link', { name: 'ดูข้อมูลสรุป' })).toBeVisible();
	await expect(complete.getByRole('button', { name: 'ดาวน์โหลด PDF' })).toBeVisible();
	await expect(pending.getByRole('button', { name: 'ดาวน์โหลด PDF' })).toHaveCount(0);
	expect(historyQueries).toHaveLength(0);
	await pending.getByRole('button', { name: 'ผลนิเทศที่ผ่านมา' }).click();
	const history = page.getByRole('dialog', { name: 'ผลนิเทศที่ผ่านมา' });
	await expect(history.getByText('โหลดประวัติผลนิเทศไม่สำเร็จ')).toBeVisible();
	await history.getByRole('button', { name: 'ลองใหม่' }).click();
	await expect(history.getByText('รายงานปัจจุบัน')).toBeVisible();
	await expect(history.getByText('รายงานเดิม')).toBeVisible();
	await expect(history.getByText('วิชาที่อยู่นอกขอบเขตแถว')).toHaveCount(0);
	for (const params of historyQueries) {
		expect(params.get('cycleId')).toBe(firstCycle);
		expect(params.get('academicYearId')).toBe(year);
		expect(params.get('academicTermId')).toBe(id(8));
	}
	await history
		.getByRole('listitem')
		.filter({ hasText: 'รายงานเดิม' })
		.getByRole('link', { name: 'ดูข้อมูลสรุป' })
		.click();
	await expect(page.getByTestId('supervision-review')).toContainText(
		'หัวข้อ rubric ที่โหลดเมื่อเปิด'
	);
	const back = page.getByRole('link', { name: 'ภาพรวมนิเทศการสอน', exact: true });
	await expect(back).toHaveAttribute('href', new RegExp(`cycleId=${firstCycle}`));
	await back.click();
	await expect(pending).toBeVisible();
	expect(api.writes).toEqual([]);
});

test('a pending PDF is abandoned when the workspace owner changes', async ({ page }) => {
	const api = await mock(page, {
		term: true,
		observationStatus: 'completed',
		canManage: false,
		permissions: ownPermissions
	});
	let resolveRequest = () => {};
	let release = () => {};
	const requested = new Promise<void>((resolve) => {
		resolveRequest = resolve;
	});
	const held = new Promise<void>((resolve) => {
		release = resolve;
	});
	let downloads = 0;
	page.on('download', () => downloads++);
	await page.route(`**${reviewPath}`, async (route) => {
		resolveRequest();
		await held;
		await reply(route, reviewFor(api.observation())).catch(() => {
			/* Browser cancelled the superseded fetch. */
		});
	});
	await page.goto(mine);
	await page.getByRole('button', { name: 'ดาวน์โหลด PDF' }).click();
	await requested;
	const failed = page.waitForEvent(
		'requestfailed',
		(request) => new URL(request.url()).pathname === reviewPath
	);
	await navigate(page, path('mine', nextYear));
	await expect(page).toHaveURL(new RegExp(nextYear));
	await failed;
	release();
	await expect(page.getByRole('button', { name: 'กำลังเตรียม PDF…' })).toHaveCount(0);
	expect(downloads).toBe(0);
});

test('completed summaries clear old review data and close when their link intent is removed', async ({
	page
}) => {
	const api = await mock(page, { term: true, observationStatus: 'completed' });
	const detail = `${path(id(30))}&academicTermId=${id(8)}`;
	const linkedDetail = `${detail}&result=summary&from=mine`;
	let reads = 0;
	let releaseDenied = () => {};
	let releaseRemoved = () => {};
	const denied = new Promise<void>((resolve) => {
		releaseDenied = resolve;
	});
	const removed = new Promise<void>((resolve) => {
		releaseRemoved = resolve;
	});
	await page.route(`**${reviewPath}`, async (route) => {
		reads++;
		if (reads === 2) {
			await denied;
			return reply(route, 'หมดสิทธิ์อ่านผลประเมิน', 403);
		}
		if (reads === 3) return reply(route, reviewFor({ ...api.observation(), status: 'published' }));
		if (reads === 4) await removed;
		await reply(route, reviewFor(api.observation())).catch(() => {
			/* Browser cancelled the superseded review. */
		});
	});
	await page.goto(linkedDetail);
	const results = page.getByTestId('supervision-review');
	const oldComment = results.getByText('รับทราบและจะปรับบทเรียน', { exact: true });
	await expect(oldComment).toBeVisible();
	await results.getByRole('button', { name: 'ปิดผลรายข้อ' }).click();
	await results.getByRole('button', { name: 'ดูข้อมูลสรุป' }).click();
	await expect.poll(() => reads).toBe(2);
	await expect(results).toHaveAttribute('aria-busy', 'true');
	await expect(oldComment).toHaveCount(0);
	releaseDenied();
	await expect(results.getByText('หมดสิทธิ์อ่านผลประเมิน')).toBeVisible();
	await expect(oldComment).toHaveCount(0);
	await results.getByRole('button', { name: 'โหลดผลอีกครั้ง' }).click();
	await expect(results.getByText('ไม่สามารถเข้าถึงผลประเมินรายการนี้ได้')).toBeVisible();
	await expect(oldComment).toHaveCount(0);

	await navigate(page, detail);
	await navigate(page, linkedDetail);
	await expect.poll(() => reads).toBe(4);
	const failed = page.waitForEvent(
		'requestfailed',
		(request) => new URL(request.url()).pathname === reviewPath
	);
	await navigate(page, detail);
	await failed;
	releaseRemoved();
	await expect(results).toHaveAttribute('aria-busy', 'false');
	await expect(results.getByRole('button', { name: 'ดูข้อมูลสรุป' })).toBeVisible();
	await expect(oldComment).toHaveCount(0);
});
