import type { SupervisionObservationReview } from '#lib/api/supervision.js';
import type { Content, TableCell, TDocumentDefinitions } from 'pdfmake/interfaces';
import { supervisionQualityLevels } from '#lib/utils/supervision-rubric.js';
import {
	projectSupervisionReview,
	reviewAverageScoreLabel,
	reviewRatingColumns
} from '#lib/supervision/review-result.js';

interface ReportHeading {
	schoolName?: string;
	logo?: string | null;
	academicYear?: number;
	academicTerm?: string;
}

const schoolDate = new Intl.DateTimeFormat('th-TH', {
	dateStyle: 'long',
	timeZone: 'Asia/Bangkok'
});
const schoolTime = new Intl.DateTimeFormat('th-TH', {
	timeStyle: 'short',
	timeZone: 'Asia/Bangkok'
});
const thaiWords = new Intl.Segmenter('th', { granularity: 'word' });

function wrapThai(text: string): string {
	return text.replace(/[\u0e00-\u0e7f]+/gu, (words) =>
		Array.from(thaiWords.segment(words), ({ segment }) => segment).join('\u200b')
	);
}

function pdfText(value?: string | null): string {
	return wrapThai(value?.trim() ?? '');
}

function quietDate(value: string, formatter: Intl.DateTimeFormat): string {
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? '' : formatter.format(date);
}

function fact(label: string, value?: string | null): string {
	return value?.trim() ? `${label} ${value.trim()}` : '';
}

function sectionHeading(text: string): Content {
	return { text: pdfText(text), style: 'sectionHeading', headlineLevel: 1 };
}

// The short downward leg and longer upward leg stay inside the outlined box.
const ratingTick = `<svg xmlns="http://www.w3.org/2000/svg" width="13" height="12" viewBox="0 0 13 12">
  <rect x="0.8" y="0.55" width="11.4" height="10.9" rx="1" fill="none" stroke="#4b5563" stroke-width="0.55" />
  <path d="M2.8 6.05 L5.25 8.55 L10.25 3.05" fill="none" stroke="#111827" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
</svg>`;

function checkmark(): TableCell {
	return { svg: ratingTick, alignment: 'center', margin: [0, 1, 0, 0] };
}

type ReviewView = ReturnType<typeof projectSupervisionReview>;

function rubricTable(view: ReviewView, scale: number[], aggregate: boolean): Content {
	const scoreColumnCount = scale.length;
	const fill = Array.from({ length: scoreColumnCount }, () => '');
	const headerRows = scoreColumnCount ? 2 : 1;
	const body: TableCell[][] = [
		[
			{ text: 'หัวข้อการประเมิน', bold: true, rowSpan: headerRows },
			...(scoreColumnCount
				? [
						{
							text: 'ระดับคุณภาพ',
							bold: true,
							colSpan: scoreColumnCount,
							alignment: 'center' as const
						},
						...fill.slice(1)
					]
				: []),
			{
				text: aggregate ? 'คะแนนเฉลี่ย / ข้อเสนอแนะ' : 'คะแนน / ข้อเสนอแนะ',
				bold: true,
				alignment: 'center',
				rowSpan: headerRows
			}
		]
	];
	if (scoreColumnCount)
		body.push([
			'',
			...scale.map((score) => ({ text: String(score), bold: true, alignment: 'center' as const })),
			''
		]);
	for (const section of view.sections) {
		body.push([
			{
				text: [section.title, section.description].filter(Boolean).map(pdfText).join('\n'),
				bold: true,
				fillColor: '#f3f4f6',
				colSpan: scoreColumnCount + 2
			},
			...fill,
			''
		]);
		for (const item of section.items) {
			const projected = view.items.get(item.localId);
			const rating = projected?.rating;
			const heading = [item.label, item.description].filter(Boolean).map(pdfText).join('\n');
			if (item.itemType === 'text') {
				body.push([
					{
						text: [heading, pdfText(projected?.text)].filter(Boolean).join('\n'),
						colSpan: scoreColumnCount + 2
					},
					...fill,
					''
				]);
				continue;
			}
			body.push([
				{ text: heading },
				...scale.map((score) => (rating === score ? checkmark() : '')),
				{
					text: [rating == null ? '' : reviewAverageScoreLabel(rating), pdfText(projected?.text)]
						.filter(Boolean)
						.join('\n'),
					alignment: projected?.text ? 'left' : 'center'
				}
			]);
		}
	}
	return {
		table: {
			headerRows,
			keepWithHeaderRows: 1,
			widths: ['*', ...scale.map((score) => Math.max(19, String(score).length * 5 + 3)), 98],
			body
		},
		layout: {
			hLineWidth: () => 0.55,
			vLineWidth: () => 0.55,
			hLineColor: () => '#9ca3af',
			vLineColor: () => '#9ca3af',
			fillColor: (row) => (row < headerRows ? '#e5e7eb' : null)
		}
	};
}

function qualityCriteria(qualityLabel: string): Content {
	return {
		table: {
			widths: [15, '*'],
			body: supervisionQualityLevels.map(({ minimum, label }, index) => {
				const upper = supervisionQualityLevels[index - 1]?.minimum;
				const range =
					minimum === null
						? `ต่ำกว่า ${upper}%`
						: upper == null
							? `${minimum}% ขึ้นไป`
							: `${minimum}% ถึงต่ำกว่า ${upper}%`;
				return [
					label === qualityLabel ? checkmark() : '',
					{ text: `${range} = ${label}`, bold: label === qualityLabel }
				];
			})
		},
		layout: 'noBorders'
	};
}

function scoreSummary(view: ReviewView): Content {
	const { summary, averageRating } = view;
	const facts = [
		`ตอบแบบคะแนน ${summary.answeredRatingCount} / ${summary.ratingItemCount} ข้อ`,
		summary.ratingItemCount > 0
			? `รวมคะแนนทั้งหมด ${reviewAverageScoreLabel(summary.totalScore)} / ${summary.maxScore}`
			: '',
		averageRating == null ? '' : `คะแนนเฉลี่ย ${reviewAverageScoreLabel(averageRating)}`,
		summary.percentage == null
			? ''
			: `คิดเป็นร้อยละ ${summary.percentage.toFixed(2)}% · ระดับคุณภาพ ${summary.qualityLabel}`
	];
	return { text: facts.filter(Boolean).join('     '), bold: true, margin: [0, 5, 0, 8] };
}

function signature(label: string, name?: string | null, role?: string | null): Content {
	return {
		alignment: 'center',
		margin: [0, 12, 0, 0],
		unbreakable: true,
		stack: [
			{ text: `ลงชื่อ ....................................... ${label}` },
			...(name?.trim() ? [{ text: `(${pdfText(name)})` }] : []),
			...(role?.trim() ? [{ text: pdfText(role) }] : [])
		]
	};
}

export function buildSupervisionReport(
	review: SupervisionObservationReview,
	heading: ReportHeading
): TDocumentDefinitions {
	const { observation, template } = review;
	const submitted = review.evaluatorResults.filter((result) => result.status === 'submitted');
	const views = [
		{ title: 'สรุปผลการนิเทศ', projection: projectSupervisionReview(review), aggregate: true },
		...(submitted.length > 1
			? submitted.map((evaluator) => ({
					title: fact('ผลการประเมินโดย', evaluator.evaluatorDisplayName) || 'ผลรายผู้ประเมิน',
					projection: projectSupervisionReview(review, evaluator),
					aggregate: false
				}))
			: [])
	];
	const scale = reviewRatingColumns(template.ratingMin, template.ratingMax);
	const context = [
		heading.academicTerm,
		heading.academicYear == null ? '' : `ปีการศึกษา ${heading.academicYear}`
	]
		.filter(Boolean)
		.join(' · ');
	const acknowledgement = observation.actions
		.filter(
			({ actionKind }) =>
				actionKind === 'acknowledged' || actionKind === 'acknowledged_with_comment'
		)
		.toSorted((first, second) => second.createdAt.localeCompare(first.createdAt))[0];
	const names = submitted
		.map((evaluator) =>
			[evaluator.evaluatorDisplayName, evaluator.roleLabel].filter(Boolean).join(' · ')
		)
		.filter(Boolean);
	const signatures = [
		signature('ผู้รับการนิเทศ', observation.observedDisplayName),
		...(submitted.length
			? submitted.map((evaluator) =>
					signature('ผู้นิเทศ', evaluator.evaluatorDisplayName, evaluator.roleLabel)
				)
			: [signature('ผู้นิเทศ')])
	];
	return {
		info: { title: 'แบบนิเทศการจัดการเรียนรู้' },
		pageSize: 'A4',
		pageOrientation: 'portrait',
		pageMargins: [34, 34, 34, 36],
		defaultStyle: { font: 'THSarabunNew', fontSize: 14, color: '#111827' },
		styles: {
			title: { fontSize: 23, bold: true, alignment: 'center' },
			sectionHeading: { fontSize: 17, bold: true, margin: [0, 9, 0, 3] }
		},
		footer: (current, total) => ({
			text: `หน้า ${current} / ${total}`,
			alignment: 'right',
			fontSize: 12,
			margin: [34, 7, 34, 0]
		}),
		pageBreakBefore: (node, nodes) =>
			node.headlineLevel === 1 && nodes.getFollowingNodesOnPage().length === 0,
		content: [
			...(heading.logo
				? [{ image: heading.logo, fit: [46, 49] as [number, number], alignment: 'center' as const }]
				: []),
			{ text: 'แบบนิเทศการจัดการเรียนรู้', style: 'title' },
			...(context ? [{ text: pdfText(context), bold: true, alignment: 'center' as const }] : []),
			...(heading.schoolName
				? [{ text: pdfText(heading.schoolName), alignment: 'center' as const }]
				: []),
			{ text: pdfText(template.title), alignment: 'center', margin: [0, 2, 0, 9] },
			{
				text: [
					fact('ชื่อผู้รับการนิเทศ', observation.observedDisplayName),
					fact('ผู้นิเทศ', names.join(', '))
				]
					.filter(Boolean)
					.map(pdfText)
					.join('\n')
			},
			...observation.periods
				.toSorted((left, right) => left.position - right.position)
				.map((period): Content => {
					const { manualLesson, lessonSnapshot } = period;
					const date = quietDate(period.observedAt, schoolDate);
					const start = quietDate(period.observedAt, schoolTime);
					const end = period.endsAt ? quietDate(period.endsAt, schoolTime) : '';
					return {
						text: [
							fact('รายวิชา', lessonSnapshot.subjectName || manualLesson?.subjectName),
							fact('ชั้น', lessonSnapshot.classroomLabel || manualLesson?.classroomLabel),
							fact('ห้อง', lessonSnapshot.roomLabel || manualLesson?.roomLabel),
							fact('วันที่สอน', date),
							lessonSnapshot.periodLabel?.trim() || manualLesson?.periodLabel?.trim(),
							fact('เวลา', start ? `${start}${end ? `–${end}` : ''} น.` : '')
						]
							.filter(Boolean)
							.map(pdfText)
							.join('    '),
						margin: [0, 2, 0, 0]
					};
				}),
			{
				text: pdfText(
					`เกณฑ์คะแนน ${template.ratingMin}–${template.ratingMax}${scale.length ? ' · เครื่องหมายในช่องแสดงระดับคะแนนที่ตรงกับผลการประเมิน' : ''}`
				),
				margin: [0, 6, 0, 0]
			},
			...views.flatMap(({ title, projection, aggregate }) => [
				sectionHeading(title),
				rubricTable(projection, scale, aggregate),
				scoreSummary(projection)
			]),
			sectionHeading('เกณฑ์สรุประดับคุณภาพ'),
			qualityCriteria(views[0].projection.summary.qualityLabel),
			...(acknowledgement
				? [
						sectionHeading('ผลการรับทราบ'),
						{
							text: pdfText(
								[
									'รับทราบผลแล้ว',
									quietDate(acknowledgement.createdAt, schoolDate),
									quietDate(acknowledgement.createdAt, schoolTime)
								]
									.filter(Boolean)
									.join(' ')
							)
						},
						...(acknowledgement.comment?.trim() ? [{ text: pdfText(acknowledgement.comment) }] : [])
					]
				: []),
			...signatures.reduce<Content[]>((rows, _, index) => {
				if (index % 2 === 0)
					rows.push({ columns: [signatures[index], signatures[index + 1] ?? ''] });
				return rows;
			}, [])
		]
	};
}
