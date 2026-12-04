import type { AcademicContextOptionsResponse } from '#lib/api/academic-context.js';
import { downloadPublicFile } from '#lib/api/files.js';
import { getRequiredPublicSchoolInfo } from '#lib/api/school.js';
import type { SupervisionObservationReview } from '#lib/api/supervision.js';
import { blobToDataUrl, loadTimetablePdfLogoDataUrl } from '#lib/utils/timetable-pdf-logo.js';
import { buildSupervisionReport } from '#lib/supervision/report-document.js';
import { ensureTHSarabunNewMeasurement } from '#lib/utils/pdf.js';

async function rasterizeLogo(source: string): Promise<string> {
	const image = new Image();
	image.src = source;
	await image.decode();
	const scale = Math.min(1, 192 / Math.max(image.naturalHeight, image.naturalWidth));
	const canvas = document.createElement('canvas');
	canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
	canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
	const context = canvas.getContext('2d');
	if (!context) throw new Error('ไม่สามารถเตรียมตราโรงเรียนได้');
	context.drawImage(image, 0, 0, canvas.width, canvas.height);
	return canvas.toDataURL('image/png');
}

export async function generateSupervisionPdf(
	review: SupervisionObservationReview,
	options: AcademicContextOptionsResponse | null,
	signal: AbortSignal
): Promise<Blob> {
	const [{ default: pdfMake }, school] = await Promise.all([
		import('pdfmake/build/pdfmake'),
		getRequiredPublicSchoolInfo({ signal }),
		ensureTHSarabunNewMeasurement()
	]);
	signal.throwIfAborted();
	const logoDataUrl = await loadTimetablePdfLogoDataUrl({
		getLogoFileId: async () => school.logoFileId,
		downloadLogo: (fileId) => downloadPublicFile(fileId, signal),
		readLogo: blobToDataUrl
	});
	signal.throwIfAborted();
	const logo = logoDataUrl ? await rasterizeLogo(logoDataUrl) : null;
	signal.throwIfAborted();
	const { origin } = window.location;
	pdfMake.addFonts({
		THSarabunNew: {
			normal: `${origin}/fonts/THSarabunNew.ttf`,
			bold: `${origin}/fonts/THSarabunNew-Bold.ttf`,
			italics: `${origin}/fonts/THSarabunNew-Italic.ttf`,
			bolditalics: `${origin}/fonts/THSarabunNew-BoldItalic.ttf`
		}
	});
	const { observation } = review;
	const year = options?.years.find((item) => item.id === observation.academicYearId);
	const term = options?.terms.find(
		(item) =>
			item.id === observation.academicTermId && item.academicYearId === observation.academicYearId
	);
	const name = school.schoolName?.trim();
	const schoolName = name && !name.startsWith('โรงเรียน') ? `โรงเรียน${name}` : name;
	return pdfMake
		.createPdf(
			buildSupervisionReport(review, {
				logo,
				schoolName,
				academicYear: year?.year,
				academicTerm: term?.name
			})
		)
		.getBlob();
}

export function saveSupervisionPdf(blob: Blob): void {
	const url = URL.createObjectURL(blob);
	const link = document.createElement('a');
	link.href = url;
	link.download = 'แบบนิเทศการจัดการเรียนรู้.pdf';
	link.click();
	setTimeout(() => URL.revokeObjectURL(url), 30_000);
}
