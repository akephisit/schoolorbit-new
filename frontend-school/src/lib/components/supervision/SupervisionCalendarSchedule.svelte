<script lang="ts" generics="Booking extends CalendarScheduleBooking">
	import { ChevronLeft, ChevronRight, X } from '@lucide/svelte';
	import { addMonths, parseISO } from 'date-fns';
	import type { Snippet } from 'svelte';
	import { PageState } from '#lib/components/app-state/index.js';
	import CalendarMonthGrid, {
		type CalendarDisplayEvent
	} from '#lib/components/calendar/CalendarMonthGrid.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button, buttonVariants } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import { schoolCivilDate } from '#lib/supervision/booking-range.js';
	import { supervisionStatusLabel } from '#lib/supervision/supervision-presentation.js';
	import {
		calendarBookingsByDate,
		calendarScheduleSummary,
		savedScheduleDateLabel,
		savedScheduleTime,
		type CalendarScheduleBooking
	} from '#lib/supervision/supervision-schedule.js';
	import {
		buildCalendarMonthWeeks,
		CALENDAR_WEEKDAY_LABELS,
		calendarGridRange,
		formatCalendarMonth,
		monthRange,
		toIsoDate
	} from '#lib/utils/calendar.js';
	import { cn } from '#lib/utils.js';

	let {
		bookings,
		cycles,
		academicLabel = '',
		view,
		selectedDate = $bindable(''),
		monthDate,
		scheduleScope = '',
		ondatechange,
		loading = false,
		error = false,
		onretry,
		submitted,
		bookingNotes,
		bookingActions
	}: {
		bookings: Booking[];
		cycles: { id: string; title: string }[];
		academicLabel?: string;
		view: 'requests' | 'evaluate' | 'staff';
		selectedDate?: string;
		monthDate?: string;
		scheduleScope?: string;
		ondatechange?: (date: string) => void;
		loading?: boolean;
		error?: boolean;
		onretry?: () => void;
		submitted?: (booking: Booking) => boolean;
		bookingNotes?: Snippet<[Booking, Booking['periods'][number][]]>;
		bookingActions?: Snippet<[Booking]>;
	} = $props();

	const descriptionId = $props.id();
	const shortDayFormatter = new Intl.DateTimeFormat('th-TH', {
		timeZone: 'UTC',
		weekday: 'short',
		day: 'numeric',
		month: 'short'
	});
	type DaySelection = { date: string; scope: string };
	let todayDate = $state(schoolCivilDate());
	let grid = $state<HTMLDivElement>();
	let focusRequest = $state.raw<DaySelection>();
	let detailsRequest = $state.raw<DaySelection & { fromMonth: string; bookings: Booking[] }>();
	let detailsReturnFocus: DaySelection | undefined;
	const activeDate = $derived(selectedDate || todayDate);
	const bookingsByDate = $derived(calendarBookingsByDate(bookings));
	const bookingsForDay = $derived(bookingsByDate.get(activeDate) ?? []);
	const monthStart = $derived(monthDate ?? monthRange(activeDate).from);
	const month = $derived(monthStart.slice(0, 7));
	const detailsOpen = $derived(
		!loading &&
			!error &&
			detailsRequest?.date === activeDate &&
			detailsRequest.scope === scheduleScope &&
			detailsRequest.fromMonth === month &&
			detailsRequest.bookings === bookings &&
			bookingsForDay.length > 0
	);
	const staffWeeks = $derived(view === 'staff' ? buildCalendarMonthWeeks(monthStart, []) : []);
	const { events, pendingRequests, cycleIds } = $derived.by(() => {
		const events: CalendarDisplayEvent[] = [];
		const pendingRequests: CalendarDisplayEvent[] = [];
		const bookingCycleIds: string[] = [];
		const { from, to } = calendarGridRange(monthStart);
		for (const [date, dayBookings] of bookingsByDate) {
			if (date < from || date > to) continue;
			for (const { booking, periods } of dayBookings) {
				bookingCycleIds.push(booking.cycleId);
				if (view === 'staff') continue;
				const pending = booking.status === 'requested';
				const event: CalendarDisplayEvent = {
					id: `${booking.id}-${date}`,
					title: booking.observedDisplayName ?? 'ครูผู้รับนิเทศ',
					startDate: date,
					endDate: date,
					allDay: false,
					startTime: savedScheduleTime(periods[0].observedAt),
					categoryColor: 'var(--color-primary)',
					pending
				};
				if (pending) pendingRequests.push(event);
				else events.push(event);
			}
		}
		return { events, pendingRequests, cycleIds: new Set(bookingCycleIds) };
	});
	const cycleTitles = $derived(
		new Map(
			(cycleIds.size === 0 && cycles.length === 1
				? cycles
				: cycles.filter(({ id }) => cycleIds.has(id))
			).map(({ id, title }) => [id, title])
		)
	);
	const selectedDayEmptyLabel = $derived(
		view === 'evaluate' ? 'ไม่มีรายการนิเทศที่ได้รับมอบหมายในวันนี้' : 'ไม่มีรายการจองนิเทศในวันนี้'
	);

	$effect.pre(() => {
		if (!detailsRequest) return;
		const { date, scope, fromMonth, bookings: source } = detailsRequest;
		if (error || scope !== scheduleScope) {
			detailsRequest = undefined;
			return;
		}
		const requestedMonth = date.slice(0, 7);
		const crossingMonth = fromMonth !== requestedMonth;
		if (crossingMonth && month === fromMonth && bookings === source && !loading) return;
		if (month !== requestedMonth || date !== activeDate) {
			detailsRequest = undefined;
		} else if (crossingMonth) {
			if (!loading)
				detailsRequest = bookingsForDay.length
					? { date, scope, fromMonth: month, bookings }
					: undefined;
		} else if (loading || bookings !== source) {
			detailsRequest = undefined;
		}
	});

	$effect(() => {
		if (!focusRequest) return;
		if (focusRequest.scope !== scheduleScope) {
			focusRequest = undefined;
			return;
		}
		if (!grid || loading || activeDate !== focusRequest.date) return;
		if (!detailsOpen && document.activeElement === document.body) focusDay(focusRequest.date);
		focusRequest = undefined;
	});

	function focusDay(date: string) {
		grid?.querySelector<HTMLButtonElement>(`[data-calendar-date="${date}"]`)?.focus({
			preventScroll: true
		});
	}

	function selectDate(date: string, anchor?: HTMLElement) {
		todayDate = schoolCivilDate();
		if (view === 'staff') {
			detailsRequest =
				anchor && bookingsByDate.get(date)?.length
					? { date, scope: scheduleScope, fromMonth: month, bookings }
					: undefined;
		}
		focusRequest =
			ondatechange && anchor === document.activeElement && date.slice(0, 7) !== month
				? { date, scope: scheduleScope }
				: undefined;
		if (ondatechange) ondatechange(date);
		else selectedDate = date;
	}

	function changeMonth(offset: number) {
		selectDate(toIsoDate(addMonths(parseISO(monthStart), offset)));
	}
</script>

{#snippet statusLegend()}
	<div
		class="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground"
		role="group"
		aria-label="สถานะนัดนิเทศ"
	>
		<span class="inline-flex items-center gap-1.5">
			<span class="size-2 rounded-full bg-primary" aria-hidden="true"></span>
			{view === 'staff' ? 'ยืนยันแล้ว' : 'นัดหมายแล้ว'}
		</span>
		<span class="inline-flex items-center gap-1.5">
			<span class="size-2 rounded-sm border border-dashed border-primary" aria-hidden="true"></span>
			รออนุมัติคำขอ
		</span>
	</div>
{/snippet}

<section
	class="min-w-0 space-y-4"
	aria-label={view === 'staff' ? 'ปฏิทินรายเดือน' : undefined}
	aria-labelledby={view === 'staff' ? undefined : `${descriptionId}-title`}
>
	<div class="grid items-center gap-3 sm:grid-cols-[minmax(0,1fr)_auto]">
		{#if view === 'staff'}
			{@render statusLegend()}
		{:else}
			<div class="min-w-0">
				<h2 id={`${descriptionId}-title`} class="text-lg font-semibold text-balance sm:text-xl">
					{academicLabel ? `ปฏิทินนิเทศการสอน ${academicLabel}` : 'ปฏิทินนิเทศการสอน'}
				</h2>
				{#if cycleTitles.size}
					<p class="mt-0.5 text-sm break-words text-muted-foreground">
						รอบนิเทศ {[...cycleTitles.values()].join(' · ')}
					</p>
				{/if}
			</div>
		{/if}
		<div
			class="grid w-full grid-cols-[auto_minmax(0,1fr)_auto_auto] items-center gap-1 sm:w-auto sm:grid-cols-[auto_8rem_auto_auto]"
			role="group"
			aria-label="เลื่อนเดือน"
		>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label="เดือนก่อนหน้า"
				onclick={() => changeMonth(-1)}
			>
				<ChevronLeft />
			</Button>
			<p class="text-center text-sm font-medium" aria-live="polite">
				{formatCalendarMonth(monthStart)}
			</p>
			<Button
				variant="outline"
				size="icon-sm"
				aria-label="เดือนถัดไป"
				onclick={() => changeMonth(1)}
			>
				<ChevronRight />
			</Button>
			<Button variant="outline" size="sm" onclick={() => selectDate(schoolCivilDate())}
				>วันนี้</Button
			>
		</div>
	</div>
	{#if view === 'requests'}{@render statusLegend()}{/if}

	{#if error}
		<PageState
			variant="error"
			title="โหลดปฏิทินนิเทศไม่สำเร็จ"
			actionLabel="ลองโหลดปฏิทินอีกครั้ง"
			onaction={onretry}
		/>
	{:else}
		<div
			class={cn(
				'grid items-start gap-4',
				view !== 'staff' && 'xl:grid-cols-[minmax(0,1fr)_minmax(0,20rem)]'
			)}
			aria-busy={loading}
			data-testid={view === 'staff' ? 'supervision-calendar-schedule' : undefined}
		>
			{#if loading}
				<div
					class={cn('min-w-0 sm:h-[40rem]', view === 'staff' ? 'h-[27rem]' : 'h-[33rem]')}
					role="status"
					aria-label="กำลังโหลดปฏิทินนิเทศ"
				>
					<Skeleton class="h-full w-full rounded-xl" />
				</div>
				{#if view !== 'staff'}{@render selectedDay()}{/if}
			{:else if view === 'staff'}
				<div bind:this={grid} class="@container min-w-0 rounded-xl border bg-card">
					<div
						class="staff-weekdays border-b bg-muted/30 text-xs font-medium text-muted-foreground"
					>
						{#each CALENDAR_WEEKDAY_LABELS as label (label)}
							<div class="px-2 py-2 text-center">{label}</div>
						{/each}
					</div>
					{#each staffWeeks as { cells } (cells[0].date)}
						<div class="staff-week">
							{#each cells as cell (cell.date)}
								{@const selected = activeDate === cell.date}
								{@const dayBookings = bookingsByDate.get(cell.date) ?? []}
								<div
									class={cn(
										'staff-day relative min-w-0',
										!cell.inCurrentMonth && 'bg-muted/30 text-muted-foreground',
										selected && 'bg-primary/5 ring-2 ring-primary ring-inset'
									)}
									data-supervision-day={cell.date}
								>
									<button
										type="button"
										class="flex min-h-10 cursor-pointer items-center justify-center gap-1 px-2 py-1 text-xs font-medium hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-none after:absolute after:inset-0"
										aria-label={savedScheduleDateLabel(cell.date)}
										aria-current={cell.date === todayDate ? 'date' : undefined}
										aria-pressed={selected}
										aria-haspopup={dayBookings.length ? 'dialog' : undefined}
										data-calendar-date={cell.date}
										onclick={(event) => selectDate(cell.date, event.currentTarget)}
									>
										<time
											datetime={cell.date}
											class={cn(
												'block rounded-full px-2 py-0.5',
												cell.date === todayDate && 'bg-primary text-primary-foreground'
											)}
										>
											<span class="staff-day-label"
												>{shortDayFormatter.format(new Date(`${cell.date}T00:00:00Z`))}</span
											>
											<span class="staff-day-number">{cell.dayNumber}</span>
										</time>
									</button>
									{#if dayBookings.length}
										<ul class="divide-y px-2 text-foreground">
											{#each dayBookings as { booking, periods } (booking.id)}
												{@const schedule = calendarScheduleSummary(periods)}
												{@const pending = booking.status === 'requested'}
												<li class="staff-booking wrap-anywhere py-2 text-xs leading-normal">
													<p class="flex items-baseline gap-1.5 font-medium">
														<span
															class={cn(
																'size-2 shrink-0',
																pending
																	? 'rounded-sm border border-dashed border-primary'
																	: 'rounded-full bg-primary'
															)}
															aria-hidden="true"
														></span>
														<span class="sr-only">{pending ? 'รออนุมัติคำขอ' : 'ยืนยันแล้ว'}</span>
														<span class="min-w-0"
															>{booking.observedDisplayName ?? 'ครูผู้รับนิเทศ'}</span
														>
													</p>
													<div class="pl-3.5 tabular-nums text-muted-foreground">
														{#if schedule.timeLabel}
															<p>{schedule.timeLabel}</p>
														{:else}
															{#each schedule.periods as period (period.id)}
																<p>{period.timeLabel}</p>
															{/each}
														{/if}
													</div>
												</li>
											{/each}
										</ul>
									{/if}
								</div>
							{/each}
						</div>
					{/each}
				</div>
			{:else}
				<div bind:this={grid} class="h-[33rem] min-w-0 sm:h-[40rem]">
					<CalendarMonthGrid
						monthDate={monthStart}
						{events}
						{pendingRequests}
						{todayDate}
						selectedDate={activeDate}
						onselect={selectDate}
						fillHeight
						hideMobileTimes
						hidePendingPrefix
					/>
				</div>
				{@render selectedDay()}
			{/if}
		</div>
	{/if}
</section>

{#if view === 'staff'}
	<Dialog.Root
		open={detailsOpen}
		onOpenChange={(open) => {
			if (!open) detailsRequest = undefined;
		}}
	>
		<Dialog.Content
			class="flex max-h-[calc(100dvh-2rem)] flex-col gap-0 overflow-hidden p-0"
			showCloseButton={false}
			onOpenAutoFocus={() => {
				detailsReturnFocus = { date: activeDate, scope: scheduleScope };
			}}
			onCloseAutoFocus={(event) => {
				event.preventDefault();
				if (detailsReturnFocus?.date === activeDate && detailsReturnFocus.scope === scheduleScope)
					focusDay(detailsReturnFocus.date);
			}}
		>
			{#if detailsOpen}
				<Dialog.Header class="relative shrink-0 border-b px-4 py-3 pr-[64px] text-left">
					<Dialog.Title>นัดนิเทศ {savedScheduleDateLabel(activeDate)}</Dialog.Title>
					<Dialog.Description>เวลาไทย</Dialog.Description>
					<Dialog.Close
						class={cn(
							buttonVariants({ variant: 'ghost', size: 'icon-lg' }),
							'absolute top-1.5 right-2 size-[44px]'
						)}
						aria-label="ปิดรายละเอียดนัดนิเทศ"
					>
						<X aria-hidden="true" />
					</Dialog.Close>
				</Dialog.Header>
				<!-- svelte-ignore a11y_no_noninteractive_tabindex (Native scroll regions need keyboard focus for arrow and page navigation.) -->
				<div
					class="min-h-0 overflow-y-auto overscroll-contain px-4 pb-4 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-hidden"
					tabindex="0"
					role="region"
					aria-label="รายการนัดนิเทศ"
				>
					{@render bookingList()}
				</div>
			{/if}
		</Dialog.Content>
	</Dialog.Root>
{/if}

{#snippet selectedDay()}
	<Card.Root class="min-w-0 gap-3 p-4" role="region" aria-labelledby={`${descriptionId}-day`}>
		<div class="space-y-1">
			<p class="text-xs font-medium text-muted-foreground">กำหนดการประจำวันที่เลือก</p>
			<h3 id={`${descriptionId}-day`} class="font-semibold" aria-live="polite">
				{savedScheduleDateLabel(activeDate)}
			</h3>
		</div>
		{#if loading}
			<Skeleton class="h-4 w-40 max-w-full" />
			<Skeleton class="h-4 w-28 max-w-full" />
		{:else if bookingsForDay.length}
			{@render bookingList()}
		{:else}
			<p class="text-sm text-muted-foreground">{selectedDayEmptyLabel}</p>
		{/if}
	</Card.Root>
{/snippet}

{#snippet bookingList()}
	<ul class={cn('divide-y', view !== 'staff' && 'border-t')}>
		{#each bookingsForDay as { booking, periods } (booking.id)}
			{@const schedule = calendarScheduleSummary(periods)}
			{@const cycleTitle = cycleTitles.get(booking.cycleId)}
			<li class="space-y-2 py-3 last:pb-0">
				<div class="flex flex-wrap items-start justify-between gap-1">
					<div class="min-w-0">
						<p class="flex items-baseline gap-1.5 font-semibold wrap-anywhere">
							{#if view !== 'staff' && booking.status === 'requested'}
								<span
									class="size-2 shrink-0 rounded-sm border border-dashed border-primary"
									aria-hidden="true"
								></span>
							{/if}
							<span class="min-w-0">{booking.observedDisplayName ?? 'ครูผู้รับนิเทศ'}</span>
						</p>
						{#if (view === 'staff' || cycleIds.size > 1) && cycleTitle}
							<p class="text-xs wrap-anywhere text-muted-foreground">{cycleTitle}</p>
						{/if}
					</div>
					{#if view === 'staff'}
						<Badge variant={booking.status === 'requested' ? 'outline' : 'secondary'}>
							{booking.status === 'requested' ? 'รออนุมัติคำขอ' : 'ยืนยันแล้ว'}
						</Badge>
					{:else if booking.status === 'requested'}
						<span class="sr-only">{supervisionStatusLabel(booking.status)}</span>
					{:else if booking.status !== 'confirmed'}
						<div class="flex flex-wrap gap-1">
							<Badge variant="secondary">{supervisionStatusLabel(booking.status)}</Badge>
							{#if submitted?.(booking)}
								<Badge variant="outline" class="border-success/30 bg-success/10 text-success"
									>ส่งผลแล้ว</Badge
								>
							{/if}
						</div>
					{/if}
				</div>
				<div class="text-sm">
					<p class="font-medium">
						{schedule.periodTitle}{#if schedule.timeLabel}
							<span class="tabular-nums text-muted-foreground">{` · ${schedule.timeLabel}`}</span>
						{/if}
					</p>
					{#if !schedule.timeLabel}
						<ul class="mt-1 space-y-1 text-sm tabular-nums">
							{#each schedule.periods as period (period.id)}
								<li>{period.label ?? 'ไม่ระบุคาบ'} · {period.timeLabel}</li>
							{/each}
						</ul>
					{/if}
					{@render bookingNotes?.(booking, periods)}
				</div>
				<dl class="text-sm">
					<dt class="text-muted-foreground">ผู้ประเมิน</dt>
					<dd class="wrap-anywhere">
						{#if booking.evaluatorDisplayNames.length}
							<ul>
								{#each booking.evaluatorDisplayNames as name, index (index)}
									<li>{name.trim() || 'ไม่ทราบชื่อผู้ประเมิน'}</li>
								{/each}
							</ul>
						{:else}
							ยังไม่มอบหมายผู้ประเมิน
						{/if}
					</dd>
				</dl>
				{#if bookingActions}
					<div class="flex flex-wrap items-center gap-2">
						{@render bookingActions(booking)}
					</div>
				{/if}
			</li>
		{/each}
	</ul>
{/snippet}

<style>
	.staff-weekdays,
	.staff-day-number {
		display: none;
	}

	.staff-day {
		display: grid;
		min-block-size: 4rem;
		grid-template-columns: 6.5rem minmax(0, 1fr);
		align-items: start;
	}

	.staff-week + .staff-week,
	.staff-week > :not(:first-child) {
		border-top: 1px solid var(--color-border);
	}

	@container (min-width: 36rem) {
		.staff-booking {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	@container (min-width: 52rem) {
		.staff-weekdays,
		.staff-week {
			display: grid;
			grid-template-columns: repeat(7, minmax(0, 1fr));
		}

		.staff-week > :not(:first-child) {
			border-top: 0;
		}

		.staff-day {
			min-block-size: 6.25rem;
			grid-row: 1;
			grid-template-columns: minmax(0, 1fr);
			align-content: start;
		}

		.staff-day ~ .staff-day {
			border-inline-start: 1px solid var(--color-border);
		}

		.staff-day-number,
		.staff-booking {
			display: block;
		}

		.staff-day-label {
			display: none;
		}
	}
</style>
