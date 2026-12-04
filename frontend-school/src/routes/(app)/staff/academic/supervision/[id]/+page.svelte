<script lang="ts">
	import { onDestroy, tick, untrack } from 'svelte';
	import { page } from '$app/state';
	import { appIdentityKey } from '#lib/auth/settled-user.js';
	import SupervisionLessonPicker from '#lib/components/supervision/SupervisionLessonPicker.svelte';
	import SupervisionSavedPeriods from '#lib/components/supervision/SupervisionSavedPeriods.svelte';
	import SupervisionRequestReview from '#lib/components/supervision/SupervisionRequestReview.svelte';
	import SupervisionReportActions from '#lib/components/supervision/SupervisionReportActions.svelte';
	import { createSupervisionRequestReview } from '#lib/supervision/request-review.svelte.js';
	import { useSupervisionObservationWrites } from '#lib/supervision/observation-writes.js';
	import {
		isFinalizedSupervisionStatus,
		matchesReviewTarget,
		observationResultsReleased,
		projectSupervisionReview,
		reviewAverageScoreLabel,
		reviewRatingColumns,
		supervisionAcknowledgement
	} from '#lib/supervision/review-result.js';
	import {
		supervisionHomeLabel,
		supervisionHomePath
	} from '#lib/supervision/workspace-navigation.js';
	import {
		schoolCivilDate,
		cycleDateRangeError,
		cycleDateRangeLabel,
		type SupervisionLessonSelection
	} from '#lib/supervision/booking-range.js';
	import {
		savedLessonLabels,
		savedPeriodSourceLabel
	} from '#lib/supervision/supervision-presentation.js';
	import {
		supervisionStatusLabel as statusLabel,
		currentReturnReason
	} from '#lib/supervision/supervision-presentation.js';
	import SupervisionWorkflow from '#lib/components/supervision/SupervisionWorkflow.svelte';
	import { isAbortError, LatestRequest } from '#lib/async/latest-request.js';
	import { captureRouteLoad } from '#lib/navigation/route-load.js';
	import { academicContextualMenuPath } from '#lib/academic-context/route-context.js';
	import {
		resolveSupervisionRead,
		waitForSupervisionAccess,
		SUPERVISION_OBSERVATION_READ_PERMISSIONS
	} from '#lib/supervision/supervision-access.js';
	import {
		CalendarClock,
		Check,
		ChevronsUpDown,
		LockKeyhole,
		RefreshCw,
		Trash2,
		UserCheck
	} from '@lucide/svelte';
	import { toast } from 'svelte-sonner';
	import { getAcademicContextStore } from '#lib/academic-context/store.js';
	import {
		cancelRequestedSupervisionObservation,
		cancelSupervisionObservation,
		getSupervisionEvaluatorAvailability,
		getSupervisionObservation,
		getSupervisionObservationReview,
		getSupervisionTemplateSummary,
		getSupervisionCycle,
		replaceSupervisionObservationEvaluators,
		resubmitSupervisionObservationRequest,
		updateRequestedSupervisionObservation,
		updateSupervisionObservation,
		type SupervisionCycle,
		type SupervisionEvaluatorAvailability,
		type SupervisionEvaluator,
		type SupervisionObservation,
		type SupervisionObservationReview,
		type SupervisionObservationStatus,
		type SupervisionTemplateSummary
	} from '#lib/api/supervision.js';
	import {
		qualityLevelFromPercentage,
		sectionRubricProgress
	} from '#lib/utils/supervision-rubric.js';
	import { PERMISSIONS } from '#lib/permissions/registry.js';
	import { authStore } from '#lib/stores/auth.js';
	import { can, userPermissions } from '#lib/stores/permissions.js';
	import { cn } from '#lib/utils.js';
	import { PageShell } from '#lib/components/app-layout/index.js';
	import { LoadingButton, PageSkeleton, PageState } from '#lib/components/app-state/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Command from '#lib/components/ui/command/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import type { PageData } from './$types';

	type DetailItem = {
		label: string;
		value: string;
	};

	type ReviewIntent = 'released' | 'finalized' | 'linked';

	let { data }: { data: PageData } = $props();
	const academicContext = getAcademicContextStore();
	const observationWrites = useSupervisionObservationWrites();
	const academicContextOptions = $derived($academicContext.options);

	let loading = $state(true);
	let savingAction = $state<string | null>(null);
	let error = $state('');
	let resubmitError = $state('');
	let observation = $state<SupervisionObservation | null>(null);
	let review = $state<SupervisionObservationReview | null>(null);
	let template = $state<SupervisionTemplateSummary | null>(null);
	let cycle = $state<SupervisionCycle | null>(null);
	let cycleLoading = $state(true);
	let cycleError = $state('');
	let templateLoading = $state(true);
	let templateError = $state('');
	let reviewIntent = $state<ReviewIntent | null>(null);
	const reviewOpen = $derived(reviewIntent !== null);
	let reviewRegion = $state<HTMLDivElement | null>(null);
	let openedLinkedSummary = false;
	let evaluatorAvailabilityError = $state('');
	let evaluatorAvailabilityLoaded = $state(false);
	let contextEpoch = 0;
	let contextId = '';
	let contextIdentity = '';
	let mutationLifetime = 0;
	onDestroy(() => {
		mutationLifetime += 1;
		requestReview.reset();
		reviewRequest.abort();
	});

	function captureMutationOwner() {
		const lifetime = mutationLifetime;
		const epoch = contextEpoch;
		const identity = appIdentityKey();
		const resourceId = data.observationId;
		const pathname = page.url.pathname;
		const year = data.academicYearId;
		const term = data.academicTermId;
		return () =>
			lifetime === mutationLifetime &&
			epoch === contextEpoch &&
			identity === appIdentityKey() &&
			resourceId === data.observationId &&
			year === data.academicYearId &&
			term === data.academicTermId &&
			pathname === page.url.pathname;
	}
	let lessonWorkflowRevision = 0;
	let evaluatorWorkflowRevision = 0;
	const observationRequest = new LatestRequest();
	const cycleRequest = new LatestRequest();
	const templateRequest = new LatestRequest();
	const reviewRequest = new LatestRequest();
	const evaluatorRequest = new LatestRequest();
	let availableEvaluators = $state<SupervisionEvaluatorAvailability[]>([]);
	let loadingReview = $state(false);
	let reviewError = $state('');
	let selectedReviewEvaluatorId = $state('summary');
	let loadingEvaluatorAvailability = $state(false);
	let editLessonOpen = $state(false);
	let editEvaluatorsOpen = $state(false);
	let requestReviewOpen = $state(false);
	let evaluatorPickerOpen = $state(false);
	let cancelDialogOpen = $state(false);
	let cancelReason = $state('');
	let selectedEvaluatorIds = $state<string[]>([]);

	const currentUserId = $derived($authStore.user?.id ?? '');
	const canManageObservation = $derived(
		observation?.canManage === true &&
			$can.hasAny(
				PERMISSIONS.SUPERVISION_MANAGE_ORGANIZATION_UNIT,
				PERMISSIONS.SUPERVISION_MANAGE_ORGANIZATION_TREE,
				PERMISSIONS.SUPERVISION_MANAGE_SCHOOL
			)
	);
	const canViewReviewDetails = $derived(
		observation?.canReview === true &&
			observationResultsReleased(observation.status) &&
			$can.hasAny(...SUPERVISION_OBSERVATION_READ_PERMISSIONS)
	);
	const canCancelOwnRequest = $derived(
		Boolean(
			observation &&
			observation.observedUserId === currentUserId &&
			(observation.status === 'requested' || observation.status === 'returned') &&
			$can.has(PERMISSIONS.SUPERVISION_REQUEST_OWN)
		)
	);
	const canEditOwnRequested = $derived(
		canCancelOwnRequest &&
			!observation?.evaluators.some((evaluator) => evaluator.status === 'submitted')
	);
	const isReturnedOwnRequest = $derived(canCancelOwnRequest && observation?.status === 'returned');
	const canResubmitSaved = $derived(
		canEditOwnRequested && isReturnedOwnRequest && observation?.periodsLocked === true
	);
	const cycleDatesError = $derived(
		cycle ? cycleDateRangeError(cycle.observationStartDate, cycle.observationEndDate) : null
	);
	const cycleAllowsResubmission = $derived(
		!cycleLoading && cycle?.status === 'open' && !cycleDatesError
	);
	const canEditEvaluators = $derived(
		Boolean(
			observation &&
			(observation.status === 'planned' || observation.status === 'returned') &&
			canManageObservation
		)
	);
	const requestReview = createSupervisionRequestReview({
		getObservation: (id) => (observation?.id === id ? observation : null),
		hasManagePermission: () => canManageObservation,
		captureOwner: captureMutationOwner,
		beginObservationChange: observationWrites?.beginChange,
		isBusy: () => savingAction !== null,
		getSavingAction: () => savingAction,
		setSavingAction: (action) => (savingAction = action),
		onApplied: (updated) => {
			replaceObservation(updated);
			setRequestReviewOpen(false);
		},
		onDenied: () => {
			requestReviewOpen = false;
			observationRequest.abort();
			void retryObservation();
		},
		allowSaveEvaluators: true
	});
	const canEditLesson = $derived(
		Boolean(
			observation &&
			!requestReview.isDenied(observation.id) &&
			!observation.periodsLocked &&
			manageableStatus(observation.status) &&
			(canManageObservation || canEditOwnRequested)
		)
	);
	const canReviewPendingRequest = $derived(
		Boolean(observation && requestReview.canReview(observation))
	);
	const canCancelObservation = $derived(
		Boolean(
			observation &&
			!requestReview.isDenied(observation.id) &&
			(canCancelOwnRequest ||
				(canManageObservation &&
					!['published', 'acknowledged', 'completed', 'cancelled'].includes(observation.status)))
		)
	);
	const summarySource = $derived(page.url.searchParams.get('from'));
	const backLabel = $derived(
		summarySource === 'mine'
			? 'นิเทศของฉัน'
			: summarySource === 'overview'
				? 'ภาพรวมนิเทศการสอน'
				: supervisionHomeLabel
	);
	const backHref = $derived.by(() => {
		const cycleId = page.url.searchParams.get('cycleId');
		const sourcePath =
			summarySource === 'mine' || summarySource === 'overview'
				? `${supervisionHomePath}/${summarySource}`
				: supervisionHomePath;
		const path =
			summarySource === 'overview' && cycleId
				? `${sourcePath}?${new URLSearchParams({ cycleId })}`
				: sourcePath;
		return academicContextualMenuPath(
			path,
			{
				academicYearId: data.academicYearId ?? observation?.academicYearId ?? null,
				academicTermId:
					sourcePath === supervisionHomePath
						? (observation?.academicTermId ?? data.academicTermId)
						: data.academicTermId
			},
			academicContextOptions
		);
	});
	const pageTitle = $derived(observation?.observedDisplayName ?? 'รายละเอียดรายการนิเทศ');
	const selectedEvaluators = $derived(
		availableEvaluators.filter((staff) => selectedEvaluatorIds.includes(staff.id))
	);
	const unavailableEvaluatorCount = $derived(
		availableEvaluators.filter((evaluator) => !evaluator.available).length
	);
	const selectedReviewEvaluator = $derived(
		review?.evaluatorResults.find((result) => result.evaluatorId === selectedReviewEvaluatorId) ??
			null
	);
	const selectedReview = $derived(
		review ? projectSupervisionReview(review, selectedReviewEvaluator) : null
	);
	const reviewRubricSections = $derived(selectedReview?.sections ?? []);
	const selectedReviewDrafts = $derived(selectedReview?.drafts ?? {});
	const selectedReviewSummary = $derived(selectedReview?.summary ?? null);
	const acknowledgement = $derived(review ? supervisionAcknowledgement(review.observation) : null);
	const ratingColumns = $derived(
		review ? reviewRatingColumns(review.template.ratingMin, review.template.ratingMax) : []
	);

	const routeObservationId = $derived(data.observationId);
	const routeObservation = $derived(data.observation);
	const routeCycle = $derived(data.cycle);
	const routeTemplate = $derived(data.template);
	const routeIdentity = $derived.by(() => {
		void $authStore;
		void $userPermissions;
		return appIdentityKey();
	});

	$effect.pre(() => {
		const source = {
			identity: data.identity,
			observationId: routeObservationId,
			observation: routeObservation,
			cycle: routeCycle,
			template: routeTemplate
		};
		const identity = routeIdentity;
		const context = [source.observationId, data.academicYearId, data.academicTermId].join(':');
		untrack(() => {
			if (contextId !== context || contextIdentity !== identity) {
				contextIdentity = identity;
				resubmitError = '';
				contextId = context;
				contextEpoch += 1;
				observation = null;
				cycle = null;
				template = null;
				review = null;
				savingAction = null;
				reviewIntent = null;
				openedLinkedSummary = false;
				editLessonOpen = false;
				editEvaluatorsOpen = false;
				requestReviewOpen = false;
				requestReview.reset();
				evaluatorPickerOpen = false;
				cancelDialogOpen = false;
				cancelReason = '';
				selectedReviewEvaluatorId = 'summary';
				selectedEvaluatorIds = [];
				availableEvaluators = [];
				evaluatorAvailabilityLoaded = false;
				reviewError = '';
				evaluatorAvailabilityError = '';
				loadingReview = false;
				loadingEvaluatorAvailability = false;
				reviewRequest.abort();
				evaluatorRequest.abort();
			}
			const identityTicket = observationRequest.begin();
			const cycleTicket = cycleRequest.begin();
			const templateTicket = templateRequest.begin();
			loading = true;
			error = '';
			cycleLoading = true;
			cycleError = '';
			templateLoading = true;
			templateError = '';
			void Promise.all([source.identity, source.observation]).then(([owner, result]) => {
				if (
					owner !== appIdentityKey() ||
					identity !== appIdentityKey() ||
					!observationRequest.isCurrent(identityTicket.revision)
				)
					return;
				loading = false;
				if (result.ok) applyObservation(result.data);
				else error = result.error;
			});
			void Promise.all([source.identity, source.cycle]).then(([owner, result]) => {
				if (
					owner !== appIdentityKey() ||
					identity !== appIdentityKey() ||
					!cycleRequest.isCurrent(cycleTicket.revision)
				)
					return;
				cycleLoading = false;
				if (result.ok) cycle = result.data;
				else cycleError = result.error;
			});
			void Promise.all([source.identity, source.template]).then(([owner, result]) => {
				if (
					owner !== appIdentityKey() ||
					identity !== appIdentityKey() ||
					!templateRequest.isCurrent(templateTicket.revision)
				)
					return;
				templateLoading = false;
				if (result.ok) template = result.data;
				else templateError = result.error;
			});
		});
		return () => {
			observationRequest.abort();
			cycleRequest.abort();
			templateRequest.abort();
			evaluatorRequest.abort();
		};
	});

	$effect(() => {
		if (
			!canViewReviewDetails ||
			(reviewIntent !== 'released' && !isFinalizedSupervisionStatus(observation?.status))
		)
			closeReview();
		if (!canEditLesson) editLessonOpen = false;
		if (!canEditEvaluators) {
			editEvaluatorsOpen = false;
			availableEvaluators = [];
		}
		if (!canReviewPendingRequest) requestReviewOpen = false;
		if (!canCancelObservation) cancelDialogOpen = false;
		if (!editEvaluatorsOpen) {
			evaluatorRequest.abort();
			loadingEvaluatorAvailability = false;
		}
	});

	$effect(() => {
		const linked = page.url.searchParams.get('result') === 'summary';
		if (!linked) {
			openedLinkedSummary = false;
			if (reviewIntent === 'linked') closeReview();
			return;
		}
		if (!observation || !isFinalizedSupervisionStatus(observation.status) || !canViewReviewDetails)
			return;
		untrack(() => {
			if (openedLinkedSummary) return;
			openedLinkedSummary = true;
			openReview('linked');
			const ownsNavigation = captureMutationOwner();
			void tick().then(() => {
				if (ownsNavigation() && page.url.searchParams.get('result') === 'summary')
					reviewRegion?.focus();
			});
		});
	});

	function manageableStatus(status: SupervisionObservationStatus): boolean {
		return status === 'requested' || status === 'planned' || status === 'returned';
	}

	function observationAverageScoreLabel(item: SupervisionObservation): string {
		if (item.canReview && item.averageRating != null) return item.averageRating.toFixed(2);
		return observationResultsReleased(item.status) || item.status === 'cancelled'
			? '—'
			: 'รอเผยแพร่ผล';
	}

	function reviewItemRatingFor(item: { localId: string }): number | null {
		return selectedReview?.items.get(item.localId)?.rating ?? null;
	}

	function evaluatorStatusLabel(status: SupervisionEvaluator['status']): string {
		return (
			{
				assigned: 'มอบหมายแล้ว',
				draft: 'ยังไม่ส่ง',
				submitted: 'ส่งผลแล้ว'
			}[status] ?? status
		);
	}

	function formatDateTime(value?: string | null): string {
		if (!value) return '-';
		return new Date(value).toLocaleString('th-TH', {
			dateStyle: 'medium',
			timeStyle: 'short',
			timeZone: 'Asia/Bangkok'
		});
	}

	function observationSubjectLabel(item: SupervisionObservation): string {
		return savedLessonLabels(item).subject;
	}
	function observationClassroomLabel(item: SupervisionObservation): string {
		return savedLessonLabels(item).homeroom;
	}
	function observationRoomLabel(item: SupervisionObservation): string {
		return savedLessonLabels(item).room;
	}
	function observationPeriodLabel(item: SupervisionObservation): string {
		return savedLessonLabels(item).period;
	}
	function hasDetachedTimetableSource(item: SupervisionObservation): boolean {
		return item.periods.some(
			(period) =>
				!period.timetableBlockGroupId &&
				!period.manualLesson &&
				(period.lessonSnapshot.source === 'timetable' ||
					period.lessonSnapshot.source === 'removed_timetable' ||
					Boolean(period.lessonSnapshot.timetableBlockGroupId))
		);
	}
	function lessonSourceLabel(item: SupervisionObservation): string {
		return [...new Set(item.periods.map(savedPeriodSourceLabel))].join(' · ');
	}

	function lessonDetails(item: SupervisionObservation): DetailItem[] {
		return [
			{ label: 'ห้องเรียน', value: observationRoomLabel(item) },
			{ label: 'วันที่/เวลา', value: formatDateTime(item.observedAt) },
			{ label: 'ที่มา', value: lessonSourceLabel(item) }
		];
	}

	function mutationData<T>(
		response: { success: boolean; data?: T; error?: string },
		fallback: string
	): T {
		if (!response.success || !response.data) {
			throw new Error(response.error || fallback);
		}
		return response.data;
	}

	function applyObservation(updated: SupervisionObservation | null, freshRead = true) {
		observation = updated;
		requestReview.reconcile(freshRead);
		if (!updated || !requestReview.canReview(updated)) requestReviewOpen = false;
		if (!updated) {
			contextEpoch += 1;
			savingAction = null;
			closeReview();
			openedLinkedSummary = false;
			cycleRequest.abort();
			templateRequest.abort();
			cycle = null;
			template = null;
			cycleLoading = false;
			templateLoading = false;
		}
	}

	function replaceObservation(updated: SupervisionObservation) {
		observationRequest.abort();
		closeReview();
		loading = false;
		applyObservation(updated, false);
	}

	async function retryObservation() {
		if (!(await waitForSupervisionAccess(SUPERVISION_OBSERVATION_READ_PERMISSIONS))) return;
		const ticket = observationRequest.begin();
		const owner = appIdentityKey();
		loading = true;
		error = '';
		const result = await captureRouteLoad(
			resolveSupervisionRead(
				getSupervisionObservation(data.observationId, { signal: ticket.signal })
			),
			'โหลดรายการนิเทศไม่สำเร็จ'
		);
		if (owner !== appIdentityKey() || !observationRequest.isCurrent(ticket.revision)) return;
		loading = false;
		if (result.ok) {
			applyObservation(result.data);
			if (result.data && !cycle && !cycleLoading) void retryCycle();
			if (result.data && !template && !templateLoading) void retryTemplate();
		} else error = result.error;
	}

	async function retryCycle() {
		if (!observation) return;
		const ticket = cycleRequest.begin();
		const owner = appIdentityKey();
		cycleLoading = true;
		cycleError = '';
		const result = await captureRouteLoad(
			getSupervisionCycle(observation.cycleId, { signal: ticket.signal }),
			'โหลดรอบนิเทศไม่สำเร็จ'
		);
		if (owner !== appIdentityKey() || !cycleRequest.isCurrent(ticket.revision)) return;
		cycleLoading = false;
		if (result.ok) cycle = result.data;
		else cycleError = result.error;
	}

	async function retryTemplate() {
		if (!observation) return;
		const ticket = templateRequest.begin();
		const owner = appIdentityKey();
		templateLoading = true;
		templateError = '';
		const result = await captureRouteLoad(
			getSupervisionTemplateSummary(observation.templateId, { signal: ticket.signal }),
			'โหลดข้อมูลแบบประเมินไม่สำเร็จ'
		);
		if (owner !== appIdentityKey() || !templateRequest.isCurrent(ticket.revision)) return;
		templateLoading = false;
		if (result.ok) template = result.data;
		else templateError = result.error;
	}

	function observationContextLabel(item: SupervisionObservation): string {
		const year = academicContextOptions?.years.find((option) => option.id === item.academicYearId);
		const term = academicContextOptions?.terms.find((option) => option.id === item.academicTermId);
		return `${term?.name ?? 'ไม่พบภาคเรียน'} / ${year?.name ?? 'ไม่พบปีการศึกษา'}`;
	}

	async function loadReviewDetail() {
		const requested = observation;
		const intent = reviewIntent;
		if (!requested || !canViewReviewDetails || intent === null) return;
		const ticket = reviewRequest.begin();
		const ownsRead = captureMutationOwner();
		const isCurrent = () =>
			reviewRequest.isCurrent(ticket.revision) &&
			ownsRead() &&
			reviewIntent === intent &&
			(intent !== 'linked' || page.url.searchParams.get('result') === 'summary') &&
			canViewReviewDetails;
		review = null;
		loadingReview = true;
		reviewError = '';
		try {
			const loadedReview = await getSupervisionObservationReview(requested.id, {
				signal: ticket.signal
			});
			if (!isCurrent()) return;
			if (
				!matchesReviewTarget(loadedReview.observation, requested) ||
				!loadedReview.observation.canReview ||
				!(intent === 'released'
					? observationResultsReleased(loadedReview.observation.status)
					: isFinalizedSupervisionStatus(loadedReview.observation.status))
			) {
				throw new Error('ไม่สามารถเข้าถึงผลประเมินรายการนี้ได้');
			}
			review = loadedReview;
			if (
				selectedReviewEvaluatorId !== 'summary' &&
				!loadedReview.evaluatorResults.some(
					(result) => result.evaluatorId === selectedReviewEvaluatorId
				)
			)
				selectedReviewEvaluatorId = 'summary';
		} catch (loadError) {
			if (!isCurrent() || isAbortError(loadError)) return;
			reviewError =
				loadError instanceof Error ? loadError.message : 'ไม่สามารถโหลดผลประเมินนิเทศได้';
		} finally {
			if (isCurrent()) loadingReview = false;
		}
	}

	function openReview(intent: ReviewIntent) {
		reviewIntent = intent;
		selectedReviewEvaluatorId = 'summary';
		void loadReviewDetail();
	}

	function closeReview() {
		reviewRequest.abort();
		reviewIntent = null;
		review = null;
		loadingReview = false;
	}

	function openLessonEditor() {
		if (!observation || !canEditLesson || savingAction) return;
		lessonWorkflowRevision += 1;
		editLessonOpen = true;
	}

	async function saveLessonEdit(selection: SupervisionLessonSelection) {
		if (!observation || !canEditLesson) throw new Error('ไม่มีสิทธิ์แก้ไขคาบนิเทศ');
		if (savingAction) throw new Error('รอให้การบันทึกปัจจุบันเสร็จก่อน');
		if (isReturnedOwnRequest && cycle?.status !== 'open')
			throw new Error('รอบนิเทศยังไม่เปิดรับคำขอ');
		const ownsMutation = captureMutationOwner();
		const submittedId = observation.id;
		const workflowRevision = lessonWorkflowRevision;
		const resubmitting = isReturnedOwnRequest;
		savingAction = 'lesson';
		const finishChange = observationWrites?.beginChange(observation);
		try {
			const response =
				canManageObservation && !canEditOwnRequested
					? await updateSupervisionObservation(submittedId, selection)
					: await updateRequestedSupervisionObservation(submittedId, selection);
			if (!ownsMutation() || !canEditLesson) return;
			replaceObservation(mutationData(response, 'แก้ไขรายการนิเทศไม่สำเร็จ'));
			if (workflowRevision === lessonWorkflowRevision) editLessonOpen = false;
			toast.success(resubmitting ? 'แก้ไขและส่งคำขอใหม่แล้ว' : 'แก้ไขคาบนิเทศแล้ว');
		} catch (saveError) {
			if (ownsMutation()) throw saveError;
		} finally {
			finishChange?.();
			if (ownsMutation()) savingAction = null;
		}
	}

	function setRequestReviewOpen(open: boolean) {
		if (!observation) return;
		if (open && (!requestReview.canReview(observation) || savingAction)) return;
		requestReviewOpen = open;
		if (open) void requestReview.loadAvailability(observation.id);
		else requestReview.cancelAvailability(observation.id);
	}

	async function openEvaluatorEditor() {
		if (!observation || !canEditEvaluators || savingAction) return;
		evaluatorWorkflowRevision += 1;
		selectedEvaluatorIds = observation.evaluators.map((evaluator) => evaluator.evaluatorUserId);
		editEvaluatorsOpen = true;
		void loadEvaluatorAvailability(true);
	}

	async function loadEvaluatorAvailability(force = false) {
		if (!observation || !canEditEvaluators || !editEvaluatorsOpen) return;
		if (!force && evaluatorAvailabilityLoaded) return;
		const ticket = evaluatorRequest.begin();
		loadingEvaluatorAvailability = true;
		evaluatorAvailabilityError = '';
		try {
			const result = await getSupervisionEvaluatorAvailability(observation.id, {
				signal: ticket.signal
			});
			if (!evaluatorRequest.isCurrent(ticket.revision) || !editEvaluatorsOpen) return;
			const items = result.items;
			availableEvaluators = items;
			evaluatorAvailabilityLoaded = true;
			const availableIds = new Set(items.filter((item) => item.available).map((item) => item.id));
			selectedEvaluatorIds = selectedEvaluatorIds.filter((id) => availableIds.has(id));
		} catch (loadError) {
			if (!evaluatorRequest.isCurrent(ticket.revision) || isAbortError(loadError)) return;
			evaluatorAvailabilityError =
				loadError instanceof Error ? loadError.message : 'ไม่สามารถตรวจสอบผู้ประเมินที่ว่างได้';
		} finally {
			if (evaluatorRequest.isCurrent(ticket.revision)) loadingEvaluatorAvailability = false;
		}
	}

	function toggleEvaluator(staff: SupervisionEvaluatorAvailability) {
		if (!canEditEvaluators) return;
		if (!staff.available) return;
		selectedEvaluatorIds = selectedEvaluatorIds.includes(staff.id)
			? selectedEvaluatorIds.filter((id) => id !== staff.id)
			: [...selectedEvaluatorIds, staff.id];
	}

	function removeEvaluator(id: string) {
		selectedEvaluatorIds = selectedEvaluatorIds.filter((item) => item !== id);
	}

	async function saveEvaluatorEdit() {
		if (!observation || !canEditEvaluators || savingAction) return;
		if (selectedEvaluatorIds.length === 0) {
			toast.error('เลือกผู้ประเมินอย่างน้อย 1 คน');
			return;
		}
		const ownsMutation = captureMutationOwner();
		const submittedId = observation.id;
		const workflowRevision = evaluatorWorkflowRevision;
		savingAction = 'evaluators';
		const finishChange = observationWrites?.beginChange(observation);
		try {
			const response = await replaceSupervisionObservationEvaluators(submittedId, {
				evaluators: selectedEvaluatorIds.map((evaluatorUserId) => ({
					evaluatorUserId,
					isRequired: true
				}))
			});
			if (!ownsMutation()) return;
			const updated = mutationData(response, 'แก้ไขผู้ประเมินไม่สำเร็จ');
			replaceObservation(updated);
			if (workflowRevision === evaluatorWorkflowRevision) editEvaluatorsOpen = false;
			toast.success('แก้ไขผู้ประเมินแล้ว');
		} catch (saveError) {
			if (!ownsMutation()) return;
			void loadEvaluatorAvailability(true);
			if (!ownsMutation()) return;
			toast.error(saveError instanceof Error ? saveError.message : 'แก้ไขผู้ประเมินไม่สำเร็จ');
		} finally {
			finishChange?.();
			if (ownsMutation()) savingAction = null;
		}
	}

	async function resubmitSaved() {
		if (!observation || !canResubmitSaved || !cycleAllowsResubmission || savingAction) return;
		const ownsMutation = captureMutationOwner();
		const submittedId = observation.id;
		savingAction = 'resubmit-saved';
		resubmitError = '';
		const finishChange = observationWrites?.beginChange(observation);
		try {
			const response = await resubmitSupervisionObservationRequest(submittedId);
			if (!ownsMutation()) return;
			replaceObservation(mutationData(response, 'ส่งคำขอเดิมใหม่ไม่สำเร็จ'));
			toast.success('ส่งคำขอใหม่โดยใช้ช่วงคาบเดิมแล้ว');
		} catch (failure) {
			if (ownsMutation())
				resubmitError = failure instanceof Error ? failure.message : 'ส่งคำขอเดิมใหม่ไม่สำเร็จ';
		} finally {
			finishChange?.();
			if (ownsMutation()) savingAction = null;
		}
	}

	async function cancelObservation() {
		if (!observation || !canCancelObservation || savingAction) return;
		const ownsMutation = captureMutationOwner();
		const submittedId = observation.id;
		savingAction = 'cancel';
		const finishChange = observationWrites?.beginChange(observation);
		try {
			const response =
				canManageObservation && !canCancelOwnRequest
					? await cancelSupervisionObservation(submittedId, { reason: cancelReason || null })
					: await cancelRequestedSupervisionObservation(submittedId);
			if (!ownsMutation()) return;
			const updated = mutationData(response, 'ยกเลิกรายการนิเทศไม่สำเร็จ');
			replaceObservation(updated);
			cancelDialogOpen = false;
			cancelReason = '';
			toast.success('ยกเลิกรายการนิเทศแล้ว');
		} catch (cancelError) {
			if (!ownsMutation()) return;
			toast.error(
				cancelError instanceof Error ? cancelError.message : 'ยกเลิกรายการนิเทศไม่สำเร็จ'
			);
		} finally {
			finishChange?.();
			if (ownsMutation()) savingAction = null;
		}
	}
</script>

<PageShell title={pageTitle} {backHref} backPreload={false} {backLabel}>
	<div class="min-w-0 space-y-5" data-testid="supervision-detail" aria-busy={loading}>
		{#if loading && !observation}
			<div role="status" aria-label="กำลังโหลด"><PageSkeleton /></div>
		{:else if !observation && error}
			<PageState title="โหลดรายการนิเทศไม่สำเร็จ" description={error} />
			<Button variant="outline" onclick={retryObservation}>ลองใหม่</Button>
		{:else if !observation}
			<PageState
				title="ไม่พบรายการนิเทศ"
				description="รายการนี้อาจถูกลบหรือคุณไม่มีสิทธิ์เข้าถึง"
			/>
		{:else}
			{#if error}<PageState title="อัปเดตรายการไม่สำเร็จ" description={error} /><Button
					variant="outline"
					onclick={retryObservation}>ลองใหม่</Button
				>{/if}
			<section aria-labelledby="supervision-detail-subject" class="rounded-xl border bg-card">
				<div class="flex flex-col gap-4 p-4 sm:p-5 lg:flex-row lg:items-center lg:justify-between">
					<div class="min-w-0 space-y-2">
						<Badge
							variant="outline"
							class={cn(
								(observation.status === 'requested' || observation.status === 'returned') &&
									'border-warning/30 bg-warning/10 text-warning',
								(observation.status === 'planned' ||
									observation.status === 'in_progress' ||
									observation.status === 'published') &&
									'border-primary/30 bg-primary/10 text-primary',
								(observation.status === 'acknowledged' || observation.status === 'completed') &&
									'border-success/30 bg-success/10 text-success',
								observation.status === 'cancelled' && 'bg-muted text-muted-foreground'
							)}>{statusLabel(observation.status)}</Badge
						>
						<h2 id="supervision-detail-subject" class="text-xl font-semibold wrap-anywhere">
							{observationSubjectLabel(observation)}
						</h2>
						<p class="text-sm wrap-anywhere text-muted-foreground">
							{observationPeriodLabel(observation)} · {observationClassroomLabel(observation)}
						</p>
					</div>
					{#if canResubmitSaved || canEditLesson || canReviewPendingRequest || canEditEvaluators || canCancelObservation}
						<div class="flex flex-wrap items-center gap-2 lg:justify-end">
							{#if canCancelObservation}
								<Button variant="destructive" onclick={() => (cancelDialogOpen = true)}>
									ยกเลิก
								</Button>
							{/if}
							{#if canEditLesson}
								<Button
									variant={isReturnedOwnRequest ? 'default' : 'outline'}
									onclick={() => void openLessonEditor()}
								>
									<CalendarClock class="size-4" />
									{isReturnedOwnRequest ? 'แก้ไขและส่งใหม่' : 'แก้คาบ/วันเวลา'}
								</Button>
							{/if}
							{#if canResubmitSaved}
								<LoadingButton
									onclick={resubmitSaved}
									loading={savingAction === 'resubmit-saved'}
									loadingLabel="กำลังส่งใหม่..."
									disabled={!cycleAllowsResubmission || savingAction !== null}
									>ส่งใหม่ด้วยคาบเดิม</LoadingButton
								>
							{/if}
							{#if canReviewPendingRequest}
								<Button onclick={() => setRequestReviewOpen(true)} disabled={savingAction !== null}>
									<UserCheck class="size-4" />
									ตรวจคำขอ
								</Button>
							{:else if canEditEvaluators}
								<Button variant="outline" onclick={openEvaluatorEditor}>
									<UserCheck class="size-4" />
									แก้ผู้ประเมิน
								</Button>
							{/if}
						</div>
					{/if}
				</div>
			</section>
			<div class="space-y-3">
				<SupervisionWorkflow {observation} />
				{#if resubmitError}<div
						role="alert"
						class="space-y-2 rounded-lg border border-destructive/20 p-3 text-sm text-destructive"
					>
						<p>{resubmitError}</p>
						<Button
							size="sm"
							variant="outline"
							onclick={() => {
								resubmitError = '';
								void retryObservation();
							}}>ตรวจรายการล่าสุด</Button
						>
					</div>{/if}
				{#if observation.status === 'returned'}
					<div
						class="rounded-lg border border-warning/30 bg-warning/5 p-4"
						data-testid="supervision-current-return-reason"
					>
						<p class="text-sm font-semibold text-warning">เหตุผลที่ส่งกลับ</p>
						<p class="mt-1 text-sm wrap-anywhere whitespace-pre-wrap">
							{currentReturnReason(observation) ?? 'ไม่ได้ระบุเหตุผล'}
						</p>
						{#if isReturnedOwnRequest && canEditOwnRequested && cycle && cycle.status !== 'open'}<p
								class="mt-2 text-sm text-muted-foreground"
							>
								ส่งใหม่ได้เมื่อผู้ดูแลเปิดรับคำขอในรอบนี้
							</p>{:else if isReturnedOwnRequest && canEditOwnRequested && cycleDatesError}<p
								class="mt-2 text-sm text-muted-foreground"
							>
								ส่งใหม่ได้เมื่อผู้ดูแลกำหนดช่วงวันที่นิเทศของรอบนี้
							</p>{/if}
					</div>
				{/if}
			</div>
			<div class="grid min-w-0 gap-5 xl:grid-cols-[minmax(0,1fr)_minmax(16rem,0.35fr)]">
				<div class="min-w-0 space-y-5">
					<Card.Root>
						<Card.Header class="px-4 sm:px-6">
							<h2 class="text-base font-semibold">กำหนดการนิเทศ</h2>
						</Card.Header>
						<Card.Content class="space-y-4 px-4 sm:px-6">
							<dl class="grid gap-3 border-b pb-4 text-sm sm:grid-cols-3">
								{#each lessonDetails(observation) as detail (detail.label)}
									<div class="min-w-0 space-y-1">
										<dt class="text-xs text-muted-foreground">{detail.label}</dt>
										<dd class="font-medium wrap-anywhere">{detail.value}</dd>
									</div>
								{/each}
							</dl>
							{#if hasDetachedTimetableSource(observation)}
								<p
									class="rounded-lg border border-warning/25 bg-warning/5 p-3 text-sm text-warning"
								>
									คาบเดิมถูกนำออกจากตารางปัจจุบัน ข้อมูลคาบและผลการนิเทศที่บันทึกไว้ยังคงอยู่
								</p>
							{/if}
							<SupervisionSavedPeriods {observation} />
							{#if observation.periodsLocked}<p
									class="flex items-start gap-2 rounded-lg border bg-muted/30 p-3 text-sm"
									data-testid="supervision-periods-locked"
								>
									<LockKeyhole
										class="mt-0.5 size-4 shrink-0 text-muted-foreground"
										aria-hidden="true"
									/>
									คาบนิเทศได้รับการอนุมัติแล้ว จึงเปลี่ยนวิชา ห้อง วันและช่วงคาบไม่ได้
								</p>{/if}
						</Card.Content>
					</Card.Root>

					<Card.Root>
						<Card.Header class="px-4 sm:px-6">
							<h2 class="text-base font-semibold">ผู้ประเมิน</h2>
						</Card.Header>
						<Card.Content class="px-4 sm:px-6">
							{#if observation.evaluators.length === 0}
								<PageState
									title="ยังไม่มีผู้ประเมิน"
									description="รายการนี้ยังไม่ได้มอบหมายผู้ประเมิน"
								/>
							{:else}
								<ul class="divide-y">
									{#each observation.evaluators as evaluator (evaluator.id)}
										<li
											class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0 sm:flex-row sm:items-center sm:justify-between"
										>
											<div class="min-w-0">
												<p class="font-medium wrap-anywhere">
													{evaluator.evaluatorDisplayName ?? 'ผู้ประเมิน'}
												</p>
												<p class="text-sm text-muted-foreground">
													{evaluator.roleLabel ?? 'ผู้ประเมิน'} · {evaluator.isRequired
														? 'จำเป็น'
														: 'ไม่จำเป็น'}
												</p>
											</div>
											<div class="flex flex-wrap items-center gap-2">
												<Badge
													variant="outline"
													class={cn(
														evaluator.status === 'submitted' &&
															'border-success/30 bg-success/10 text-success',
														evaluator.status === 'draft' &&
															'border-primary/30 bg-primary/10 text-primary'
													)}
												>
													{evaluatorStatusLabel(evaluator.status)}
												</Badge>
												{#if evaluator.status === 'submitted' && evaluator.submittedAt}
													<time
														datetime={evaluator.submittedAt}
														class="text-sm text-muted-foreground"
													>
														{formatDateTime(evaluator.submittedAt)}
													</time>
												{/if}
											</div>
										</li>
									{/each}
								</ul>
							{/if}
						</Card.Content>
					</Card.Root>

					<Card.Root>
						<Card.Header class="px-4 sm:px-6">
							<h2 class="text-base font-semibold">ผลการประเมิน</h2>
						</Card.Header>
						<Card.Content class="space-y-4 px-4 sm:px-6">
							{#if observationResultsReleased(observation.status) || (observation.canReview && observation.averageRating != null)}
								<dl class="grid grid-cols-2 gap-4 rounded-lg border bg-muted/20 p-4">
									<div class="space-y-1">
										<dt class="text-xs text-muted-foreground">คะแนนเฉลี่ยทั้งหมด</dt>
										<dd class="text-lg font-semibold tabular-nums">
											{canViewReviewDetails && review
												? reviewAverageScoreLabel(review.averageRating)
												: loadingReview || reviewError
													? '—'
													: observationAverageScoreLabel(observation)}
										</dd>
									</div>
									<div class="space-y-1">
										<dt class="text-xs text-muted-foreground">จำนวนผู้ประเมิน</dt>
										<dd class="text-lg font-semibold tabular-nums">
											{observation.evaluators.length} คน
										</dd>
									</div>
								</dl>
							{/if}
							<div
								bind:this={reviewRegion}
								tabindex="-1"
								class="space-y-4"
								data-testid="supervision-review"
								aria-busy={loadingReview}
							>
								{#if reviewOpen || (canViewReviewDetails && isFinalizedSupervisionStatus(observation.status))}
									<div class="flex flex-wrap justify-between gap-2">
										{#if canViewReviewDetails && isFinalizedSupervisionStatus(observation.status)}
											<SupervisionReportActions
												target={observation}
												onOpenSummary={reviewOpen ? undefined : () => openReview('finalized')}
											/>
										{/if}
										{#if reviewOpen}
											<Button variant="outline" onclick={closeReview}>ปิดผลรายข้อ</Button>
										{/if}
									</div>
								{/if}
								{#if !observationResultsReleased(observation.status)}
									<PageState
										title="ยังไม่มีผลประเมินรายข้อ"
										description={observation.status === 'cancelled'
											? undefined
											: 'ระบบเผยแพร่ผลเมื่อผู้ประเมินที่จำเป็นส่งผลครบ'}
									/>
								{:else if !canViewReviewDetails}
									<PageState title="คุณไม่มีสิทธิ์ดูผลประเมินรายข้อ" />
								{:else if !reviewOpen}
									{#if !isFinalizedSupervisionStatus(observation.status)}<Button
											variant="outline"
											onclick={() => openReview('released')}>ดูผลประเมินรายข้อ</Button
										>{/if}
								{:else if loadingReview && !review}
									<div role="status" aria-label="กำลังโหลดผลประเมิน">
										<PageSkeleton variant="detail" />
									</div>
								{:else if reviewError && !review}
									<div class="space-y-3">
										<PageState title="โหลดผลประเมินไม่สำเร็จ" description={reviewError} />
										<Button variant="outline" onclick={() => void loadReviewDetail()}>
											<RefreshCw class="h-4 w-4" />
											โหลดผลอีกครั้ง
										</Button>
									</div>
								{:else if review && reviewOpen}
									<div class="space-y-4" data-supervision-review-rubric="readonly">
										<div
											class="grid gap-3 rounded-md border bg-muted/20 p-3 text-sm sm:grid-cols-2 lg:grid-cols-5"
										>
											<div>
												<p class="text-xs text-muted-foreground">มุมมอง</p>
												<p class="font-medium">
													{selectedReviewEvaluator?.evaluatorDisplayName ??
														'สรุปเฉลี่ยทุกผู้ประเมิน'}
												</p>
											</div>
											<div>
												<p class="text-xs text-muted-foreground">คะแนนเฉลี่ยมุมมองนี้</p>
												<p class="font-medium">
													{selectedReviewEvaluator
														? reviewAverageScoreLabel(selectedReviewEvaluator.averageRating)
														: reviewAverageScoreLabel(review.averageRating)}
												</p>
											</div>
											<div>
												<p class="text-xs text-muted-foreground">ตอบแบบคะแนน</p>
												<p class="font-medium">
													{selectedReviewSummary?.answeredRatingCount ?? 0} /
													{selectedReviewSummary?.ratingItemCount ?? 0}
												</p>
											</div>
											<div>
												<p class="text-xs text-muted-foreground">รวมคะแนนทั้งหมด</p>
												<p class="font-medium">
													{#if selectedReviewSummary?.ratingItemCount}
														{reviewAverageScoreLabel(selectedReviewSummary.totalScore)} / {selectedReviewSummary.maxScore}
													{:else}—{/if}
												</p>
											</div>
											<div>
												<p class="text-xs text-muted-foreground">ระดับคุณภาพ</p>
												<p class="font-medium">
													{selectedReviewSummary?.percentage === null ||
													selectedReviewSummary?.percentage === undefined
														? '-'
														: `${selectedReviewSummary.percentage.toFixed(2)}% · ${selectedReviewSummary.qualityLabel}`}
												</p>
											</div>
										</div>
										{#if acknowledgement}
											<div class="space-y-1 rounded-md border bg-muted/20 p-3 text-sm">
												<p class="font-medium">
													รับทราบผลแล้ว <time datetime={acknowledgement.createdAt}
														>{formatDateTime(acknowledgement.createdAt)}</time
													>
												</p>
												{#if acknowledgement.comment?.trim()}<p
														class="wrap-anywhere whitespace-pre-wrap text-muted-foreground"
													>
														{acknowledgement.comment}
													</p>{/if}
											</div>
										{/if}

										<div
											class="flex flex-wrap gap-2"
											role="group"
											aria-label="เลือกมุมมองผลประเมิน"
										>
											<Button
												type="button"
												size="sm"
												variant={selectedReviewEvaluatorId === 'summary' ? 'default' : 'outline'}
												aria-pressed={selectedReviewEvaluatorId === 'summary'}
												onclick={() => (selectedReviewEvaluatorId = 'summary')}
											>
												สรุปเฉลี่ย
											</Button>
											{#each review.evaluatorResults as evaluator (evaluator.evaluatorId)}
												<Button
													type="button"
													size="sm"
													variant={selectedReviewEvaluatorId === evaluator.evaluatorId
														? 'default'
														: 'outline'}
													aria-pressed={selectedReviewEvaluatorId === evaluator.evaluatorId}
													class="h-auto min-h-8 max-w-full whitespace-normal"
													onclick={() => (selectedReviewEvaluatorId = evaluator.evaluatorId)}
												>
													<span class="min-w-0 wrap-anywhere"
														>{evaluator.evaluatorDisplayName ?? 'ผู้ประเมิน'}</span
													>
													<Badge variant="secondary" class="ml-1">
														{reviewAverageScoreLabel(evaluator.averageRating)}
													</Badge>
												</Button>
											{/each}
										</div>

										{#each reviewRubricSections as section (section.localId)}
											{@const progress = sectionRubricProgress(
												section,
												selectedReviewDrafts,
												review.template.ratingMax
											)}
											<div class="space-y-3 rounded-md border bg-background p-3">
												<div
													class="flex flex-col gap-2 lg:flex-row lg:items-start lg:justify-between"
												>
													<div>
														<h3 class="text-sm font-semibold">{section.title}</h3>
														{#if section.description}
															<p class="text-xs text-muted-foreground">{section.description}</p>
														{/if}
													</div>
													<div class="flex flex-wrap gap-2">
														<Badge variant="outline">
															ตอบ {progress.answeredRatingCount}/{progress.ratingCount}
														</Badge>
														<Badge variant="outline">
															คะแนน {progress.totalScore.toFixed(2)}/{progress.maxScore}
														</Badge>
														<Badge variant="secondary">
															{progress.percentage === null ? '-' : progress.percentage.toFixed(2)}%
															·
															{qualityLevelFromPercentage(progress.percentage)}
														</Badge>
													</div>
												</div>
												<div class="overflow-x-auto rounded-md border">
													<Table.Root>
														<Table.Header>
															<Table.Row>
																<Table.Head class="min-w-72">หัวข้อประเมิน</Table.Head>
																{#each ratingColumns as score (score)}
																	<Table.Head class="w-14 text-center">{score}</Table.Head>
																{/each}
																<Table.Head class="min-w-40">ผล</Table.Head>
															</Table.Row>
														</Table.Header>
														<Table.Body>
															{#each section.items as item (item.localId)}
																{@const itemRating = reviewItemRatingFor(item)}
																<Table.Row>
																	<Table.Cell class="align-top">
																		<p class="font-medium">{item.label}</p>
																		{#if item.description}
																			<p class="text-xs text-muted-foreground">
																				{item.description}
																			</p>
																		{/if}
																	</Table.Cell>
																	{#if item.itemType === 'rating'}
																		{#each ratingColumns as score (score)}
																			<Table.Cell class="text-center align-middle">
																				<div
																					class={cn(
																						'mx-auto flex h-8 w-8 items-center justify-center rounded-md border text-xs',
																						selectedReviewEvaluator && itemRating === score
																							? 'border-primary bg-primary text-primary-foreground'
																							: !selectedReviewEvaluator &&
																								  itemRating !== null &&
																								  itemRating === score
																								? 'border-primary/60 bg-primary/10 text-primary'
																								: 'bg-muted/20 text-muted-foreground'
																					)}
																				>
																					{#if selectedReviewEvaluator && itemRating === score}
																						<Check class="h-4 w-4" />
																					{:else}
																						{score}
																					{/if}
																				</div>
																			</Table.Cell>
																		{/each}
																		<Table.Cell class="align-top">
																			{#if selectedReviewEvaluator}
																				<Badge variant="secondary">
																					คะแนน {reviewAverageScoreLabel(itemRating)}
																				</Badge>
																			{:else}
																				<div class="space-y-1">
																					<Badge variant="secondary">
																						เฉลี่ย {reviewAverageScoreLabel(itemRating)}
																					</Badge>
																					<p class="text-xs text-muted-foreground">
																						{selectedReview?.items.get(item.localId)
																							?.responseCount ?? 0} คำตอบ
																					</p>
																				</div>
																			{/if}
																		</Table.Cell>
																	{:else}
																		<Table.Cell
																			colspan={ratingColumns.length + 1}
																			class="align-top"
																		>
																			<p class="whitespace-pre-wrap text-sm">
																				{selectedReview?.items.get(item.localId)?.text || '-'}
																			</p>
																		</Table.Cell>
																	{/if}
																</Table.Row>
															{/each}
														</Table.Body>
													</Table.Root>
												</div>
											</div>
										{/each}
									</div>
								{/if}
							</div>
						</Card.Content>
					</Card.Root>
				</div>

				<aside class="min-w-0 space-y-4" aria-labelledby="supervision-detail-references">
					<Card.Root>
						<Card.Header class="px-4 sm:px-6">
							<h2 id="supervision-detail-references" class="text-base font-semibold">
								รอบนิเทศและแบบประเมิน
							</h2>
						</Card.Header>
						<Card.Content class="px-4 sm:px-6">
							<dl class="divide-y text-sm">
								<div class="space-y-1 pb-3">
									<dt class="text-xs text-muted-foreground">รอบนิเทศ</dt>
									<dd class="font-medium wrap-anywhere">
										{cycle?.title ?? (cycleLoading ? 'กำลังโหลด...' : '—')}
									</dd>
									{#if cycle}<dd class="text-xs text-muted-foreground">
											{cycleDateRangeLabel(cycle.observationStartDate, cycle.observationEndDate)}
										</dd>{/if}
								</div>
								<div class="space-y-1 py-3">
									<dt class="text-xs text-muted-foreground">ภาคเรียน/ปีการศึกษา</dt>
									<dd class="font-medium wrap-anywhere">{observationContextLabel(observation)}</dd>
								</div>
								<div class="space-y-1 pt-3">
									<dt class="text-xs text-muted-foreground">แบบประเมิน</dt>
									<dd class="font-medium wrap-anywhere">
										{review?.template.title ??
											template?.title ??
											(templateLoading ? 'กำลังโหลด...' : '—')}
									</dd>
								</div>
							</dl>
						</Card.Content>
					</Card.Root>
					<div
						class="space-y-3"
						hidden={!cycleError && (!cycleLoading || !!cycle)}
						data-testid="supervision-detail-cycle"
						aria-busy={cycleLoading}
					>
						{#if cycleLoading && !cycle}<div role="status" aria-label="กำลังโหลด">
								<PageSkeleton rows={1} columns={1} />
							</div>{/if}
						{#if cycleError}<PageState
								title="โหลดรอบนิเทศไม่สำเร็จ"
								description={cycleError}
							/><Button variant="outline" onclick={retryCycle}>ลองใหม่</Button>{/if}
					</div>
					<div
						class="space-y-3"
						hidden={!templateError && (!templateLoading || !!template)}
						data-testid="supervision-detail-template"
						aria-busy={templateLoading}
					>
						{#if templateLoading && !template}<div role="status" aria-label="กำลังโหลด">
								<PageSkeleton rows={1} columns={1} />
							</div>{/if}
						{#if templateError}<PageState
								title="โหลดข้อมูลแบบประเมินไม่สำเร็จ"
								description={templateError}
							/><Button variant="outline" onclick={retryTemplate}>ลองใหม่</Button>{/if}
					</div>
				</aside>
			</div>
		{/if}
	</div>
</PageShell>

<Dialog.Root bind:open={editLessonOpen}>
	<Dialog.Content class="flex max-h-[calc(100dvh-2rem)] flex-col gap-0 p-0 sm:max-w-6xl">
		<Dialog.Header class="shrink-0 border-b px-4 py-4 pe-12 text-start sm:px-6 sm:pe-12">
			<Dialog.Title>แก้คาบ/วันเวลา</Dialog.Title>
			<Dialog.Description
				>เลือกคาบใหม่จากตารางสอนปัจจุบัน แล้วตรวจช่วงคาบก่อนบันทึก</Dialog.Description
			>
		</Dialog.Header>
		<div class="min-h-0 flex-1 space-y-4 overflow-y-auto overscroll-contain px-4 py-4 sm:px-6">
			{#if observation && editLessonOpen}
				<section class="space-y-2" aria-label="ช่วงคาบเดิม">
					<h3 class="text-sm font-semibold">ช่วงคาบเดิม</h3>
					<SupervisionSavedPeriods {observation} />
				</section>
				{#if cycle && !cycleDatesError}
					<SupervisionLessonPicker
						{cycle}
						academicYearId={observation.academicYearId}
						academicTermId={observation.academicTermId}
						observationId={observation.id}
						initialDate={schoolCivilDate(new Date(observation.observedAt))}
						allowed={canEditLesson}
						onreloadCycle={retryCycle}
						disabled={isReturnedOwnRequest && cycle?.status !== 'open'}
						onsubmit={saveLessonEdit}
						oncancel={() => (editLessonOpen = false)}
						submitLabel={isReturnedOwnRequest ? 'แก้ไขและส่งใหม่' : 'บันทึกคาบนิเทศ'}
					/>
				{:else if cycleLoading}<PageSkeleton />{:else}<PageState
						title="รอผู้ดูแลกำหนดช่วงวันที่นิเทศ"
						description="ยังเลือกคาบใหม่ไม่ได้จนกว่ารอบนี้จะมีช่วงวันที่นิเทศ"
					/>{/if}
			{/if}
		</div>
		{#if !cycle || cycleDatesError}
			<Dialog.Footer class="shrink-0 border-t px-4 py-3 sm:px-6">
				<Button variant="outline" onclick={() => (editLessonOpen = false)}>ยกเลิก</Button>
			</Dialog.Footer>
		{/if}
	</Dialog.Content>
</Dialog.Root>

<Dialog.Root
	open={requestReviewOpen && canReviewPendingRequest}
	onOpenChange={setRequestReviewOpen}
>
	{#if observation && canReviewPendingRequest}
		<Dialog.Content
			class="max-h-[calc(100dvh-2rem)] max-w-[calc(100%-2rem)] overflow-y-auto overscroll-contain p-4 sm:max-w-2xl sm:p-6"
		>
			<Dialog.Header class="pe-8 text-start sm:pe-6">
				<Dialog.Title>ตรวจคำขอจองนิเทศ</Dialog.Title>
				<Dialog.Description
					>{observation.observedDisplayName ?? 'ครูผู้ขอรับนิเทศ'}</Dialog.Description
				>
			</Dialog.Header>
			<SupervisionRequestReview
				{observation}
				review={requestReview}
				showSaveEvaluators
				showSchedule
				onclose={() => setRequestReviewOpen(false)}
			/>
		</Dialog.Content>
	{/if}
</Dialog.Root>

<Dialog.Root bind:open={editEvaluatorsOpen}>
	<Dialog.Content
		class="flex max-h-[calc(100dvh-2rem)] flex-col gap-0 p-0 sm:max-w-2xl"
		aria-busy={loadingEvaluatorAvailability}
	>
		<Dialog.Header class="shrink-0 border-b px-4 py-4 pe-12 text-start sm:px-6 sm:pe-12">
			<Dialog.Title>แก้ผู้ประเมิน</Dialog.Title>
			<Dialog.Description>ผู้ประเมินที่ส่งผลแล้วจะถูกเก็บไว้เพื่อรักษาผลประเมิน</Dialog.Description>
		</Dialog.Header>
		<div class="min-h-0 space-y-4 overflow-y-auto overscroll-contain px-4 py-4 sm:px-6">
			{#if loadingEvaluatorAvailability}<div role="status" aria-label="กำลังโหลด">
					<PageSkeleton />
				</div>{/if}
			{#if evaluatorAvailabilityError}<PageState
					title="โหลดผู้ประเมินไม่สำเร็จ"
					description={evaluatorAvailabilityError}
				/><Button variant="outline" onclick={() => void loadEvaluatorAvailability(true)}
					>ลองใหม่</Button
				>{/if}
			<div class="space-y-2">
				<h3 class="text-sm font-semibold">ผู้ประเมินที่เลือก</h3>
				<div class="flex min-h-10 flex-wrap items-center gap-2 rounded-lg border bg-muted/20 p-2">
					{#if selectedEvaluators.length === 0}
						<span class="text-sm text-muted-foreground">ยังไม่ได้เลือกผู้ประเมิน</span>
					{:else}
						{#each selectedEvaluators as staff (staff.id)}
							<Badge
								variant="outline"
								class="max-w-full gap-1 bg-background pr-1 whitespace-normal"
							>
								<span class="min-w-0 wrap-anywhere">{staff.name}</span>
								<Button
									type="button"
									variant="ghost"
									size="icon-sm"
									class="size-7 shrink-0"
									aria-label={`ลบผู้ประเมิน ${staff.name}`}
									onclick={() => removeEvaluator(staff.id)}
								>
									<Trash2 class="h-3 w-3" />
								</Button>
							</Badge>
						{/each}
					{/if}
				</div>
			</div>

			<Popover.Root bind:open={evaluatorPickerOpen}>
				<Popover.Trigger>
					{#snippet child({ props })}
						<Button
							type="button"
							variant="outline"
							role="combobox"
							aria-label="เพิ่ม/เลือกผู้ประเมิน"
							aria-expanded={evaluatorPickerOpen}
							class="w-full justify-between font-normal"
							disabled={loadingEvaluatorAvailability ||
								!evaluatorAvailabilityLoaded ||
								Boolean(evaluatorAvailabilityError)}
							{...props}
						>
							<span class="truncate">
								{loadingEvaluatorAvailability
									? 'กำลังตรวจผู้ประเมินที่ว่าง...'
									: 'เพิ่ม/เลือกผู้ประเมิน'}
							</span>
							<ChevronsUpDown class="ml-2 h-4 w-4 shrink-0 opacity-50" />
						</Button>
					{/snippet}
				</Popover.Trigger>
				<Popover.Content class="w-(--bits-popover-trigger-width) p-0">
					<Command.Root>
						<Command.Input placeholder="ค้นหาครูผู้ประเมินที่ว่าง..." />
						<Command.Empty>ไม่พบครูผู้ประเมินที่ว่าง</Command.Empty>
						<Command.List class="max-h-72">
							<Command.Group>
								{#each availableEvaluators.filter((evaluator) => evaluator.available) as staff (staff.id)}
									<Command.Item
										value={`${staff.name} ${staff.title ?? ''} ${staff.id}`}
										onSelect={() => toggleEvaluator(staff)}
									>
										<Check
											class={cn(
												'mr-2 h-4 w-4',
												selectedEvaluatorIds.includes(staff.id) ? 'opacity-100' : 'opacity-0'
											)}
										/>
										<span>{staff.name}</span>
									</Command.Item>
								{/each}
							</Command.Group>
						</Command.List>
					</Command.Root>
				</Popover.Content>
			</Popover.Root>
			{#if unavailableEvaluatorCount > 0}
				<p class="text-xs text-muted-foreground">
					ผู้ประเมินไม่ว่าง {unavailableEvaluatorCount} คน เพราะมีนัดนิเทศที่ยืนยันแล้วในช่วงคาบนี้
				</p>
			{/if}
		</div>
		<Dialog.Footer class="shrink-0 border-t px-4 py-3 sm:px-6">
			<Button variant="outline" onclick={() => (editEvaluatorsOpen = false)}>ยกเลิก</Button>
			<LoadingButton
				onclick={saveEvaluatorEdit}
				disabled={loadingEvaluatorAvailability ||
					!evaluatorAvailabilityLoaded ||
					Boolean(evaluatorAvailabilityError)}
				loading={savingAction === 'evaluators'}
				loadingLabel="กำลังบันทึก..."
			>
				บันทึกผู้ประเมิน
			</LoadingButton>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={cancelDialogOpen}>
	<Dialog.Content>
		<Dialog.Header class="pe-6 text-start">
			<Dialog.Title>ยกเลิกรายการนิเทศ</Dialog.Title>
			<Dialog.Description>การยืนยันจะยกเลิกคาบนิเทศและยุติรายการนี้</Dialog.Description>
		</Dialog.Header>
		{#if canManageObservation && !canCancelOwnRequest}
			<div class="space-y-2">
				<Label for="supervision-cancel-reason">เหตุผล (ถ้ามี)</Label>
				<Textarea
					id="supervision-cancel-reason"
					bind:value={cancelReason}
					rows={3}
					placeholder="ระบุเหตุผลการยกเลิก"
				/>
			</div>
		{/if}
		<Dialog.Footer>
			<Button variant="outline" onclick={() => (cancelDialogOpen = false)}>ไม่ยกเลิก</Button>
			<LoadingButton
				variant="destructive"
				onclick={cancelObservation}
				loading={savingAction === 'cancel'}
				disabled={savingAction !== null}
				loadingLabel="กำลังยกเลิก..."
			>
				ยืนยันยกเลิก
			</LoadingButton>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
