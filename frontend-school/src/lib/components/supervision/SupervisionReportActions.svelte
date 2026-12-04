<script lang="ts">
	import { page } from '$app/state';
	import { onDestroy } from 'svelte';
	import { Download } from '@lucide/svelte';
	import { getAcademicContextStore } from '#lib/academic-context/store.js';
	import { getSupervisionObservationReview } from '#lib/api/supervision.js';
	import { isAbortError, LatestRequest } from '#lib/async/latest-request.js';
	import { appIdentityKey } from '#lib/auth/settled-user.js';
	import { LoadingButton } from '#lib/components/app-state/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { authStore } from '#lib/stores/auth.js';
	import { userPermissions } from '#lib/stores/permissions.js';
	import {
		isFinalizedSupervisionStatus,
		matchesReviewTarget,
		type SupervisionReportTarget
	} from '#lib/supervision/review-result.js';

	let {
		target,
		summaryHref,
		onOpenSummary,
		getScope = () => ''
	}: {
		target: SupervisionReportTarget;
		summaryHref?: string;
		onOpenSummary?: () => void;
		getScope?: () => string;
	} = $props();
	const academicContext = getAcademicContextStore();
	const downloadRequest = new LatestRequest();
	let downloading = $state(false);
	let error = $state('');
	let activeScope = '';

	function currentScope() {
		return JSON.stringify([
			appIdentityKey(),
			page.url.href,
			getScope(),
			target.id,
			target.academicYearId,
			target.academicTermId,
			target.cycleId,
			target.observedUserId
		]);
	}

	$effect.pre(() => {
		void $authStore;
		void $userPermissions;
		const scope = currentScope();
		if (scope === activeScope) return;
		activeScope = scope;
		downloadRequest.abort();
		downloading = false;
		error = '';
	});
	onDestroy(() => downloadRequest.abort());

	async function downloadReport() {
		if (downloading || !appIdentityKey()) return;
		const { revision, signal } = downloadRequest.begin();
		const scope = currentScope();
		const requested = { ...target };
		const isCurrent = () => downloadRequest.isCurrent(revision) && scope === currentScope();
		downloading = true;
		error = '';
		try {
			const review = await getSupervisionObservationReview(requested.id, {
				signal,
				requestFetch: (input, init) => fetch(input, { ...init, cache: 'no-store' })
			});
			if (!isCurrent()) return;
			if (
				!matchesReviewTarget(review.observation, requested) ||
				!review.observation.canReview ||
				!isFinalizedSupervisionStatus(review.observation.status)
			) {
				error = 'ดาวน์โหลดได้เฉพาะผลนิเทศที่เสร็จสิ้นและคุณมีสิทธิ์เข้าถึง';
				return;
			}
			const { generateSupervisionPdf, saveSupervisionPdf } =
				await import('#lib/supervision/report-download.js');
			if (!isCurrent()) return;
			const blob = await generateSupervisionPdf(review, $academicContext.options, signal);
			if (isCurrent()) saveSupervisionPdf(blob);
		} catch (downloadError) {
			if (isCurrent() && !isAbortError(downloadError))
				error = 'ดาวน์โหลดรายงานไม่สำเร็จ กรุณาลองอีกครั้ง';
		} finally {
			if (isCurrent()) downloading = false;
		}
	}
</script>

<div class="min-w-0 space-y-1">
	<div class="flex flex-wrap items-center gap-2">
		{#if summaryHref}
			<Button
				size="sm"
				variant="outline"
				href={summaryHref}
				data-sveltekit-preload-data={false}
				data-sveltekit-preload-code="hover">ดูข้อมูลสรุป</Button
			>
		{:else if onOpenSummary}
			<Button size="sm" variant="outline" onclick={onOpenSummary}>ดูข้อมูลสรุป</Button>
		{/if}
		<LoadingButton
			size="sm"
			variant="outline"
			type="button"
			loading={downloading}
			loadingLabel="กำลังเตรียม PDF…"
			onclick={downloadReport}
		>
			<Download class="size-4" aria-hidden="true" />
			ดาวน์โหลด PDF
		</LoadingButton>
	</div>
	{#if error}
		<p class="text-sm text-destructive" role="alert">{error}</p>
	{/if}
</div>
