import { timetablePdfClassLabel } from './timetable-pdf-class-label.ts';
import { timetableTeacherFullLabel } from '../academic/timetable/teacher-label.ts';
import type {
	TDocumentDefinitions,
	CustomTableLayout,
	TableCell,
	Content,
	Column,
	ContentColumns,
	ContentStack,
	ContentTable
} from 'pdfmake/interfaces';
import type { TimetableBlock } from '#lib/api/timetable.js';
import { getRequiredPublicSchoolInfo } from '#lib/api/school.js';
import { downloadPublicFile } from '#lib/api/files.js';
import { resolveTimetablePdfDayValues } from '#lib/utils/timetable-pdf-days.js';
import { blobToDataUrl, loadTimetablePdfLogoDataUrl } from '#lib/utils/timetable-pdf-logo.js';

interface PdfPeriod {
	id: string;
	order_index: number;
	name?: string | null;
	start_time: string;
	end_time: string;
}

// Helper: Format time
const formatTime = (timeStr: string) => {
	if (!timeStr) return '';
	return timeStr.substring(0, 5);
};

/** เลือกรูปแบบเวลาที่พอดีกับ cellContentWidth (single line ก่อน, fallback 2 บรรทัด)
 *  ลำดับ:
 *  1. "08:40-09:30 น." @ 7pt  (มี "น.")
 *  2. "08:40-09:30" @ 7pt     (ตัด "น.")
 *  3. "08:40-09:30" @ 6pt     (ลด font)
 *  4. "08:40-09:30" @ 5pt     (ลด font อีก)
 *  5. "08:40\n09:30" @ 7pt    (fallback 2 บรรทัด) */
function fitTimeRange(
	start: string,
	end: string,
	maxWidthPt: number
): { text: string; fontSize: number } {
	const s = formatTime(start);
	const e = formatTime(end);

	const variants: { text: string; fontSize: number }[] = [
		{ text: `${s}-${e} น.`, fontSize: 10 },
		{ text: `${s}-${e}`, fontSize: 10 },
		{ text: `${s}-${e}`, fontSize: 9 },
		{ text: `${s}-${e}`, fontSize: 8 }
	];

	for (const v of variants) {
		if (measureTextWidthPt(v.text, v.fontSize) <= maxWidthPt) {
			return v;
		}
	}
	return { text: `${s}\n${e}`, fontSize: 10 };
}

// Helper: Get block
const getBlocks = (blocks: TimetableBlock[], day: string, periodId: string) => {
	return blocks.filter(
		(block) => block.dayOfWeek === day && block.bellSchedulePeriodId === periodId && block.isActive
	);
};

const instructorNames = (block: TimetableBlock) => {
	const teachers = [
		...block.groups.flatMap((group) => group.instructors),
		...block.teachers.filter((teacher) => teacher.isActive)
	];
	return teachers
		.filter(
			(teacher, index) =>
				teachers.findIndex((candidate) => candidate.teacherId === teacher.teacherId) === index
		)
		.map((teacher) => timetableTeacherFullLabel(teacher.displayName))
		.join(', ');
};

const timetableResourceName = (block: TimetableBlock) =>
	block.offeringName ?? block.title ?? 'กิจกรรม';

const blockRoom = (block: TimetableBlock) => {
	const target =
		block.groups.find((item) => item.roomId || item.roomName) ??
		block.homerooms.find((item) => item.roomId || item.roomName);
	return {
		id: target?.roomId ?? null,
		name: target?.roomName ?? null
	};
};

type SegmenterCtor = new (
	locale: string,
	opts: { granularity: 'grapheme' | 'word' | 'sentence' }
) => { segment(text: string): Iterable<{ segment: string }> };

/** Canvas-based text measurement — ใช้ TH Sarabun New font (โหลดผ่าน FontFace API)
 *  เพื่อวัด width จริงที่ pdfmake จะ render → แม่นกว่า approximation
 *  fallback ไป approxTextWidthPt ถ้า font ยังโหลดไม่เสร็จหรือไม่มี DOM */
let measureCanvas: HTMLCanvasElement | null = null;
let measureCtx: CanvasRenderingContext2D | null = null;
let thSarabunMeasureReady = false;
type PdfFontWeight = 'normal' | 'bold';

export async function ensureTHSarabunNewMeasurement(): Promise<void> {
	if (thSarabunMeasureReady || typeof document === 'undefined') return;
	try {
		const faces = await Promise.all(
			(['normal', 'bold'] as const).map(async (weight) => {
				const suffix = weight === 'bold' ? '-Bold' : '';
				const url = window.location.origin + `/fonts/THSarabunNew${suffix}.ttf`;
				const font = new FontFace('THSarabunNewMeasure', `url(${url}) format('truetype')`, {
					weight
				});
				return font.load();
			})
		);
		for (const face of faces) document.fonts.add(face);
		thSarabunMeasureReady = true;
	} catch {
		// ignore — จะใช้ approx แทน
	}
}

const PT_PER_PX = 72 / 96; // 1pt = 1.333px (CSS standard)

function measureTextWidthPt(
	text: string,
	fontSizePt: number,
	weight: PdfFontWeight = 'normal'
): number {
	if (!text) return 0;
	if (!thSarabunMeasureReady || typeof document === 'undefined') {
		return approxTextWidthPt(text, fontSizePt);
	}
	if (!measureCtx) {
		measureCanvas = document.createElement('canvas');
		measureCtx = measureCanvas.getContext('2d');
		if (!measureCtx) return approxTextWidthPt(text, fontSizePt);
	}
	const fontSizePx = fontSizePt / PT_PER_PX;
	measureCtx.font = `${weight} ${fontSizePx}px THSarabunNewMeasure, sans-serif`;
	const widthPx = measureCtx.measureText(text).width;
	return widthPx * PT_PER_PX;
}

/** Thai syllable split — ตัดก่อน leading vowel (ใไเแโ) → cleaner sub-breaks
 *  เช่น "ไฮโดรโปนิกส์" → ["ไฮ", "โดร", "โปนิกส์"] (3 syllables)
 *  ดีกว่า grapheme split (ตัดทุกตัว) สำหรับคำที่ ICU dict ไม่รู้จัก */
function syllableSplit(text: string): string[] {
	const LEADING_VOWELS = new Set(['ใ', 'ไ', 'เ', 'แ', 'โ']);
	const result: string[] = [];
	let current = '';
	for (const ch of text) {
		if (LEADING_VOWELS.has(ch) && current.length > 0) {
			result.push(current);
			current = ch;
		} else {
			current += ch;
		}
	}
	if (current) result.push(current);
	return result;
}

/** ประมาณ width (pt) ของ text ใน TH Sarabun New font — fallback เมื่อ canvas measurement ไม่พร้อม
 *  ใช้ grapheme-cluster counting (Intl.Segmenter) เพื่อ handle Thai composed chars
 *  ค่าประมาณ: Thai grapheme ~0.55em, Latin ~0.5em, digit ~0.55em, space ~0.25em
 *  + safety factor 1.1 */
function approxTextWidthPt(text: string, fontSizePt: number): number {
	if (!text) return 0;
	let width = 0;
	try {
		const Ctor = (Intl as unknown as { Segmenter?: SegmenterCtor }).Segmenter;
		if (Ctor) {
			const seg = new Ctor('en', { granularity: 'grapheme' });
			for (const { segment } of seg.segment(text)) {
				const code = segment.codePointAt(0) || 0;
				if (code >= 0x0e00 && code <= 0x0e7f) {
					width += fontSizePt * 0.55;
				} else if (code === 0x20) {
					width += fontSizePt * 0.25;
				} else if (code >= 0x30 && code <= 0x39) {
					width += fontSizePt * 0.55;
				} else {
					width += fontSizePt * 0.5;
				}
			}
			return width * 1.1;
		}
	} catch {
		/* fallthrough */
	}
	return text.length * fontSizePt * 0.55 * 1.1;
}

/** Wrap Thai text เป็นหลายบรรทัดที่ขอบเขตคำ ใส่ \n (hard break) ระหว่างบรรทัด
 *  คำในบรรทัดเดียวกันติดกันไม่มี space → ไม่มีเว้นวรรค + ไม่มี tofu
 *
 *  สำคัญ: เริ่มต้นด้วย split user's explicit \n (กิจกรรม batch อนุญาตให้ user
 *  ใส่ "\n" เอง) → preserve intent ของ user, แล้วค่อย wrap แต่ละ section
 *
 *  ใช้ Intl.Segmenter('th', word) ตัดคำตาม dictionary ของ ICU
 *  fallback: ถ้า word ใด ๆ กว้างกว่า maxWidth (คำทับศัพท์ที่ dict ไม่รู้จัก เช่น
 *  "ไฮโดรโปนิกส์") → sub-segment เป็น grapheme cluster (= syllable ในไทย)
 *  fallback อีกระดับ = return text เดิมถ้า Segmenter ไม่มี */
export function wrapThaiToLines(
	text: string | undefined | null,
	maxWidthPt: number,
	fontSizePt: number,
	weight: PdfFontWeight = 'normal'
): string {
	if (!text) return '';
	// preserve user's explicit \n (batch activity titles) — ตัดก่อน แล้ว wrap แต่ละ section
	const sections = text.split(/\r?\n/);
	return sections.map((s) => wrapSection(s, maxWidthPt, fontSizePt, weight)).join('\n');
}

function wrapSection(
	text: string,
	maxWidthPt: number,
	fontSizePt: number,
	weight: PdfFontWeight
): string {
	if (!text) return '';
	try {
		const Ctor = (Intl as unknown as { Segmenter?: SegmenterCtor }).Segmenter;
		if (!Ctor) return text;
		const wordSeg = new Ctor('th', { granularity: 'word' });
		const words = Array.from(wordSeg.segment(text), (s) => s.segment).filter((s) => s.length > 0);

		// ถ้า word ใดกว้างกว่า cell → ลอง syllable split (ตัดก่อน leading vowel)
		// fallback ถ้า syllable split ไม่ได้ → grapheme cluster
		const graphSeg = new Ctor('en', { granularity: 'grapheme' });
		const units: string[] = [];
		for (const w of words) {
			if (measureTextWidthPt(w, fontSizePt, weight) > maxWidthPt) {
				const subs = syllableSplit(w);
				if (subs.length > 1) {
					for (const s of subs) units.push(s);
				} else {
					for (const g of graphSeg.segment(w)) units.push(g.segment);
				}
			} else {
				units.push(w);
			}
		}

		if (units.length <= 1) return text;

		const lines: string[] = [];
		let line = '';
		let lineWidth = 0;
		for (const unit of units) {
			const uw = measureTextWidthPt(unit, fontSizePt, weight);
			if (line === '' || lineWidth + uw <= maxWidthPt) {
				line += unit;
				lineWidth += uw;
			} else {
				lines.push(line);
				line = unit;
				lineWidth = uw;
			}
		}
		if (line) lines.push(line);
		return lines.join('\n');
	} catch {
		return text;
	}
}

// Helper: Define Table Layout
// padding: ลดจาก pdfmake default (4pt) เหลือ 2pt → cells ชิดขอบมากขึ้น
const tableLayout: CustomTableLayout = {
	hLineWidth: (i, node) => (i === 0 || i === node.table.body.length ? 1 : 1),
	vLineWidth: (i, node) => (i === 0 || i === (node.table.widths?.length ?? 0) ? 1 : 1),
	hLineColor: () => '#9ca3af',
	vLineColor: () => '#9ca3af',
	paddingLeft: () => 2,
	paddingRight: () => 2,
	paddingTop: () => 2,
	paddingBottom: () => 2,
	fillColor: () => {
		return null;
	}
};

// Compact layout สำหรับ grid-2×2 mode — padding/border ลด 50%
const miniTableLayout: CustomTableLayout = {
	hLineWidth: () => 0.5,
	vLineWidth: () => 0.5,
	hLineColor: () => '#9ca3af',
	vLineColor: () => '#9ca3af',
	paddingLeft: () => 1,
	paddingRight: () => 1,
	paddingTop: () => 1,
	paddingBottom: () => 1,
	fillColor: () => null
};

const DAYS = [
	{ value: 'MON', label: 'จันทร์' },
	{ value: 'TUE', label: 'อังคาร' },
	{ value: 'WED', label: 'พุธ' },
	{ value: 'THU', label: 'พฤหัสฯ' },
	{ value: 'FRI', label: 'ศุกร์' },
	{ value: 'SAT', label: 'เสาร์' },
	{ value: 'SUN', label: 'อาทิตย์' }
];

export interface TimetablePage {
	title: string;
	subTitle: string;
	headerContext: string;
	headerOwnerLabel: string;
	/** Ordered school-day codes to render. Defaults to Monday-Friday for existing callers. */
	dayValues?: string[];
	periods: PdfPeriod[];
	timetableBlocks: TimetableBlock[];
	viewMode?: 'CLASSROOM' | 'INSTRUCTOR';
	/** room_id → name_th — ใช้แสดงชื่อห้องเต็ม (เช่น "ห้องคณิตศาสตร์ 1")
	 *  ถ้าไม่ส่งมาจะใช้ชื่อห้องจาก block */
	roomNames?: Record<string, string>;
	/** Homeroom ID → short class name, separate from the learning group name. */
	homeroomNames?: Record<string, string>;
}

interface TimetablePdfLogo {
	dataUrl: string;
	aspectRatio: number;
}

// Native pdfmake line boxes use (ascent - descent) / unitsPerEm, excluding lineGap.
// Both bundled TH Sarabun New header styles have ascent 844, descent -457, unitsPerEm 1000.
const SARABUN_LINE_HEIGHT = 1.301;

function buildTimetableHeader(
	page: TimetablePage,
	schoolName: string,
	logo: TimetablePdfLogo | null,
	width: number,
	fontSize: number,
	showQrCode: boolean,
	id: string
): ContentColumns & { id: string } {
	const gap = fontSize === 16 ? 8 : 4;
	const qrWidth = showQrCode ? 65 : 0;
	const logoInset = logo ? (fontSize === 16 ? 12 : 4) : 0;
	const maxLogoWidth = width * 0.42;
	let logoWidth = logo
		? Math.min(3 * fontSize * SARABUN_LINE_HEIGHT * logo.aspectRatio, maxLogoWidth)
		: 0;
	let lines: string[];
	let height: number;
	while (true) {
		const textWidth =
			width - logoWidth - logoInset - qrWidth - (logo ? gap : 0) - (showQrCode ? gap : 0);
		lines = [
			schoolName,
			`${page.viewMode === 'INSTRUCTOR' ? 'ตารางสอน' : 'ตารางเรียน'}${page.headerContext}`,
			page.headerOwnerLabel
		].map((text, index) =>
			wrapThaiToLines(text, textWidth, fontSize, index === 1 ? 'normal' : 'bold')
		);
		height =
			lines.reduce((count, text) => count + text.split('\n').length, 0) *
			fontSize *
			SARABUN_LINE_HEIGHT;
		const nextLogoWidth = logo ? Math.min(height * logo.aspectRatio, maxLogoWidth) : 0;
		if (nextLogoWidth <= logoWidth) break;
		logoWidth = nextLogoWidth;
	}
	const columns: Column[] = [];
	if (logo) {
		columns.push({
			image: logo.dataUrl,
			fit: [logoWidth, height],
			width: logoWidth + logoInset,
			margin: [logoInset, 0, 0, 0]
		});
	}
	columns.push({
		width: '*',
		stack: lines.flatMap((text, index) =>
			text.split('\n').map((line) => ({
				text: line || ' ',
				fontSize,
				noWrap: true,
				bold: index !== 1,
				color: index === 1 ? '#4b5563' : '#1e3a8a',
				alignment: 'center'
			}))
		)
	});
	if (showQrCode) {
		columns.push({
			width: qrWidth,
			stack: [
				{ qr: window.location.origin + '/staff/timetable', fit: 55, alignment: 'center' },
				{
					text: 'สแกนดูตาราง',
					fontSize: 9,
					color: '#6b7280',
					alignment: 'center',
					margin: [0, 1, 0, 0]
				}
			]
		});
	}
	return { id, columns, columnGap: gap, margin: [0, 0, 0, fontSize === 16 ? 6 : 3] };
}

// Use pdfmake's public pagination queries to keep a header with its grid start.
// The timetable itself remains breakable so unusually tall content is never cropped.
const keepTimetableHeaderWithGrid: NonNullable<TDocumentDefinitions['pageBreakBefore']> = (
	node,
	queries
) => {
	if (!node.id?.startsWith('timetable-header-')) return false;
	// Header-row transactions retain provisional table positions; the ordinary first day
	// is laid out after that transaction and identifies the actual grid page.
	const gridId = node.id.replace('timetable-header-', 'timetable-body-');
	return (
		!queries.getFollowingNodesOnPage().some((next) => next.id === gridId) &&
		queries.getNodesOnNextPage().some((next) => next.id === gridId)
	);
};

function buildPageContent(
	page: TimetablePage,
	isFirst: boolean,
	logo: TimetablePdfLogo | null,
	schoolName: string,
	index = 0
): Content[] {
	const {
		dayValues,
		periods,
		timetableBlocks,
		viewMode = 'CLASSROOM',
		roomNames,
		homeroomNames
	} = page;
	const tableBody: TableCell[][] = [];
	const resolvedDayValues = new Set(resolveTimetablePdfDayValues(dayValues));
	const renderedDays = DAYS.filter((day) => resolvedDayValues.has(day.value));

	// คำนวณ width upfront เพื่อแชร์กับ text-wrap (ดู buildPageContent return)
	const N = periods.length + 1;
	const PAD_LR = 4; // 2+2 from tableLayout
	const BORDER = 1;
	const offsetsTotal = PAD_LR * N + BORDER * (N + 1);
	const pageContentWidth = 841.89 - 10 - 10;
	const safety = 2;
	const maxSumWidths = pageContentWidth - offsetsTotal - safety;
	const DAY_COL = 55;
	const periodWidth = (maxSumWidths - DAY_COL) / Math.max(1, periods.length);
	const cellContentWidth = periodWidth - PAD_LR; // padding eats periodWidth

	const headerId = `timetable-header-full-${index}`;
	const header = buildTimetableHeader(
		page,
		schoolName,
		logo,
		maxSumWidths + offsetsTotal,
		16,
		viewMode === 'INSTRUCTOR' && typeof window !== 'undefined',
		headerId
	);

	// Period names are the first bordered row.
	const periodNameRow: TableCell[] = [
		{
			text: 'คาบ',
			fontSize: 9,
			bold: true,
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 2]
		}
	];
	periods.forEach((p) => {
		const labelText = p.name && p.name.trim() ? p.name : ' ';
		periodNameRow.push({
			text: labelText,
			bold: true,
			fontSize: 9,
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 2]
		});
	});
	tableBody.push(periodNameRow);

	// Time row follows period names.
	// fitTimeRange จัดให้พอดี cellContentWidth (1 บรรทัดก่อน, fallback 2 บรรทัด)
	const timeRow: TableCell[] = [
		{
			text: 'เวลา',
			bold: true,
			fontSize: 10,
			color: '#4b5563',
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 1]
		}
	];
	periods.forEach((p) => {
		const fitted = fitTimeRange(p.start_time, p.end_time, cellContentWidth);
		timeRow.push({
			text: fitted.text,
			fontSize: fitted.fontSize,
			color: '#4b5563',
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 1]
		});
	});
	tableBody.push(timeRow);

	// Data rows follow the configured school week; legacy callers default to Monday-Friday.
	renderedDays.forEach((day) => {
		const firstDayIdentity =
			day === renderedDays[0]
				? { id: headerId.replace('timetable-header-', 'timetable-body-') }
				: {};
		const row: TableCell[] = [];

		row.push({
			...firstDayIdentity,
			text: day.label,
			margin: [0, 2],
			bold: true,
			alignment: 'center',
			fillColor: '#ffffff',
			fontSize: 14
		});

		periods.forEach((p) => {
			const blocks = getBlocks(timetableBlocks, day.value, p.id);
			if (blocks.length > 0) {
				const stack: Content[] = [];
				for (const block of blocks) {
					if (block.blockKind === 'course') {
						stack.push(
							{ text: block.offeringCode || '', bold: true, fontSize: 11, color: '#1e3a8a' },
							{
								text: wrapThaiToLines(timetableResourceName(block), cellContentWidth, 10),
								fontSize: 10,
								margin: [0, 0]
							}
						);
					} else {
						stack.push({
							text: wrapThaiToLines(timetableResourceName(block), cellContentWidth, 11),
							bold: true,
							fontSize: 11,
							color: '#047857',
							margin: [0, 2]
						});
					}

					// SLOT-sync activity: ห้อง+ครูไม่ได้ผูกกัน 1-to-1 (sync = ทุกห้องร่วมกัน,
					// ครูหลายคน) — ซ่อน meta side ที่ไม่ตรงกับ view เพื่อกัน confusion
					const isSlotSync =
						block.blockKind === 'activity' && block.schedulingMode === 'synchronized';
					const instructorName = instructorNames(block).trim();

					if (viewMode === 'CLASSROOM') {
						// Student PDF — แสดงชื่อครูเฉพาะคาบเรียนที่ไม่ได้จัดพร้อมกัน
						if (
							block.blockKind !== 'structural' &&
							!isSlotSync &&
							instructorName &&
							instructorName !== '-'
						) {
							const teacherName = instructorName;
							stack.push({
								text: wrapThaiToLines(teacherName, cellContentWidth, 10),
								fontSize: 10,
								color: '#4b5563',
								margin: [0, 1]
							});
						}
					} else {
						// Teacher PDF — show short homeroom names for ordinary periods.
						const classLabel = timetablePdfClassLabel(block, homeroomNames);
						if (classLabel) {
							stack.push({
								text: wrapThaiToLines(classLabel, cellContentWidth, 10),
								fontSize: 10,
								color: '#d97706',
								bold: true,
								margin: [0, 1]
							});
						}
					}

					// ชื่อห้องจากรายการห้องหรือข้อมูล block
					// name_th มักมีคำว่า "ห้อง" อยู่ในชื่ออยู่แล้ว → ไม่ใส่ prefix
					const room = blockRoom(block);
					const roomFullName = (room.id ? roomNames?.[room.id]?.trim() : null) || room.name?.trim();
					const roomDisplay = roomFullName || (room.id ? 'ไม่พบชื่อห้อง' : null);
					if (roomDisplay) {
						stack.push({
							text: wrapThaiToLines(roomDisplay, cellContentWidth, 10),
							fontSize: 10,
							background: '#f3f4f6',
							color: '#1f2937',
							margin: [0, 2]
						});
					}
				}
				row.push({ stack, alignment: 'center', margin: [0, 0] });
			} else {
				row.push({ text: '' });
			}
		});

		tableBody.push(row);
	});

	// ช่องลงชื่อใต้ตารางสอน — แสดงเฉพาะ INSTRUCTOR view (ตามที่ user ขอ)
	const signatureBlock: Content | null =
		viewMode === 'INSTRUCTOR'
			? {
					columns: [
						{
							stack: [
								{ text: 'ลงชื่อ ........................................', alignment: 'center' },
								{
									text: 'หัวหน้ากลุ่มบริหารงานวิชาการ',
									alignment: 'center',
									fontSize: 16,
									margin: [0, 4, 0, 0]
								}
							],
							width: '*'
						},
						{
							stack: [
								{ text: 'ลงชื่อ ........................................', alignment: 'center' },
								{
									text: 'ผู้อำนวยการ',
									alignment: 'center',
									fontSize: 16,
									margin: [0, 4, 0, 0]
								}
							],
							width: '*'
						}
					],
					margin: [0, 30, 0, 0]
				}
			: null;

	// Normal row layout preserves every detail when a timetable exceeds one page.
	const tableContent: ContentTable = {
		table: {
			// Repeat only the period and time rows when content continues.
			headerRows: 2,
			// Fixed widths — `widths` ของ pdfmake = CONTENT width per cell
			// tableWidth จริง = sum(widths) + offsetsTotal
			// offsetsTotal = (paddingL + paddingR) × N + vLineWidth × (N+1)
			// ดู: pdfmake/src/TableProcessor.js:100 + DocMeasure.js:596-614
			widths: [DAY_COL, ...periods.map(() => periodWidth)],
			heights: ['auto', 'auto', ...renderedDays.map(() => (renderedDays.length > 5 ? 40 : 50))],
			body: tableBody
		},
		layout: tableLayout
	};

	return [
		{
			...header,
			...(isFirst ? {} : { pageBreak: 'before' as const })
		},
		tableContent,
		...(signatureBlock ? [signatureBlock] : []),
		{
			columns: [
				{ text: `ข้อมูล ณ วันที่ ${new Date().toLocaleDateString('th-TH')}`, style: 'footer' },
				{ text: 'SchoolOrbit TimeTable', style: 'footer', alignment: 'right' }
			],
			margin: [0, 10, 0, 0]
		}
	];
}

/** Mini-table สำหรับ portrait-2col mode — แสดงข้อมูลครบ (วิชา ครู/ห้องเรียน ห้อง)
 *  font เล็ก + auto-wrap, row height ใหญ่ขึ้นเพื่อรองรับ multi-line
 *  miniAreaWidth: ความกว้างที่ allocated ต่อ 1 mini (default 400 — legacy,
 *                 282 สำหรับ portrait 2-col) */
function buildMiniTable(
	page: TimetablePage,
	miniAreaWidth: number,
	logo: TimetablePdfLogo | null,
	schoolName: string,
	index = 0
): ContentStack {
	const {
		dayValues,
		periods,
		timetableBlocks,
		viewMode = 'CLASSROOM',
		roomNames,
		homeroomNames
	} = page;
	const tableBody: TableCell[][] = [];
	const resolvedDayValues = new Set(resolveTimetablePdfDayValues(dayValues));
	const renderedDays = DAYS.filter((day) => resolvedDayValues.has(day.value));

	// คำนวณ width upfront เพื่อแชร์กับ text-wrap
	const N = periods.length + 1;
	const PAD_LR = 2; // 1+1 from miniTableLayout
	const BORDER = 0.5;
	const offsetsTotal = PAD_LR * N + BORDER * (N + 1);
	const safety = 1;
	const maxSumWidths = miniAreaWidth - offsetsTotal - safety;
	const DAY_COL = 24;
	const periodWidth = (maxSumWidths - DAY_COL) / Math.max(1, periods.length);
	const cellContentWidth = periodWidth - PAD_LR; // padding eats periodWidth

	const headerId = `timetable-header-mini-${index}`;
	const header = buildTimetableHeader(
		page,
		schoolName,
		logo,
		maxSumWidths + offsetsTotal,
		9,
		false,
		headerId
	);

	// Period names are the first bordered row.
	const periodNameRow: TableCell[] = [
		{
			text: 'คาบ',
			fontSize: 7,
			bold: true,
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 0]
		}
	];
	periods.forEach((p) => {
		const labelText = p.name && p.name.trim() ? p.name : ' ';
		periodNameRow.push({
			text: labelText,
			bold: true,
			fontSize: 7,
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 0]
		});
	});
	tableBody.push(periodNameRow);

	// === Row 2: Time row ===
	// fitTimeRangeMini: ลองสั้น "08:30-09:20" @ 4pt → 3.5pt → fallback 2 บรรทัด
	const timeRow: TableCell[] = [
		{
			text: 'เวลา',
			bold: true,
			fontSize: 6,
			color: '#4b5563',
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 0]
		}
	];
	periods.forEach((p) => {
		const s = formatTime(p.start_time);
		const e = formatTime(p.end_time);
		const variants: { text: string; fontSize: number }[] = [
			{ text: `${s}-${e}`, fontSize: 6 },
			{ text: `${s}-${e}`, fontSize: 5 }
		];
		let fitted = variants[variants.length - 1];
		for (const v of variants) {
			if (measureTextWidthPt(v.text, v.fontSize) <= cellContentWidth) {
				fitted = v;
				break;
			}
		}
		timeRow.push({
			text: fitted.text,
			fontSize: fitted.fontSize,
			color: '#4b5563',
			alignment: 'center',
			fillColor: '#f3f4f6',
			margin: [0, 0]
		});
	});
	tableBody.push(timeRow);

	// Data rows — compact Thai day labels for the configured school week.
	const dayShort: Record<string, string> = {
		MON: 'จ',
		TUE: 'อ',
		WED: 'พ',
		THU: 'พฤ',
		FRI: 'ศ',
		SAT: 'ส',
		SUN: 'อา'
	};
	renderedDays.forEach((day) => {
		const firstDayIdentity =
			day === renderedDays[0]
				? { id: headerId.replace('timetable-header-', 'timetable-body-') }
				: {};
		const row: TableCell[] = [
			{
				...firstDayIdentity,
				text: dayShort[day.value] || day.label.slice(0, 1),
				bold: true,
				alignment: 'center',
				fillColor: '#ffffff',
				fontSize: 8,
				margin: [0, 0]
			}
		];

		periods.forEach((p) => {
			const blocks = getBlocks(timetableBlocks, day.value, p.id);
			if (blocks.length > 0) {
				const stack: Content[] = [];
				for (const block of blocks) {
					if (block.blockKind === 'course') {
						// ใน mini mode แสดงแค่ subject code (ตัดชื่อวิชาออกตามที่ user ขอ)
						stack.push({
							text: block.offeringCode || '',
							bold: true,
							fontSize: 7,
							color: '#1e3a8a'
						});
					} else {
						stack.push({
							text: wrapThaiToLines(timetableResourceName(block), cellContentWidth, 6),
							bold: true,
							fontSize: 6,
							color: '#047857',
							lineHeight: 0.9
						});
					}

					// SLOT-sync activity (ครูหลายคน, ห้องหลายห้อง) — ซ่อน meta side
					const isSlotSync =
						block.blockKind === 'activity' && block.schedulingMode === 'synchronized';
					const instructorName = instructorNames(block).trim();

					if (viewMode === 'CLASSROOM') {
						if (
							block.blockKind !== 'structural' &&
							!isSlotSync &&
							instructorName &&
							instructorName !== '-'
						) {
							const teacherName = instructorName;
							stack.push({
								text: wrapThaiToLines(teacherName, cellContentWidth, 5),
								fontSize: 5,
								color: '#4b5563',
								lineHeight: 0.9
							});
						}
					} else {
						const classLabel = timetablePdfClassLabel(block, homeroomNames);
						if (classLabel) {
							stack.push({
								text: wrapThaiToLines(classLabel, cellContentWidth, 5),
								fontSize: 5,
								color: '#d97706',
								bold: true,
								lineHeight: 0.9
							});
						}
					}

					// ชื่อห้องจากรายการห้องหรือข้อมูล block
					const room = blockRoom(block);
					const roomFullName = (room.id ? roomNames?.[room.id]?.trim() : null) || room.name?.trim();
					const roomDisplay = roomFullName || (room.id ? 'ไม่พบชื่อห้อง' : null);
					if (roomDisplay) {
						stack.push({
							text: wrapThaiToLines(roomDisplay, cellContentWidth, 5),
							fontSize: 5,
							background: '#f3f4f6',
							color: '#1f2937',
							lineHeight: 0.9,
							// Separate the room label from the preceding class/teacher line.
							margin: [0, 1, 0, 0]
						});
					}
				}
				row.push({ stack, alignment: 'center', margin: [0, 0] });
			} else {
				row.push({ text: '' });
			}
		});

		tableBody.push(row);
	});

	// Widths array — uses precomputed periodWidth + DAY_COL from top of function
	const widths = [DAY_COL, ...periods.map(() => periodWidth)];

	// row height ลดลงเหลือ 24pt — content น้อยลง (ตัดชื่อวิชาออก เหลือ code + ครูชื่อแรก + ห้อง)
	const table: ContentTable = {
		table: {
			headerRows: 2,
			widths,
			heights: ['auto', 'auto', ...renderedDays.map(() => (renderedDays.length > 5 ? 18 : 24))],
			body: tableBody
		},
		layout: miniTableLayout
	};
	return {
		stack: [header, table]
	};
}

/** Portrait 2-column page — รวม mini-tables ใน 2 คอลัมเรียงลงมา (newspaper order)
 *  6 minis/page (3 rows × 2 cols) — ปรับให้พอดี A4 portrait */
const PORTRAIT_MINI_AREA_WIDTH = 282; // (595.28 - 20 margins - 10 gap) / 2 = 282.64 — เผื่อ 0.64
const MINIS_PER_PORTRAIT_PAGE = 6;

function buildPortraitPageContent(
	chunk: TimetablePage[],
	isFirst: boolean,
	logo: TimetablePdfLogo | null,
	schoolName: string,
	pageHeaderTitle: string,
	pageHeaderSubTitle: string,
	index = 0
): Content[] {
	// QR code — แสดงเฉพาะ INSTRUCTOR view (เหมือนกับ full mode)
	const isInstructor = chunk[0]?.viewMode === 'INSTRUCTOR';
	const showQr = isInstructor && typeof window !== 'undefined';
	const qrUrl = showQr ? window.location.origin + '/staff/timetable' : '';
	const qrCornerBlock: Column = showQr
		? {
				width: 70,
				stack: [
					{ qr: qrUrl, fit: 65, alignment: 'center' },
					{
						text: 'สแกนดูตาราง',
						fontSize: 9,
						color: '#6b7280',
						alignment: 'center',
						margin: [0, 1, 0, 0]
					}
				]
			}
		: { text: '', width: 40 };

	// Page heading complements each mini timetable’s external school/owner header.
	// Fixed side columns and gaps leave an explicit middle width, even for unbroken school names.
	// (spacer ซ้ายกว้างเท่า QR ขวา เพื่อ balance)
	const sideColWidth = showQr ? 70 : 40;
	const titleWidth = 595.28 - 20 - 2 * 10 - 2 * sideColWidth;
	const titleBlock: ContentColumns = {
		columns: [
			{ text: '', width: sideColWidth },
			{
				stack: [
					{
						stack: wrapThaiToLines(pageHeaderTitle, titleWidth, 16, 'bold')
							.split('\n')
							.map((text) => ({
								text: text || ' ',
								fontSize: 16,
								bold: true,
								noWrap: true,
								color: '#1e3a8a',
								alignment: 'center'
							}))
					},
					{
						stack: wrapThaiToLines(pageHeaderSubTitle, titleWidth, 16, 'normal')
							.split('\n')
							.map((text) => ({
								text: text || ' ',
								fontSize: 16,
								noWrap: true,
								color: '#4b5563',
								alignment: 'center'
							})),
						margin: [0, 1, 0, 0]
					}
				],
				width: titleWidth
			},
			qrCornerBlock
		],
		columnGap: 10,
		margin: [0, 0, 0, 8],
		...(isFirst ? {} : { pageBreak: 'before' })
	};

	// แต่ละ mini เพิ่ม bottom margin 8pt เพื่อ separation ใน stack
	const minis: Content[] = chunk.map((p, i) => {
		const mini = buildMiniTable(
			p,
			PORTRAIT_MINI_AREA_WIDTH,
			logo,
			schoolName,
			index * MINIS_PER_PORTRAIT_PAGE + i
		);
		return { ...mini, margin: [0, 0, 0, 8] };
	});

	// Newspaper order: index 0,2,4 → ซ้าย, 1,3,5 → ขวา
	const leftCol = minis.filter((_, i) => i % 2 === 0);
	const rightCol = minis.filter((_, i) => i % 2 === 1);

	return [
		titleBlock,
		{
			columns: [
				{ stack: leftCol, width: '*' },
				{ stack: rightCol, width: '*' }
			],
			columnGap: 10
		},
		{
			columns: [
				{ text: `ข้อมูล ณ วันที่ ${new Date().toLocaleDateString('th-TH')}`, style: 'footer' },
				{ text: 'SchoolOrbit TimeTable', style: 'footer', alignment: 'right' }
			],
			margin: [0, 8, 0, 0]
		}
	];
}

export interface GeneratePdfOptions {
	/** 'full' = 1 ตาราง/หน้า A4 landscape (default, รายละเอียดเต็ม)
	 *  'portrait-2col' = หลายตาราง/หน้า A4 portrait, 2 คอลัมเรียงลงมา (สำหรับเปรียบเทียบ) */
	layout?: 'full' | 'portrait-2col';
}

export const generateTimetablePDF = async (
	pages: TimetablePage[],
	fileName?: string,
	options?: GeneratePdfOptions
) => {
	if (pages.length === 0) return;
	const layout = options?.layout ?? 'full';

	// โหลด TH Sarabun New สำหรับ canvas-based text measurement (wrap แม่นยำ)
	// + load pdfmake พร้อมกัน
	const [pdfMakeModule] = await Promise.all([
		import('pdfmake/build/pdfmake'),
		ensureTHSarabunNewMeasurement()
	]);
	const pdfMake = pdfMakeModule.default;

	pdfMake.fonts = {
		THSarabunNew: {
			normal: window.location.origin + '/fonts/THSarabunNew.ttf',
			bold: window.location.origin + '/fonts/THSarabunNew-Bold.ttf',
			italics: window.location.origin + '/fonts/THSarabunNew-Italic.ttf',
			bolditalics: window.location.origin + '/fonts/THSarabunNew-BoldItalic.ttf'
		}
	};

	// Read public branding through the File Platform delivery flow so pdfmake receives real bytes.
	const schoolInfo = await getRequiredPublicSchoolInfo();
	const publicSchoolName = schoolInfo.schoolName?.trim() ?? '';
	const schoolName =
		publicSchoolName && !publicSchoolName.startsWith('โรงเรียน')
			? `โรงเรียน${publicSchoolName}`
			: publicSchoolName;
	const logoDataUrl = await loadTimetablePdfLogoDataUrl({
		getLogoFileId: async () => schoolInfo.logoFileId,
		downloadLogo: downloadPublicFile,
		readLogo: blobToDataUrl
	});

	let logo: TimetablePdfLogo | null = null;
	if (logoDataUrl) {
		const image = new Image();
		image.src = logoDataUrl;
		await image.decode();
		if (!image.naturalWidth || !image.naturalHeight)
			throw new Error('อ่านขนาดตราโรงเรียนไม่สำเร็จ');
		logo = { dataUrl: logoDataUrl, aspectRatio: image.naturalWidth / image.naturalHeight };
	}
	let content: Content[];
	if (layout === 'portrait-2col') {
		// chunk pages ละ MINIS_PER_PORTRAIT_PAGE → 1 PDF page = หลาย mini-tables
		const chunks: TimetablePage[][] = [];
		for (let i = 0; i < pages.length; i += MINIS_PER_PORTRAIT_PAGE) {
			chunks.push(pages.slice(i, i + MINIS_PER_PORTRAIT_PAGE));
		}
		// page header (1 ครั้ง/หน้า) — title generic ตาม viewMode, subTitle ใช้ของหน้าแรก
		const isClassroom = (pages[0].viewMode ?? 'CLASSROOM') === 'CLASSROOM';
		const pageHeaderTitle = schoolName;
		const pageHeaderSubTitle = `${isClassroom ? 'ตารางเรียน' : 'ตารางสอน'}${pages[0].headerContext}`;
		content = chunks.flatMap((chunk, i) =>
			buildPortraitPageContent(
				chunk,
				i === 0,
				logo,
				schoolName,
				pageHeaderTitle,
				pageHeaderSubTitle,
				i
			)
		);
	} else {
		content = pages.flatMap((page, i) => buildPageContent(page, i === 0, logo, schoolName, i));
	}

	const docDefinition: TDocumentDefinitions = {
		pageSize: 'A4',
		// portrait mode: 2-col stacked minis; landscape: 1 full-page table
		pageOrientation: layout === 'portrait-2col' ? 'portrait' : 'landscape',
		// ลด margin ซ้าย-ขวาเหลือน้อยสุด → table มีที่ให้กว้างที่สุด
		pageMargins: [10, 30, 10, 20],
		content,
		pageBreakBefore: keepTimetableHeaderWithGrid,
		styles: {
			header: { fontSize: 16, bold: true, color: '#1e3a8a' },
			subheader: { fontSize: 16, color: '#4b5563' },
			footer: { fontSize: 11, color: '#9ca3af' }
		},
		defaultStyle: { font: 'THSarabunNew', color: '#000000' }
	};

	const pdf = pdfMake.createPdf(docDefinition);
	await pdf.download(`${fileName ?? pages[0].title}.pdf`);
};
