import { expect, test } from '@playwright/test';
import type { MenuGroup } from '../../src/lib/api/menu';
import type { SupervisionCalendarEntry } from '../../src/lib/api/supervision';
import {
	firstCycle,
	id,
	mock,
	path,
	supervisionRoot,
	year
} from './fixtures/supervision-route-data';

test.use({ serviceWorkers: 'block' });

const calendarApiPath = '/api/supervision/calendar';
const term = id(8);
const observedDate = '2026-10-01';
const supervisionMenuItem = {
	id: 'supervision',
	code: 'supervision',
	name: 'นิเทศการสอน',
	path: supervisionRoot,
	icon: 'ClipboardCheck'
};

function supervisionMenu(items = [supervisionMenuItem]): MenuGroup[] {
	return [
		{
			code: 'academic_supervision',
			name: 'นิเทศการสอน',
			icon: 'ClipboardCheck',
			workspaceCode: 'academic',
			workspaceName: 'วิชาการ',
			workspaceIcon: 'School',
			workspaceOrder: 1,
			displayOrder: 1,
			items
		}
	];
}

function booking(
	value: number,
	status: SupervisionCalendarEntry['status'],
	observedDisplayName: string,
	date = observedDate,
	[start, end] = ['01:30', '02:20']
): SupervisionCalendarEntry {
	return {
		id: id(value),
		cycleId: firstCycle,
		cycleTitle: 'รอบสังเกตการสอน',
		observedDisplayName,
		status,
		evaluatorDisplayNames: status === 'confirmed' ? ['ครู ผู้ประเมิน'] : [],
		periods: [
			{
				id: id(value + 10),
				position: 1,
				observedAt: `${date}T${start}:00Z`,
				endsAt: `${date}T${end}:00Z`,
				periodLabel: 'คาบ 1'
			}
		]
	};
}

test.beforeEach(async ({ page }) => {
	await page.clock.setFixedTime(new Date('2026-10-01T02:00:00Z'));
	await page.route('https://fonts.googleapis.com/**', (route) =>
		route.fulfill({ contentType: 'text/css', body: '' })
	);
});

test('staff without grants can discover the calendar and read only the selected academic schedule', async ({
	page
}) => {
	const api = await mock(page, {
		permissions: [],
		term: true,
		denyStaffContext: true,
		menuGroups: supervisionMenu()
	});
	const reads: URL[] = [];
	await page.route(
		(url) => url.pathname === calendarApiPath,
		async (route) => {
			expect(route.request().method()).toBe('GET');
			const url = new URL(route.request().url());
			reads.push(url);
			const items = url.searchParams.has('academicTermId')
				? [booking(31, 'confirmed', 'ครู เฉพาะภาคเรียน')]
				: [booking(32, 'confirmed', 'ครู ยืนยันนัด'), booking(33, 'requested', 'ครู รออนุมัติ')];
			await route.fulfill({ json: { success: true, data: { items } } });
		}
	);

	await page.goto('/staff/profile');
	const sidebar = page.locator('aside');
	await sidebar.getByRole('button', { name: 'นิเทศการสอน', exact: true }).click();
	const hubLink = sidebar.getByRole('link', { name: 'นิเทศการสอน', exact: true });
	await expect(hubLink).toBeVisible();
	await hubLink.click();
	const hub = page.getByTestId('supervision-hub');
	const calendarLink = hub.getByRole('link', { name: 'ปฏิทินนิเทศ', exact: true });
	await expect(hub.getByRole('link')).toHaveCount(1);
	await expect(calendarLink).toHaveAttribute('href', path('calendar'));
	await expect(calendarLink).toHaveAttribute('data-sveltekit-preload-data', 'false');
	await calendarLink.hover();
	expect(reads).toHaveLength(0);
	await page.setViewportSize({ width: 390, height: 900 });
	await calendarLink.click();

	const body = page.getByTestId('supervision-calendar-schedule');
	const dialog = page.getByRole('dialog', { name: /^นัดนิเทศ/ });
	const observedDay = body.locator(`[data-calendar-date="${observedDate}"]`);
	const emptyDay = body.locator('[data-calendar-date="2026-10-02"]');
	const nav = page.getByTestId('supervision-workflow-nav');
	await expect(page.getByRole('heading', { name: 'ปฏิทินนิเทศ', exact: true })).toBeVisible();
	await expect(nav.getByRole('link')).toHaveCount(1);
	await expect(nav.getByRole('link', { name: 'หน้าหลักนิเทศการสอน' })).toHaveAttribute(
		'href',
		path('')
	);
	await expect(body.getByText('ครู ยืนยันนัด', { exact: true })).toBeVisible();
	await expect(body.getByText('ครู รออนุมัติ', { exact: true })).toBeVisible();
	await expect(observedDay).toHaveAttribute('aria-pressed', 'true');
	await expect(observedDay).toHaveAttribute('aria-haspopup', 'dialog');
	await expect(body.getByRole('region')).toHaveCount(0);
	await expect(dialog).toHaveCount(0);
	expect(reads).toHaveLength(1);
	expect(Object.fromEntries(reads[0].searchParams)).toEqual({
		academicYearId: year,
		fromDate: '2026-09-27',
		toDate: '2026-11-07'
	});
	expect(api.reads.filter((read) => read === '/api/public/academic-context/options')).toHaveLength(
		1
	);

	await emptyDay.click();
	await expect(emptyDay).toHaveAttribute('aria-pressed', 'true');
	await expect(emptyDay).not.toHaveAttribute('aria-haspopup', 'dialog');
	await expect(body.getByRole('region')).toHaveCount(0);
	await expect(dialog).toHaveCount(0);
	await page.getByRole('button', { name: 'วันนี้', exact: true }).click();
	await expect(observedDay).toHaveAttribute('aria-pressed', 'true');
	await expect(dialog).toHaveCount(0);

	await observedDay.click();
	await expect(dialog.getByText('ครู ยืนยันนัด', { exact: true })).toBeVisible();
	await expect(dialog.getByText('ครู รออนุมัติ', { exact: true })).toBeVisible();
	await expect(dialog.getByText('08:30–09:20 น.').first()).toBeVisible();
	await expect(dialog.getByText('ครู ผู้ประเมิน', { exact: true })).toBeVisible();
	await expect(dialog.getByText('รอบสังเกตการสอน', { exact: true }).first()).toBeVisible();
	await expect(dialog.getByText('ยืนยันแล้ว', { exact: true })).toBeVisible();
	await expect(dialog.getByText('รออนุมัติคำขอ', { exact: true })).toBeVisible();
	await expect(dialog.getByRole('link')).toHaveCount(0);
	await expect(dialog.getByRole('button')).toHaveCount(1);
	await dialog.getByRole('button', { name: 'ปิดรายละเอียดนัดนิเทศ' }).click();
	await expect(dialog).toHaveCount(0);
	await expect(observedDay).toBeFocused();
	expect(reads).toHaveLength(1);

	await page.getByTestId('academic-context-mobile-trigger').click();
	await page.getByLabel('เลือกภาคเรียน (มือถือ)', { exact: true }).click();
	await page.getByRole('option', { name: /ภาคเรียนที่ 1/ }).click();
	await expect(page).toHaveURL(`${path('calendar')}&academicTermId=${term}`);
	await expect(body.getByText('ครู เฉพาะภาคเรียน', { exact: true })).toBeVisible();
	await expect(body.getByText('ครู ยืนยันนัด', { exact: true })).toHaveCount(0);
	await expect(dialog).toHaveCount(0);
	await observedDay.click();
	await expect(dialog.getByText('ครู เฉพาะภาคเรียน', { exact: true })).toBeVisible();
	await expect(dialog.getByText('ครู ยืนยันนัด', { exact: true })).toHaveCount(0);
	await dialog.getByRole('button', { name: 'ปิดรายละเอียดนัดนิเทศ' }).click();
	expect(reads).toHaveLength(2);
	expect(Object.fromEntries(reads[1].searchParams)).toEqual({
		academicYearId: year,
		academicTermId: term,
		fromDate: '2026-09-27',
		toDate: '2026-11-07'
	});
	await expect(nav.getByRole('link', { name: 'หน้าหลักนิเทศการสอน' })).toHaveAttribute(
		'href',
		`${path('')}&academicTermId=${term}`
	);

	await page.goto(path(id(31)));
	await expect(page).toHaveURL(/\/403\?/);
	expect(api.reads.filter((read) => read.startsWith('/api/supervision/'))).toEqual([]);
	expect(api.writes.filter((write) => write.includes('/api/supervision/'))).toEqual([]);
});

for (const width of [320, 1440]) {
	test.describe(`staff calendar at ${width}px`, () => {
		test.use({ viewport: { width, height: width === 320 ? 490 : 860 }, hasTouch: width === 320 });

		test('shows every teacher and time on their calendar date before selecting it', async ({
			page
		}, testInfo) => {
			await mock(page, { permissions: [], term: true });
			const busyDate = '2026-10-02';
			const otherDate = '2026-10-03';
			const longName = 'ครู ปภัสสร วัฒนานันทวงศ์สิริวรเกียรติกุลทดสอบชื่อยาว';
			const split = booking(43, 'confirmed', 'ครู ณัฐวุฒิ', busyDate, ['03:15', '04:05']);
			split.periods.push({
				id: id(63),
				position: 2,
				observedAt: `${busyDate}T06:00:00Z`,
				endsAt: `${busyDate}T06:50:00Z`,
				periodLabel: 'คาบ 5'
			});
			const items = [
				booking(45, 'confirmed', 'ครู พิมพ์ชนก', busyDate, ['07:30', '08:20']),
				booking(42, 'requested', longName, busyDate, ['02:30', '03:10']),
				booking(46, 'confirmed', 'ครู ชลธิชา', otherDate, ['04:30', '05:20']),
				booking(41, 'confirmed', 'ครู มานะ', busyDate, ['01:30', '02:20']),
				booking(44, 'requested', 'ครู สุรีย์', busyDate, ['05:10', '06:00']),
				split
			];
			await page.route(
				(url) => url.pathname === calendarApiPath,
				(route) => route.fulfill({ json: { success: true, data: { items } } })
			);
			await page.goto(`${path('calendar')}&academicTermId=${term}`);

			const schedule = page.getByTestId('supervision-calendar-schedule');
			const busyDay = schedule.locator(`[data-supervision-day="${busyDate}"]`);
			const otherDay = schedule.locator(`[data-supervision-day="${otherDate}"]`);
			const dialog = page.getByRole('dialog', { name: /^นัดนิเทศ/ });
			const dayButton = busyDay.getByRole('button');
			const rows = busyDay.getByRole('listitem');
			const expected = [
				['ครู มานะ', '08:30–09:20 น.'],
				[longName, '09:30–10:10 น.'],
				['ครู ณัฐวุฒิ', '10:15–11:05 น.', '13:00–13:50 น.'],
				['ครู สุรีย์', '12:10–13:00 น.'],
				['ครู พิมพ์ชนก', '14:30–15:20 น.']
			];
			await expect(dayButton).toHaveAttribute('aria-pressed', 'false');
			await expect(dialog).toHaveCount(0);
			await expect(rows).toHaveCount(expected.length);
			for (const [index, labels] of expected.entries()) {
				for (const label of labels) {
					const text = rows.nth(index).getByText(label, { exact: true });
					await expect(text).toBeVisible();
					expect(
						await text.evaluate((element) => {
							const cell = element.closest('[data-supervision-day]')!;
							const bounds = cell.getBoundingClientRect();
							const range = document.createRange();
							range.selectNodeContents(element);
							return [...range.getClientRects()].every(
								(rect) =>
									rect.left >= bounds.left &&
									rect.right <= bounds.right &&
									rect.top >= bounds.top &&
									rect.bottom <= bounds.bottom
							);
						})
					).toBe(true);
				}
			}
			await expect(otherDay.getByText('ครู ชลธิชา', { exact: true })).toBeVisible();
			await expect(otherDay.getByText('11:30–12:20 น.', { exact: true })).toBeVisible();
			await expect(schedule.getByText(/^\+\d+$/)).toHaveCount(0);
			const busyBounds = (await busyDay.boundingBox())!;
			const otherBounds = (await otherDay.boundingBox())!;
			const rem = await page.evaluate(() =>
				Number.parseFloat(getComputedStyle(document.documentElement).fontSize)
			);
			const emptyRowHeight = rem * (width === 320 ? 4 : 6.25);
			for (const date of ['2026-10-04', '2026-10-11']) {
				const emptyDay = schedule.locator(`[data-supervision-day="${date}"]`);
				const height = await emptyDay.evaluate((element) => element.getBoundingClientRect().height);
				expect(Math.abs(height - emptyRowHeight)).toBeLessThanOrEqual(1);
				expect(busyBounds.height).toBeGreaterThan(height);
			}
			if (width === 320) {
				expect(busyBounds.y + busyBounds.height).toBeLessThanOrEqual(otherBounds.y);
				await busyDay.tap({ position: { x: busyBounds.width - 12, y: busyBounds.height - 12 } });
			} else {
				expect(busyBounds.y).toBe(otherBounds.y);
				await dayButton.press('Enter');
			}
			await expect(dialog.getByText(longName, { exact: true })).toBeVisible();
			await expect(dialog.getByText('ครู ชลธิชา', { exact: true })).toHaveCount(0);
			const close = dialog.getByRole('button', { name: 'ปิดรายละเอียดนัดนิเทศ' });
			await expect(close).toBeFocused();
			const closeSize = await close.evaluate((element) => {
				const { width, height } = getComputedStyle(element);
				return Math.min(Number.parseFloat(width), Number.parseFloat(height));
			});
			expect(closeSize).toBeGreaterThanOrEqual(44);

			for (const theme of ['light', 'dark']) {
				await page.evaluate(
					(value) => document.documentElement.classList.toggle('dark', value === 'dark'),
					theme
				);
				expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(
					true
				);
				await dialog.screenshot({
					path: testInfo.outputPath(`staff-calendar-details-${width}-${theme}.png`)
				});
			}
			if (width === 320) {
				const scrollArea = dialog.getByRole('region', { name: 'รายการนัดนิเทศ' });
				await close.press('Tab');
				await expect(scrollArea).toBeFocused();
				expect(await scrollArea.evaluate((element) => element.scrollHeight)).toBeGreaterThan(
					await scrollArea.evaluate((element) => element.clientHeight)
				);
				await scrollArea.press('PageDown');
				await expect
					.poll(() => scrollArea.evaluate((element) => element.scrollTop))
					.toBeGreaterThan(0);
				await scrollArea.press('Shift+Tab');
				await expect(close).toBeFocused();
			}
			await close.press('Escape');
			await expect(dialog).toHaveCount(0);
			await expect(dayButton).toBeFocused();
			await expect(dayButton).toHaveAttribute('aria-pressed', 'true');
			await expect(rows).toHaveCount(expected.length);
			await expect(schedule.getByRole('region')).toHaveCount(0);
			expect((await otherDay.boundingBox())!.y - (await busyDay.boundingBox())!.y).toBeCloseTo(
				otherBounds.y - busyBounds.y
			);
		});
	});
}

test('protected Sidebar links retain their own context when published options fail', async ({
	page
}) => {
	const timetablePath = '/staff/academic/timetable';
	const api = await mock(page, {
		permissions: ['*'],
		term: true,
		menuGroups: supervisionMenu([
			supervisionMenuItem,
			{
				id: 'timetable',
				code: 'timetable',
				name: 'ตารางสอนทดสอบ',
				path: timetablePath,
				icon: 'Calendar'
			}
		])
	});
	const published = Promise.withResolvers<void>();
	const release = Promise.withResolvers<void>();
	await page.route(
		(url) => url.pathname === '/api/public/academic-context/options',
		async (route) => {
			published.resolve();
			await release.promise;
			await route.fulfill({
				status: 503,
				json: { success: false, error: 'published options unavailable' }
			});
		}
	);
	await page.goto(`${path('mine')}&academicTermId=${term}`);
	const sidebar = page.locator('aside');
	const timetable = sidebar.getByRole('link', { name: 'ตารางสอนทดสอบ', exact: true });
	const destination = `${timetablePath}?academicYearId=${year}&academicTermId=${term}`;
	await expect(timetable).toHaveAttribute('href', destination);
	try {
		await sidebar.getByRole('link', { name: 'นิเทศการสอน', exact: true }).click();
		await published.promise;
		await expect(page).toHaveURL(`${path('')}&academicTermId=${term}`);
		await expect(timetable).toBeVisible();
		await expect(timetable).toHaveAttribute('href', destination);
	} finally {
		release.resolve();
	}
	await expect(page.getByText('โหลดปีการศึกษาไม่สำเร็จ', { exact: true })).toBeVisible();
	await expect(timetable).toBeVisible();
	await expect(timetable).toHaveAttribute('href', destination);
	expect(api.count('/api/academic/context/options')).toBe(1);
});

test('month changes supersede a delayed read and a failed month can retry in place', async ({
	page
}) => {
	await mock(page, { permissions: [], term: true });
	const november = Promise.withResolvers<void>();
	const served: string[] = [];
	const overflowDate = '2026-12-02';
	let decemberFailed = false;
	await page.route(
		(url) => url.pathname === calendarApiPath,
		async (route) => {
			const from = new URL(route.request().url()).searchParams.get('fromDate') ?? '';
			served.push(from);
			if (from === '2026-11-01') await november.promise;
			if (from === '2026-11-29' && !decemberFailed) {
				decemberFailed = true;
				await route.fulfill({
					status: 503,
					json: { success: false, error: 'calendar unavailable' }
				});
				return;
			}
			const items =
				from === '2026-11-01'
					? [
							{
								...booking(34, 'confirmed', 'ครู เดือนพฤศจิกายน'),
								periods: [
									{
										id: id(44),
										position: 1,
										observedAt: '2026-11-01T01:30:00Z',
										endsAt: null,
										periodLabel: null
									}
								]
							},
							booking(35, 'confirmed', 'ครู วันที่อยู่ท้ายปฏิทิน', overflowDate)
						]
					: from === '2026-09-27'
						? [booking(31, 'confirmed', 'ครู เดือนตุลาคม')]
						: [booking(35, 'confirmed', 'ครู เดือนธันวาคม', overflowDate)];
			await route.fulfill({ json: { success: true, data: { items } } });
		}
	);

	const schedule = page.getByTestId('supervision-calendar-schedule');
	const next = page.getByRole('button', { name: 'เดือนถัดไป' });
	const dialog = page.getByRole('dialog', { name: /^นัดนิเทศ/ });
	await page.goto(path('calendar'));
	await expect(schedule.getByText('ครู เดือนตุลาคม', { exact: true })).toBeVisible();
	await expect(dialog).toHaveCount(0);
	try {
		await next.click();
		await expect(page).toHaveURL(/month=2026-11/);
		await expect(schedule).toHaveAttribute('aria-busy', 'true');
		await expect(schedule.getByRole('status', { name: 'กำลังโหลดปฏิทินนิเทศ' })).toBeVisible();
		await expect(schedule.getByText('ครู เดือนตุลาคม', { exact: true })).toHaveCount(0);
		await next.click();
		await expect(page).toHaveURL(/month=2026-12/);
		await expect(page.getByText('โหลดปฏิทินนิเทศไม่สำเร็จ', { exact: true })).toBeVisible();
		await page.getByRole('button', { name: 'ลองโหลดปฏิทินอีกครั้ง', exact: true }).click();
		await expect(schedule).toHaveAttribute('aria-busy', 'false');
		await expect(schedule.getByText('ครู เดือนธันวาคม', { exact: true })).toBeVisible();
		await expect(schedule.getByRole('region')).toHaveCount(0);
		await expect(dialog).toHaveCount(0);
	} finally {
		november.resolve();
	}
	await expect(schedule.getByText('ครู เดือนพฤศจิกายน', { exact: true })).toHaveCount(0);
	expect(served).toEqual(['2026-09-27', '2026-11-01', '2026-11-29', '2026-11-29']);
	await page.goBack();
	await expect(page).toHaveURL(/month=2026-11/);
	await expect(schedule.getByText('ครู เดือนพฤศจิกายน', { exact: true })).toBeVisible();
	await expect(dialog).toHaveCount(0);
	expect(served).toHaveLength(5);
	const overflowDay = schedule.locator('[data-calendar-date="2026-12-01"]');
	await overflowDay.focus();
	await overflowDay.press('Enter');
	await expect(page).toHaveURL(/month=2026-12/);
	await expect(overflowDay).toHaveAttribute('aria-pressed', 'true');
	await expect(overflowDay).toBeFocused();
	await expect(dialog).toHaveCount(0);

	await page.goBack();
	await expect(page).toHaveURL(/month=2026-11/);
	await expect(schedule.getByText('ครู วันที่อยู่ท้ายปฏิทิน', { exact: true })).toBeVisible();
	const bookedOverflowDay = schedule.locator(`[data-calendar-date="${overflowDate}"]`);
	await bookedOverflowDay.press('Enter');
	await expect(page).toHaveURL(/month=2026-12/);
	await expect(dialog.getByText('ครู เดือนธันวาคม', { exact: true })).toBeVisible();
	await expect(dialog.getByText('ครู วันที่อยู่ท้ายปฏิทิน', { exact: true })).toHaveCount(0);
	await dialog.getByRole('button', { name: 'ปิดรายละเอียดนัดนิเทศ' }).press('Escape');
	await expect(dialog).toHaveCount(0);
	await expect(bookedOverflowDay).toBeFocused();

	await bookedOverflowDay.press('Enter');
	await expect(dialog).toBeVisible();
	await page.goBack();
	await expect(page).toHaveURL(/month=2026-11/);
	await expect(dialog).toHaveCount(0);
	await page.goForward();
	await expect(page).toHaveURL(/month=2026-12/);
	await expect(schedule.getByText('ครู เดือนธันวาคม', { exact: true })).toBeVisible();
	await expect(dialog).toHaveCount(0);
});

test('switching term cancels booked day details while the destination month is loading', async ({
	page
}) => {
	await page.setViewportSize({ width: 390, height: 900 });
	await mock(page, { permissions: [], term: true });
	const overflowDate = '2026-11-02';
	const destinationRead = Promise.withResolvers<void>();
	const releaseDestination = Promise.withResolvers<void>();
	const oldTermReadFinished = Promise.withResolvers<void>();
	await page.route(
		(url) => url.pathname === calendarApiPath,
		async (route) => {
			const params = new URL(route.request().url()).searchParams;
			const hasTerm = params.get('academicTermId') === term;
			const waiting = params.get('fromDate') === '2026-11-01' && !hasTerm;
			if (waiting) {
				destinationRead.resolve();
				await releaseDestination.promise;
			}
			const name = hasTerm ? 'ครู เฉพาะภาคเรียน' : 'ครู ทั้งปี';
			try {
				await route.fulfill({
					json: { success: true, data: { items: [booking(47, 'confirmed', name, overflowDate)] } }
				});
			} finally {
				if (waiting) oldTermReadFinished.resolve();
			}
		}
	);

	const schedule = page.getByTestId('supervision-calendar-schedule');
	const dialog = page.getByRole('dialog', { name: /^นัดนิเทศ/ });
	const day = schedule.locator(`[data-calendar-date="${overflowDate}"]`);
	await page.goto(path('calendar'));
	await expect(schedule.getByText('ครู ทั้งปี', { exact: true })).toBeVisible();
	try {
		await day.click();
		await expect(page).toHaveURL(/month=2026-11/);
		await expect(schedule).toHaveAttribute('aria-busy', 'true');
		await destinationRead.promise;
		await page.getByTestId('academic-context-mobile-trigger').click();
		await page.getByLabel('เลือกภาคเรียน (มือถือ)', { exact: true }).click();
		await page.getByRole('option', { name: /ภาคเรียนที่ 1/ }).click();
		await expect(page).toHaveURL(
			(url) =>
				url.searchParams.get('academicTermId') === term &&
				url.searchParams.get('month') === '2026-11' &&
				url.searchParams.get('date') === overflowDate
		);
		await expect(schedule.getByText('ครู เฉพาะภาคเรียน', { exact: true })).toBeVisible();
		await expect(day).toHaveAttribute('aria-pressed', 'true');
		await expect(dialog).toHaveCount(0);
	} finally {
		releaseDestination.resolve();
	}
	await oldTermReadFinished.promise;
	await expect(schedule.getByText('ครู ทั้งปี', { exact: true })).toHaveCount(0);
	await expect(dialog).toHaveCount(0);
	await day.click();
	await expect(dialog.getByText('ครู เฉพาะภาคเรียน', { exact: true })).toBeVisible();
	await expect(dialog.getByText('ครู ทั้งปี', { exact: true })).toHaveCount(0);
});

test('a non-staff session cannot load either supervision entry point', async ({ page }) => {
	const api = await mock(page, { userType: 'student', permissions: ['*'] });
	await page.goto(path('calendar'));
	await expect(page).toHaveURL(/\/403\?/);
	await page.goto(path(''));
	await expect(page).toHaveURL(/\/403\?/);
	expect(api.count(calendarApiPath)).toBe(0);
});
