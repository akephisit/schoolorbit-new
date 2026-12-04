import type {
	SupervisionObservation,
	SupervisionObservationReview,
	SupervisionObservationStatus,
	SupervisionReviewEvaluatorResult
} from '#lib/api/supervision.js';
import {
	calculateRubricDraftSummary,
	type RubricResponseDraft
} from '#lib/utils/supervision-rubric.js';

export const finalizedSupervisionStatuses = ['completed', 'acknowledged'] as const;

export function isFinalizedSupervisionStatus(
	status?: SupervisionObservationStatus | null
): boolean {
	return status === 'completed' || status === 'acknowledged';
}

export function observationResultsReleased(status: SupervisionObservationStatus): boolean {
	return status === 'published' || isFinalizedSupervisionStatus(status);
}

export function supervisionAcknowledgement(observation: SupervisionObservation) {
	return observation.actions
		.filter(
			({ actionKind }) =>
				actionKind === 'acknowledged' || actionKind === 'acknowledged_with_comment'
		)
		.toSorted((first, second) => second.createdAt.localeCompare(first.createdAt))[0];
}

export type SupervisionReportTarget = Pick<SupervisionObservation, 'id' | 'academicYearId'> &
	Partial<Pick<SupervisionObservation, 'academicTermId' | 'cycleId' | 'observedUserId'>>;

export function matchesReviewTarget(
	observation: SupervisionObservation,
	target: SupervisionReportTarget
): boolean {
	return (
		observation.id === target.id &&
		observation.academicYearId === target.academicYearId &&
		(!target.academicTermId || observation.academicTermId === target.academicTermId) &&
		(!target.cycleId || observation.cycleId === target.cycleId) &&
		(!target.observedUserId || observation.observedUserId === target.observedUserId)
	);
}

export function reviewRatingColumns(min: number, max: number): number[] {
	const levels = max - min + 1;
	const columnWidth = Math.max(19, Math.max(String(min).length, String(max).length) * 5 + 3);
	// Wide scales retain the exact numeric score instead of adding unreadable columns.
	return levels > 10 || levels * (columnWidth + 9) > 330
		? []
		: Array.from({ length: levels }, (_, index) => max - index);
}

export function reviewAverageScoreLabel(score?: number | null): string {
	return score == null ? '-' : score.toFixed(2);
}

export function projectSupervisionReview(
	review: SupervisionObservationReview,
	evaluator?: SupervisionReviewEvaluatorResult | null
) {
	const { template } = review;
	const byOrder = <T extends { sortOrder: number }>(left: T, right: T) =>
		left.sortOrder - right.sortOrder;
	const sections = template.sections.toSorted(byOrder).map((section) => ({
		localId: section.id,
		title: section.title,
		description: section.description ?? '',
		sortOrder: section.sortOrder,
		items: section.items.toSorted(byOrder).map((item) => ({
			localId: item.id,
			label: item.label,
			description: item.description ?? '',
			itemType: item.itemType,
			required: item.required,
			sortOrder: item.sortOrder
		}))
	}));
	const summaries = new Map(review.itemSummaries.map((item) => [item.templateItemId, item]));
	const responses = new Map(evaluator?.responses.map((item) => [item.templateItemId, item]));
	const comments = new Map<string, string[]>();
	for (const result of evaluator ? [evaluator] : review.evaluatorResults) {
		for (const response of result.responses) {
			const comment = response.textResponse?.trim();
			if (!comment) continue;
			const existing = comments.get(response.templateItemId) ?? [];
			existing.push(comment);
			comments.set(response.templateItemId, existing);
		}
	}
	const items = new Map(
		sections.flatMap((section) =>
			section.items.map(({ localId }) => {
				const summary = summaries.get(localId);
				return [
					localId,
					{
						rating:
							(evaluator ? responses.get(localId)?.ratingScore : summary?.averageRating) ?? null,
						text: comments.get(localId)?.join('\n\n') ?? '',
						responseCount: summary?.responseCount ?? 0
					}
				] as const;
			})
		)
	);
	const drafts: Record<string, RubricResponseDraft> = Object.fromEntries(
		Array.from(items, ([id, item]) => [
			id,
			{ ratingScore: item.rating == null ? '' : String(item.rating), textResponse: item.text }
		])
	);
	return {
		sections,
		items,
		drafts,
		averageRating: evaluator ? evaluator.averageRating : review.averageRating,
		summary: calculateRubricDraftSummary(sections, drafts, template.ratingMax)
	};
}
