use super::super::models::{AcademicTermStatus, AcademicYearStatus};
use school_database::DbSession;
use school_errors::AppError;
use school_tenancy::{ObservedConnection, TenantPool};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

// Two-int advisory keys occupy a different namespace from existing bigint entity locks.
pub const TRANSITION_NAMESPACE: i32 = 0x534F_4143;
pub const TRANSITION_KEY: i32 = 1;

#[derive(Debug, Clone, Copy, sqlx::FromRow)]
pub struct AcademicWriteState {
    pub year_status: AcademicYearStatus,
    pub term_status: AcademicTermStatus,
}

fn year_is_writable(status: AcademicYearStatus) -> bool {
    !matches!(
        status,
        AcademicYearStatus::Closed | AcademicYearStatus::Archived
    )
}

impl AcademicWriteState {
    pub fn is_writable(&self) -> bool {
        year_is_writable(self.year_status)
            && !matches!(
                self.term_status,
                AcademicTermStatus::Closed | AcademicTermStatus::Cancelled
            )
    }

    pub fn require_writable(&self) -> Result<(), AppError> {
        if self.is_writable() {
            Ok(())
        } else {
            Err(AppError::Conflict(
                "ปีหรือภาคเรียนนี้ปิดแล้วหรือยกเลิกแล้ว ดูข้อมูลเดิมได้ แต่แก้ไขผ่านงานปกติไม่ได้".into(),
            ))
        }
    }
}

/// Source writers (including dedicated corrections) coordinate before entity locks.
pub async fn lock_transition_shared(tx: &mut Transaction<'_, Postgres>) -> Result<(), AppError> {
    DbSession::new(&mut **tx)
        .query(
            "academic_core.services.lifecycle_guard.lock_transition_shared",
            "SELECT pg_advisory_xact_lock_shared($1,$2)",
        )
        .bind(TRANSITION_NAMESPACE)
        .bind(TRANSITION_KEY)
        .execute()
        .await?;
    Ok(())
}

/// Lifecycle takes this before readiness reads. Cross-year Core commands also
/// take it before discovering their year set, never after locking an entity.
pub async fn lock_transition(tx: &mut Transaction<'_, Postgres>) -> Result<(), AppError> {
    DbSession::new(&mut **tx)
        .query(
            "academic_core.services.lifecycle_guard.lock_transition",
            "SELECT pg_advisory_xact_lock($1,$2)",
        )
        .bind(TRANSITION_NAMESPACE)
        .bind(TRANSITION_KEY)
        .execute()
        .await?;
    Ok(())
}

/// Acquire the transition lock before beginning a transaction that needs a
/// stable snapshot of writes committed by the preceding lock holder.
pub async fn checkout_transition_session(
    pool: &PgPool,
    operation: &'static str,
) -> Result<ObservedConnection, AppError> {
    let mut connection = TenantPool::observed_checkout_pool(pool, operation).await?;
    // Cancellation can occur after PostgreSQL grants the lock but before the
    // response arrives. Never return that session to the pool implicitly.
    connection.close_on_drop();
    DbSession::new(&mut *connection)
        .query(
            "academic_core.services.lifecycle_guard.checkout_transition_session",
            "SELECT pg_advisory_lock($1,$2)",
        )
        .bind(TRANSITION_NAMESPACE)
        .bind(TRANSITION_KEY)
        .execute()
        .await?;
    Ok(connection)
}

pub async fn release_transition_session(mut connection: ObservedConnection) {
    let result: Result<bool, sqlx::Error> = DbSession::new(&mut *connection)
        .scalar(
            "academic_core.services.lifecycle_guard.release_transition_session",
            "SELECT pg_advisory_unlock($1,$2)",
        )
        .bind(TRANSITION_NAMESPACE)
        .bind(TRANSITION_KEY)
        .fetch_one()
        .await;
    match result {
        Ok(true) => connection.return_to_pool().await,
        Ok(false) => tracing::warn!("Academic transition session no longer held its lock"),
        Err(error) => tracing::warn!(
            error = school_database::error_class(&error),
            "Failed to release the academic transition session lock"
        ),
    }
}

/// Lock ordering is tenant transition, year, term, then the caller's entities.
/// Read-with-lazy-initialization callers may inspect this state without creating
/// any missing configuration when the context is closed.
pub async fn lock_context(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
    term: Uuid,
) -> Result<AcademicWriteState, AppError> {
    lock_context_with_term_mode(tx, year, term, false).await
}

async fn lock_context_with_term_mode(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
    term: Uuid,
    exclusive_term: bool,
) -> Result<AcademicWriteState, AppError> {
    lock_transition_shared(tx).await?;
    let year_status = DbSession::new(&mut **tx)
        .scalar(
            "academic_core.services.lifecycle_guard.lock_context_with_term_mode",
            "SELECT status FROM academic_years WHERE id=$1 FOR SHARE",
        )
        .bind(year)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบปีการศึกษา".into()))?;
    let term_query = if exclusive_term {
        "SELECT status FROM academic_terms WHERE id=$1 AND academic_year_id=$2 FOR UPDATE"
    } else {
        "SELECT status FROM academic_terms WHERE id=$1 AND academic_year_id=$2 FOR SHARE"
    };
    let term_status = DbSession::new(&mut **tx)
        .scalar(
            "academic_core.services.lifecycle_guard.lock_context_with_term_mode",
            term_query,
        )
        .bind(term)
        .bind(year)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::ValidationError("ภาคเรียนไม่อยู่ในปีการศึกษาที่เลือก".into()))?;
    Ok(AcademicWriteState {
        year_status,
        term_status,
    })
}

pub async fn require_term_write(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
    term: Uuid,
) -> Result<(), AppError> {
    lock_context(tx, year, term).await?.require_writable()
}

/// Independent year-owned inserts coordinate with lifecycle closure without
/// excluding term writers or other inserts. Callers must lock their own entities
/// and any shared allocators after this guard, and never upgrade it to exclusive.
pub async fn require_year_write_shared(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
) -> Result<AcademicYearStatus, AppError> {
    lock_transition_shared(tx).await?;
    let status = DbSession::new(&mut **tx)
        .scalar(
            "academic_core.services.lifecycle_guard.require_year_write_shared",
            "SELECT status FROM academic_years WHERE id=$1 FOR SHARE",
        )
        .bind(year)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบปีการศึกษา".into()))?;
    if !year_is_writable(status) {
        return Err(AppError::Conflict(
            "ปีการศึกษานี้ปิดแล้ว ดูข้อมูลเดิมได้ แต่แก้ไขผ่านงานปกติไม่ได้".into(),
        ));
    }
    Ok(status)
}

/// Year-owned writers take this mode before any child/entity lock. They must
/// not upgrade a shared year lock acquired earlier by a term-scoped writer.
pub async fn require_year_write_exclusive(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
) -> Result<AcademicYearStatus, AppError> {
    lock_transition_shared(tx).await?;
    let status = DbSession::new(&mut **tx)
        .scalar(
            "academic_core.services.lifecycle_guard.require_year_write_exclusive",
            "SELECT status FROM academic_years WHERE id=$1 FOR UPDATE",
        )
        .bind(year)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบปีการศึกษา".into()))?;
    if !year_is_writable(status) {
        return Err(AppError::Conflict(
            "ปีการศึกษานี้ปิดแล้ว ดูข้อมูลเดิมได้ แต่แก้ไขผ่านงานปกติไม่ได้".into(),
        ));
    }
    Ok(status)
}

/// Acquire the write mode initially: never upgrade a shared term lock after
/// taking domain locks, since two concurrent upgrades can deadlock.
pub async fn require_term_write_exclusive(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
    term: Uuid,
) -> Result<(), AppError> {
    lock_context_exclusive(tx, year, term)
        .await?
        .require_writable()
}

/// Serialize an acceptance receipt read before deciding whether a new write is
/// allowed. An already accepted idempotent result remains readable after closure.
pub async fn lock_context_exclusive(
    tx: &mut Transaction<'_, Postgres>,
    year: Uuid,
    term: Uuid,
) -> Result<AcademicWriteState, AppError> {
    lock_context_with_term_mode(tx, year, term, true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_is_writable_but_closed_and_cancelled_are_not() {
        assert!(AcademicWriteState {
            year_status: AcademicYearStatus::Closing,
            term_status: AcademicTermStatus::Closing
        }
        .is_writable());
        for year_status in [AcademicYearStatus::Closed, AcademicYearStatus::Archived] {
            assert!(!AcademicWriteState {
                year_status,
                term_status: AcademicTermStatus::Active
            }
            .is_writable());
        }
        for term_status in [AcademicTermStatus::Closed, AcademicTermStatus::Cancelled] {
            assert!(!AcademicWriteState {
                year_status: AcademicYearStatus::Active,
                term_status
            }
            .is_writable());
        }
    }
}
