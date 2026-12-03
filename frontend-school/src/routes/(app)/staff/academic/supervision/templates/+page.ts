import { appIdentityKey, waitForAuthenticatedUser } from '#lib/auth/settled-user.js';
import { listSupervisionTemplateSummaries } from '#lib/api/supervision.js';
import { waitForSupervisionAccess } from '#lib/supervision/supervision-access.js';
import { captureRouteLoad } from '#lib/navigation/route-load.js';
import { PERMISSIONS } from '#lib/permissions/registry.js';
import type { PageLoad } from './$types';

export const _meta = {
	academicContext: 'term_required' as const,
	access: {
		user_type: 'staff',
		permission: PERMISSIONS.SUPERVISION_MANAGE_SCHOOL
	}
};

export const load: PageLoad = ({ fetch, url, depends }) => {
	depends('school:app-identity');
	const routeIdentity = waitForAuthenticatedUser().then((user) => (user ? appIdentityKey() : ''));
	const academicYearId = url.searchParams.get('academicYearId');
	const academicTermId = url.searchParams.get('academicTermId');

	const access = waitForSupervisionAccess([PERMISSIONS.SUPERVISION_MANAGE_SCHOOL]);
	const templates =
		academicYearId && academicTermId
			? captureRouteLoad(
					access.then((allowed) =>
						allowed
							? listSupervisionTemplateSummaries({ requestFetch: fetch }, { academicTermId })
							: []
					),
					'โหลดแบบประเมินไม่สำเร็จ'
				)
			: null;
	return {
		identity: routeIdentity,
		title: 'แบบประเมินนิเทศ',
		observations: null,
		section: 'templates' as const,
		academicYearId,
		academicTermId,
		cycleId: '',
		cycles: null,
		templates,
		teacherStatus: null
	};
};
