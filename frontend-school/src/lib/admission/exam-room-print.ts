import type { ExamRoomGroup } from '#lib/api/admission.js';

// Printable exam-room documents are written into a same-origin popup. Applicant names and
// other values come from public admission submissions, so every value is HTML-escaped.
const HTML_ESCAPES: Record<string, string> = {
	'&': '&amp;',
	'<': '&lt;',
	'>': '&gt;',
	'"': '&quot;',
	"'": '&#39;'
};

export function escapeHtml(value: unknown): string {
	return String(value ?? '').replace(/[&<>"']/g, (character) => HTML_ESCAPES[character]);
}

const PRINT_ON_LOAD = `<script>window.onload=function(){window.print()}</${'script'}>`;

export function examRoomPrintDocument(roundName: string | undefined, group: ExamRoomGroup): string {
	const rows = group.seats
		.map(
			(seat) => `<tr>
				<td>${escapeHtml(seat.examId ?? seat.applicationNumber)}</td>
				<td style="text-align:center">${escapeHtml(seat.seatNumber)}</td>
				<td>${escapeHtml(seat.fullName)}</td>
				<td>${escapeHtml(seat.nationalId)}</td>
				<td>${escapeHtml(seat.trackName)}</td>
			</tr>`
		)
		.join('');
	const building = group.buildingName ? ` (${escapeHtml(group.buildingName)})` : '';
	return `<!DOCTYPE html><html><head>
			<meta charset="utf-8">
			<title>รายชื่อ ${escapeHtml(group.roomName)}</title>
			<style>
				body{font-family:'Sarabun',sans-serif;font-size:14px;padding:20px}
				h2{margin-bottom:4px}h3{margin-bottom:16px;font-weight:normal}
				table{border-collapse:collapse;width:100%}
				th,td{border:1px solid #ccc;padding:6px 10px}
				th{background:#f5f5f5;font-weight:600}
				@media print{body{padding:0}}
			</style>
		</head><body>
			<h2>${escapeHtml(roundName)}</h2>
			<h3>ห้องสอบ: <strong>${escapeHtml(group.roomName)}</strong>${building} — ความจุ ${escapeHtml(group.capacity)} ที่นั่ง</h3>
			<table>
				<thead><tr><th>เลขประจำตัวสอบ</th><th>ที่นั่ง</th><th>ชื่อ-นามสกุล</th><th>เลขบัตรประชาชน</th><th>สาย</th></tr></thead>
				<tbody>${rows}</tbody>
			</table>
			<p style="margin-top:12px;color:#666">รวม ${group.seats.length} คน</p>
			${PRINT_ON_LOAD}
		</body></html>`;
}

export function admitCardsPrintDocument(
	roundName: string | undefined,
	examDate: string,
	groups: ExamRoomGroup[]
): string {
	const cards = groups
		.flatMap((group) =>
			group.seats.map(
				(seat) => `
			<div style="border:2px solid #333;padding:16px;margin:8px;width:280px;display:inline-block;vertical-align:top;font-size:13px;font-family:'Sarabun',sans-serif">
				<div style="font-weight:bold;font-size:15px;margin-bottom:10px">${escapeHtml(roundName)}</div>
				<table style="width:100%;font-size:13px">
					<tr><td style="color:#555;padding:2px 0">ชื่อ-นามสกุล</td><td style="font-weight:600">${escapeHtml(seat.fullName)}</td></tr>
					<tr><td style="color:#555;padding:2px 0">เลขประจำตัวสอบ</td><td style="font-weight:700;color:#1d4ed8;font-size:15px">${escapeHtml(seat.examId ?? seat.applicationNumber)}</td></tr>
					<tr><td style="color:#555;padding:2px 0">สายการเรียน</td><td style="font-weight:600">${escapeHtml(seat.trackName ?? '-')}</td></tr>
					<tr><td style="color:#555;padding:2px 0">ห้องสอบ</td><td style="font-weight:600">${escapeHtml(group.roomName)}</td></tr>
					<tr><td style="color:#555;padding:2px 0">เลขที่นั่ง</td><td style="font-weight:600">${escapeHtml(seat.seatNumber)}</td></tr>
					<tr><td style="color:#555;padding:2px 0">วันสอบ</td><td>${escapeHtml(examDate)}</td></tr>
				</table>
			</div>`
			)
		)
		.join('');
	return `<!DOCTYPE html><html><head>
			<meta charset="utf-8"><title>บัตรสอบ</title>
			<style>body{padding:16px}@media print{@page{margin:8mm}}</style>
		</head><body>${cards}
			${PRINT_ON_LOAD}
		</body></html>`;
}
