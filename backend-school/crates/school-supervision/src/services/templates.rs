use school_database::DbSession;
use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::models::{
    CreateSupervisionTemplateRequest, CreateSupervisionTemplateSectionRequest,
    CreateSupervisionTemplateStepRequest, SupervisionTemplate, SupervisionTemplateItem,
    SupervisionTemplateItemType, SupervisionTemplateSection, SupervisionTemplateStatus,
    SupervisionTemplateStep, SupervisionTemplateStepActorKind, SupervisionTemplateSummary,
    SupervisionTemplateSummaryQuery, UpdateSupervisionTemplateRequest,
};
use school_academic_core::services::lifecycle_guard;
use school_errors::AppError;

use super::lifecycle::require_context_writes;
use super::shared::{
    parse_step_action_kind, parse_step_actor_kind, parse_template_item_type, parse_template_status,
};
use super::template_scope::{
    copy_template_for_term, require_no_rubric_evidence, template_scope, term_template_id,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TemplateSectionBulkRow {
    pub(super) id: Uuid,
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) sort_order: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TemplateItemBulkRow {
    pub(super) section_id: Uuid,
    pub(super) label: String,
    pub(super) description: Option<String>,
    pub(super) item_type: SupervisionTemplateItemType,
    pub(super) required: bool,
    pub(super) sort_order: i32,
}

#[derive(Debug, sqlx::FromRow)]
struct SupervisionTemplateRow {
    id: Uuid,
    title: String,
    description: Option<String>,
    status: String,
    rating_min: i32,
    rating_max: i32,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct SupervisionTemplateSectionRow {
    id: Uuid,
    template_id: Uuid,
    title: String,
    description: Option<String>,
    sort_order: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct SupervisionTemplateItemRow {
    id: Uuid,
    section_id: Uuid,
    label: String,
    description: Option<String>,
    item_type: String,
    required: bool,
    sort_order: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct SupervisionTemplateStepRow {
    id: Uuid,
    template_id: Uuid,
    step_order: i32,
    step_code: String,
    label: String,
    actor_kind: String,
    actor_permission: Option<String>,
    organization_position_code: Option<String>,
    action_kind: String,
    required: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct TemplateSummaryRow {
    id: Uuid,
    title: String,
    status: String,
    rating_min: i32,
    rating_max: i32,
    section_count: i64,
    item_count: i64,
}

/// Lists only fields needed by management tables and template selectors.
pub async fn list_template_summaries(
    pool: &PgPool,
) -> Result<Vec<SupervisionTemplateSummary>, AppError> {
    list_template_summaries_with_query(pool, SupervisionTemplateSummaryQuery::default()).await
}

pub async fn list_template_summaries_with_query(
    pool: &PgPool,
    query: SupervisionTemplateSummaryQuery,
) -> Result<Vec<SupervisionTemplateSummary>, AppError> {
    let mut connection = school_tenancy::TenantPool::observed_checkout_pool(
        pool,
        "supervision.list_template_summaries",
    )
    .await?;
    if let Some(term_id) = query.academic_term_id {
        academic_year_for_term(&mut connection, term_id).await?;
    }
    list_template_summaries_on_connection(&mut connection, query).await
}

async fn list_template_summaries_on_connection(
    connection: &mut sqlx::PgConnection,
    query: SupervisionTemplateSummaryQuery,
) -> Result<Vec<SupervisionTemplateSummary>, AppError> {
    let rows = DbSession::new(&mut *connection)
        .query_as::<TemplateSummaryRow>(
            "supervision.services.templates.list_template_summaries_on_connection",
            r#"
        WITH section_counts AS (
            SELECT template_id, COUNT(*) AS section_count
            FROM supervision_template_sections GROUP BY template_id
        ), item_counts AS (
            SELECT s.template_id, COUNT(*) AS item_count
            FROM supervision_template_sections s
            JOIN supervision_template_items i ON i.section_id = s.id
            GROUP BY s.template_id
        )
        SELECT t.id, t.title, t.status, t.rating_min, t.rating_max,
               COALESCE(s.section_count, 0)::bigint AS section_count,
               COALESCE(i.item_count, 0)::bigint AS item_count
        FROM supervision_templates t
        LEFT JOIN section_counts s ON s.template_id = t.id
        LEFT JOIN item_counts i ON i.template_id = t.id
        WHERE ($1::uuid IS NULL AND (NOT $2 OR t.source_template_id IS NULL))
           OR t.academic_term_id = $1
           OR ($1::uuid IS NOT NULL AND t.source_template_id IS NULL AND NOT EXISTS (
                SELECT 1 FROM supervision_templates revision
                WHERE revision.source_template_id = t.id AND revision.academic_term_id = $1
           ))
        ORDER BY t.created_at DESC, t.id
    "#,
        )
        .bind(query.academic_term_id)
        .bind(query.catalog_only.unwrap_or(false))
        .fetch_all()
        .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SupervisionTemplateSummary {
                id: row.id,
                title: row.title,
                status: parse_template_status(&row.status)?,
                rating_min: row.rating_min,
                rating_max: row.rating_max,
                section_count: row.section_count,
                item_count: row.item_count,
            })
        })
        .collect()
}

/// One selected summary; rubric contents remain a separate optional read.
pub async fn get_template_summary(
    pool: &PgPool,
    id: Uuid,
) -> Result<SupervisionTemplateSummary, AppError> {
    let mut connection = school_tenancy::TenantPool::observed_checkout_pool(
        pool,
        "supervision.get_template_summary",
    )
    .await?;
    get_template_summary_on_connection(&mut connection, id).await
}

pub async fn get_template_summary_on_connection(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<SupervisionTemplateSummary, AppError> {
    let row = DbSession::new(&mut *connection)
        .query_as::<TemplateSummaryRow>(
            "supervision.services.templates.get_template_summary_on_connection",
            r#"
        WITH section_counts AS (
            SELECT template_id, COUNT(*) AS section_count
            FROM supervision_template_sections WHERE template_id = $1 GROUP BY template_id
        ), item_counts AS (
            SELECT s.template_id, COUNT(*) AS item_count
            FROM supervision_template_sections s
            JOIN supervision_template_items i ON i.section_id = s.id
            WHERE s.template_id = $1 GROUP BY s.template_id
        )
        SELECT t.id, t.title, t.status, t.rating_min, t.rating_max,
               COALESCE(s.section_count, 0)::bigint AS section_count,
               COALESCE(i.item_count, 0)::bigint AS item_count
        FROM supervision_templates t
        LEFT JOIN section_counts s ON s.template_id = t.id
        LEFT JOIN item_counts i ON i.template_id = t.id
        WHERE t.id = $1
        "#,
        )
        .bind(id)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบแบบประเมินนิเทศ".into()))?;
    Ok(SupervisionTemplateSummary {
        id: row.id,
        title: row.title,
        status: parse_template_status(&row.status)?,
        rating_min: row.rating_min,
        rating_max: row.rating_max,
        section_count: row.section_count,
        item_count: row.item_count,
    })
}

pub async fn list_templates(pool: &PgPool) -> Result<Vec<SupervisionTemplate>, AppError> {
    let mut connection = school_tenancy::TenantPool::observed_checkout_pool(
        pool,
        "supervision.templates.list_templates",
    )
    .await?;

    let rows = DbSession::new(&mut *connection)
        .query_as::<SupervisionTemplateRow>(
            "supervision.services.templates.list_templates",
            r#"
        SELECT id, title, description, status, rating_min, rating_max,
               created_by, created_at, updated_at
        FROM supervision_templates
        ORDER BY created_at DESC
        "#,
        )
        .fetch_all()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to list supervision templates: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถดึงแบบประเมินนิเทศได้".to_string())
        })?;

    hydrate_templates(&mut connection, rows).await
}

pub async fn get_template(pool: &PgPool, id: Uuid) -> Result<SupervisionTemplate, AppError> {
    let mut connection = school_tenancy::TenantPool::observed_checkout_pool(
        pool,
        "supervision.templates.get_template",
    )
    .await?;
    get_template_on_connection(&mut connection, id).await
}

pub(super) async fn get_template_on_connection(
    connection: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<SupervisionTemplate, AppError> {
    let template_row = DbSession::new(&mut *connection)
        .query_as::<SupervisionTemplateRow>(
            "supervision.services.templates.get_template",
            r#"
        SELECT id, title, description, status, rating_min, rating_max,
               created_by, created_at, updated_at
        FROM supervision_templates
        WHERE id = $1
        "#,
        )
        .bind(id)
        .fetch_optional()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to get supervision template: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถดึงแบบประเมินนิเทศได้".to_string())
        })?
        .ok_or_else(|| AppError::NotFound("ไม่พบแบบประเมินนิเทศ".to_string()))?;

    hydrate_templates(connection, vec![template_row])
        .await?
        .pop()
        .ok_or_else(|| AppError::NotFound("ไม่พบแบบประเมินนิเทศ".to_string()))
}

async fn hydrate_templates(
    connection: &mut sqlx::PgConnection,
    rows: Vec<SupervisionTemplateRow>,
) -> Result<Vec<SupervisionTemplate>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let template_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();

    let section_rows = DbSession::new(&mut *connection)
        .query_as::<SupervisionTemplateSectionRow>(
            "supervision.services.templates.hydrate_templates",
            r#"
        SELECT id, template_id, title, description, sort_order, created_at, updated_at
        FROM supervision_template_sections
        WHERE template_id = ANY($1)
        ORDER BY template_id, sort_order, created_at
        "#,
        )
        .bind(&template_ids)
        .fetch_all()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to get supervision template sections: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถดึงหมวดแบบประเมินนิเทศได้".to_string())
        })?;

    let item_rows = DbSession::new(&mut *connection)
        .query_as::<SupervisionTemplateItemRow>(
            "supervision.services.templates.hydrate_templates",
            r#"
        SELECT i.id, i.section_id, i.label, i.description, i.item_type,
               i.required, i.sort_order, i.created_at, i.updated_at
        FROM supervision_template_items i
        JOIN supervision_template_sections s ON i.section_id = s.id
        WHERE s.template_id = ANY($1)
        ORDER BY s.template_id, s.sort_order, i.sort_order, i.created_at
        "#,
        )
        .bind(&template_ids)
        .fetch_all()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to get supervision template items: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถดึงหัวข้อแบบประเมินนิเทศได้".to_string())
        })?;

    let step_rows = DbSession::new(&mut *connection)
        .query_as::<SupervisionTemplateStepRow>(
            "supervision.services.templates.hydrate_templates",
            r#"
        SELECT id, template_id, step_order, step_code, label, actor_kind,
               actor_permission, organization_position_code, action_kind,
               required, created_at, updated_at
        FROM supervision_template_steps
        WHERE template_id = ANY($1)
        ORDER BY template_id, step_order, created_at
        "#,
        )
        .bind(&template_ids)
        .fetch_all()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to get supervision template steps: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถดึงขั้นตอนแบบประเมินนิเทศได้".to_string())
        })?;

    let mut sections_by_template = HashMap::<Uuid, Vec<SupervisionTemplateSectionRow>>::new();
    for section_row in section_rows {
        sections_by_template
            .entry(section_row.template_id)
            .or_default()
            .push(section_row);
    }

    let section_template_ids = sections_by_template
        .iter()
        .flat_map(|(template_id, sections)| {
            sections.iter().map(|section| (section.id, *template_id))
        })
        .collect::<HashMap<_, _>>();
    let mut items_by_template = HashMap::<Uuid, Vec<SupervisionTemplateItemRow>>::new();
    for item_row in item_rows {
        if let Some(template_id) = section_template_ids.get(&item_row.section_id) {
            items_by_template
                .entry(*template_id)
                .or_default()
                .push(item_row);
        }
    }

    let mut steps_by_template = HashMap::<Uuid, Vec<SupervisionTemplateStepRow>>::new();
    for step_row in step_rows {
        steps_by_template
            .entry(step_row.template_id)
            .or_default()
            .push(step_row);
    }

    rows.into_iter()
        .map(|row| {
            let template_id = row.id;
            template_from_rows(
                row,
                sections_by_template
                    .remove(&template_id)
                    .unwrap_or_default(),
                items_by_template.remove(&template_id).unwrap_or_default(),
                steps_by_template.remove(&template_id).unwrap_or_default(),
            )
        })
        .collect()
}

pub async fn create_template(
    pool: &PgPool,
    input: CreateSupervisionTemplateRequest,
    created_by: Uuid,
) -> Result<SupervisionTemplate, AppError> {
    validate_template_input(
        input.rating_min,
        input.rating_max,
        &input.sections,
        &input.steps,
    )?;

    let mut tx =
        school_tenancy::TenantPool::begin_observed(&pool, "supervision.templates.create_template")
            .await
            .map_err(|error| {
                tracing::error!(
                    "Failed to begin create supervision template transaction: {}",
                    school_database::error_class(&error)
                );
                AppError::InternalServerError("ไม่สามารถเริ่มสร้างแบบประเมินนิเทศได้".to_string())
            })?;

    let status = input.status.unwrap_or(SupervisionTemplateStatus::Draft);
    let template_id: Uuid = DbSession::new(&mut *tx)
        .scalar(
            "supervision.services.templates.create_template",
            r#"
        INSERT INTO supervision_templates (
            title, description, status, rating_min, rating_max, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
        )
        .bind(&input.title)
        .bind(&input.description)
        .bind(status.as_str())
        .bind(input.rating_min)
        .bind(input.rating_max)
        .bind(created_by)
        .fetch_one()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to create supervision template: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถสร้างแบบประเมินนิเทศได้".to_string())
        })?;

    insert_template_sections(&mut tx, template_id, &input.sections).await?;
    insert_template_steps(&mut tx, template_id, &input.steps).await?;

    tx.commit().await.map_err(|error| {
        tracing::error!(
            "Failed to commit create supervision template transaction: {}",
            school_database::error_class(&error)
        );
        AppError::InternalServerError("ไม่สามารถบันทึกแบบประเมินนิเทศได้".to_string())
    })?;

    get_template(pool, template_id).await
}

pub async fn update_template(
    pool: &PgPool,
    id: Uuid,
    input: UpdateSupervisionTemplateRequest,
) -> Result<SupervisionTemplate, AppError> {
    update_template_for_term(pool, id, None, input).await
}

async fn academic_year_for_term(
    connection: &mut sqlx::PgConnection,
    term_id: Uuid,
) -> Result<Uuid, AppError> {
    DbSession::new(connection)
        .scalar(
            "supervision.templates.academic_year_for_term",
            "SELECT academic_year_id FROM academic_terms WHERE id = $1",
        )
        .bind(term_id)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบภาคเรียน".into()))
}

pub async fn update_template_for_term(
    pool: &PgPool,
    id: Uuid,
    term_id: Option<Uuid>,
    input: UpdateSupervisionTemplateRequest,
) -> Result<SupervisionTemplate, AppError> {
    let mut tx =
        school_tenancy::TenantPool::begin_observed(&pool, "supervision.templates.update_template")
            .await
            .map_err(|error| {
                tracing::error!(
                    "Failed to begin update supervision template transaction: {}",
                    school_database::error_class(&error)
                );
                AppError::InternalServerError("ไม่สามารถเริ่มแก้ไขแบบประเมินนิเทศได้".to_string())
            })?;

    lifecycle_guard::lock_transition_shared(&mut tx).await?;
    if let Some(term_id) = term_id {
        let year_id = academic_year_for_term(&mut tx, term_id).await?;
        require_context_writes(&mut tx, &[(year_id, Some(term_id))]).await?;
    }
    let scope = template_scope(&mut tx, id).await?;
    if scope.academic_term_id.is_some() && scope.academic_term_id != term_id {
        return Err(AppError::Conflict(
            "แบบประเมินนี้อยู่คนละภาคเรียน กรุณาเลือกแบบประเมินของภาคเรียนที่ต้องการแก้ไข".into(),
        ));
    }
    // Serialize root edits and copies across academic years. Evaluation writes
    // take this row lock in share mode when the observation uses the root.
    DbSession::new(&mut *tx)
        .query(
            "supervision.templates.lock_catalog_template",
            "SELECT id FROM supervision_templates WHERE id = $1 FOR UPDATE",
        )
        .bind(scope.root_id)
        .fetch_one()
        .await?;
    if term_id.is_none() {
        let assigned: bool = DbSession::new(&mut *tx)
            .scalar(
                "supervision.templates.is_assigned",
                r#"SELECT EXISTS (SELECT 1 FROM supervision_cycles WHERE template_id = $1)
                      OR EXISTS (SELECT 1 FROM supervision_observations WHERE template_id = $1)
                      OR EXISTS (SELECT 1 FROM supervision_templates WHERE source_template_id = $1)"#,
            )
            .bind(scope.root_id)
            .fetch_one()
            .await?;
        if assigned {
            return Err(AppError::Conflict(
                "แบบประเมินนี้ถูกใช้งานแล้ว กรุณาเลือกภาคเรียนที่ต้องการแก้ไข".into(),
            ));
        }
    }
    let revision_id = match term_id {
        Some(term_id) => term_template_id(&mut tx, scope.root_id, term_id).await?,
        None => None,
    };
    let current_id = revision_id.unwrap_or(scope.root_id);
    if id != current_id {
        return Err(AppError::Conflict(
            "แบบประเมินของภาคเรียนนี้เปลี่ยนแล้ว กรุณาโหลดข้อมูลใหม่".into(),
        ));
    }
    let current = get_template_on_connection(&mut tx, current_id).await?;
    let title = input.title.unwrap_or(current.title);
    let description = input.description.or(current.description);
    let status = input.status.unwrap_or(current.status);
    let rating_min = input.rating_min.unwrap_or(current.rating_min);
    let rating_max = input.rating_max.unwrap_or(current.rating_max);

    if let Some(sections) = &input.sections {
        validate_template_input(
            rating_min,
            rating_max,
            sections,
            input.steps.as_deref().unwrap_or(&[]),
        )?;
    } else if rating_min >= rating_max {
        return Err(AppError::ValidationError(
            "คะแนนต่ำสุดต้องน้อยกว่าคะแนนสูงสุด".to_string(),
        ));
    }
    if let Some(term_id) = term_id {
        if revision_id.is_none()
            || input.sections.is_some()
            || input.steps.is_some()
            || rating_min != current.rating_min
            || rating_max != current.rating_max
        {
            require_no_rubric_evidence(&mut tx, scope.root_id, term_id).await?;
        }
    }
    let id = match (term_id, revision_id) {
        (Some(term_id), None) => {
            copy_template_for_term(&mut tx, current_id, scope.root_id, term_id).await?
        }
        _ => current_id,
    };

    DbSession::new(&mut *tx)
        .query(
            "supervision.services.templates.update_template",
            r#"
        UPDATE supervision_templates
        SET title = $2, description = $3, status = $4,
            rating_min = $5, rating_max = $6
        WHERE id = $1
        "#,
        )
        .bind(id)
        .bind(&title)
        .bind(&description)
        .bind(status.as_str())
        .bind(rating_min)
        .bind(rating_max)
        .execute()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to update supervision template: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถแก้ไขแบบประเมินนิเทศได้".to_string())
        })?;

    if let Some(sections) = input.sections {
        DbSession::new(&mut *tx)
            .query(
                "supervision.services.templates.update_template",
                "DELETE FROM supervision_template_sections WHERE template_id = $1",
            )
            .bind(id)
            .execute()
            .await
            .map_err(|error| {
                tracing::error!(
                    "Failed to clear supervision template sections: {}",
                    school_database::error_class(&error)
                );
                AppError::InternalServerError("ไม่สามารถแก้ไขหมวดแบบประเมินนิเทศได้".to_string())
            })?;
        insert_template_sections(&mut tx, id, &sections).await?;
    }

    if let Some(steps) = input.steps {
        DbSession::new(&mut *tx)
            .query(
                "supervision.services.templates.update_template",
                "DELETE FROM supervision_template_steps WHERE template_id = $1",
            )
            .bind(id)
            .execute()
            .await
            .map_err(|error| {
                tracing::error!(
                    "Failed to clear supervision template steps: {}",
                    school_database::error_class(&error)
                );
                AppError::InternalServerError("ไม่สามารถแก้ไขขั้นตอนแบบประเมินนิเทศได้".to_string())
            })?;
        insert_template_steps(&mut tx, id, &steps).await?;
    }

    let saved = get_template_on_connection(&mut tx, id).await?;
    tx.commit().await.map_err(|error| {
        tracing::error!(
            "Failed to commit update supervision template transaction: {}",
            school_database::error_class(&error)
        );
        AppError::InternalServerError("ไม่สามารถบันทึกแบบประเมินนิเทศได้".to_string())
    })?;

    Ok(saved)
}

fn validate_template_input(
    rating_min: i32,
    rating_max: i32,
    sections: &[CreateSupervisionTemplateSectionRequest],
    steps: &[CreateSupervisionTemplateStepRequest],
) -> Result<(), AppError> {
    if rating_min >= rating_max {
        return Err(AppError::ValidationError(
            "คะแนนต่ำสุดต้องน้อยกว่าคะแนนสูงสุด".to_string(),
        ));
    }

    if sections.is_empty() {
        return Err(AppError::ValidationError(
            "แบบประเมินต้องมีอย่างน้อย 1 หมวด".to_string(),
        ));
    }

    if sections.iter().all(|section| section.items.is_empty()) {
        return Err(AppError::ValidationError(
            "แบบประเมินต้องมีอย่างน้อย 1 หัวข้อ".to_string(),
        ));
    }

    for step in steps {
        match step.actor_kind {
            SupervisionTemplateStepActorKind::Permission if step.actor_permission.is_none() => {
                return Err(AppError::ValidationError(
                    "ขั้นตอนแบบ permission ต้องระบุ actorPermission".to_string(),
                ));
            }
            SupervisionTemplateStepActorKind::OrganizationPosition
                if step.organization_position_code.is_none() =>
            {
                return Err(AppError::ValidationError(
                    "ขั้นตอนแบบ organizationPosition ต้องระบุ organizationPositionCode".to_string(),
                ));
            }
            _ => {}
        }
    }

    Ok(())
}

async fn insert_template_sections(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    template_id: Uuid,
    sections: &[CreateSupervisionTemplateSectionRequest],
) -> Result<(), AppError> {
    let (section_rows, item_rows) = build_template_section_bulk_rows(sections);
    bulk_insert_template_sections(tx, template_id, &section_rows).await?;
    bulk_insert_template_items(tx, &item_rows).await?;

    Ok(())
}

pub(super) fn build_template_section_bulk_rows(
    sections: &[CreateSupervisionTemplateSectionRequest],
) -> (Vec<TemplateSectionBulkRow>, Vec<TemplateItemBulkRow>) {
    let mut section_rows = Vec::with_capacity(sections.len());
    let mut item_rows = Vec::new();

    for section in sections {
        let section_id = Uuid::now_v7();
        section_rows.push(TemplateSectionBulkRow {
            id: section_id,
            title: section.title.clone(),
            description: section.description.clone(),
            sort_order: section.sort_order,
        });

        item_rows.extend(section.items.iter().map(|item| TemplateItemBulkRow {
            section_id,
            label: item.label.clone(),
            description: item.description.clone(),
            item_type: item.item_type,
            required: item.required,
            sort_order: item.sort_order,
        }));
    }

    (section_rows, item_rows)
}

async fn bulk_insert_template_sections(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    template_id: Uuid,
    rows: &[TemplateSectionBulkRow],
) -> Result<(), AppError> {
    if rows.is_empty() {
        return Ok(());
    }

    let mut builder = QueryBuilder::new(
        r#"
        INSERT INTO supervision_template_sections (
            id, template_id, title, description, sort_order
        )
        "#,
    );
    builder.push_values(rows, |mut row_builder, row| {
        row_builder
            .push_bind(row.id)
            .push_bind(template_id)
            .push_bind(&row.title)
            .push_bind(&row.description)
            .push_bind(row.sort_order);
    });

    DbSession::new(&mut **tx)
        .prepared_query(
            "supervision.services.templates.bulk_insert_template_sections",
            builder.build(),
        )
        .execute()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to bulk insert supervision template sections: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถบันทึกหมวดแบบประเมินนิเทศได้".to_string())
        })?;

    Ok(())
}

async fn bulk_insert_template_items(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    rows: &[TemplateItemBulkRow],
) -> Result<(), AppError> {
    if rows.is_empty() {
        return Ok(());
    }

    let mut builder = QueryBuilder::new(
        r#"
        INSERT INTO supervision_template_items (
            section_id, label, description, item_type, required, sort_order
        )
        "#,
    );
    builder.push_values(rows, |mut row_builder, row| {
        row_builder
            .push_bind(row.section_id)
            .push_bind(&row.label)
            .push_bind(&row.description)
            .push_bind(row.item_type.as_str())
            .push_bind(row.required)
            .push_bind(row.sort_order);
    });

    DbSession::new(&mut **tx)
        .prepared_query(
            "supervision.services.templates.bulk_insert_template_items",
            builder.build(),
        )
        .execute()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to bulk insert supervision template items: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถบันทึกหัวข้อแบบประเมินนิเทศได้".to_string())
        })?;

    Ok(())
}

async fn insert_template_steps(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    template_id: Uuid,
    steps: &[CreateSupervisionTemplateStepRequest],
) -> Result<(), AppError> {
    if steps.is_empty() {
        return Ok(());
    }

    let step_orders: Vec<i32> = steps.iter().map(|step| step.step_order).collect();
    let step_codes: Vec<String> = steps.iter().map(|step| step.step_code.clone()).collect();
    let labels: Vec<String> = steps.iter().map(|step| step.label.clone()).collect();
    let actor_kinds: Vec<String> = steps
        .iter()
        .map(|step| step.actor_kind.as_str().to_string())
        .collect();
    let actor_permissions: Vec<Option<String>> = steps
        .iter()
        .map(|step| step.actor_permission.clone())
        .collect();
    let organization_position_codes: Vec<Option<String>> = steps
        .iter()
        .map(|step| step.organization_position_code.clone())
        .collect();
    let action_kinds: Vec<String> = steps
        .iter()
        .map(|step| step.action_kind.as_str().to_string())
        .collect();
    let required_flags: Vec<bool> = steps.iter().map(|step| step.required).collect();

    DbSession::new(&mut **tx)
        .query(
            "supervision.services.templates.insert_template_steps",
            r#"
        INSERT INTO supervision_template_steps (
            template_id, step_order, step_code, label, actor_kind, actor_permission,
            organization_position_code, action_kind, required
        )
        SELECT $1, step_order, step_code, label, actor_kind, actor_permission,
               organization_position_code, action_kind, required
        FROM UNNEST(
            $2::int4[], $3::text[], $4::text[], $5::text[], $6::text[],
            $7::text[], $8::text[], $9::bool[]
        ) AS rows(
            step_order, step_code, label, actor_kind, actor_permission,
            organization_position_code, action_kind, required
        )
        "#,
        )
        .bind(template_id)
        .bind(&step_orders)
        .bind(&step_codes)
        .bind(&labels)
        .bind(&actor_kinds)
        .bind(&actor_permissions)
        .bind(&organization_position_codes)
        .bind(&action_kinds)
        .bind(&required_flags)
        .execute()
        .await
        .map_err(|error| {
            tracing::error!(
                "Failed to insert supervision template steps: {}",
                school_database::error_class(&error)
            );
            AppError::InternalServerError("ไม่สามารถบันทึกขั้นตอนแบบประเมินนิเทศได้".to_string())
        })?;

    Ok(())
}

fn template_from_rows(
    row: SupervisionTemplateRow,
    section_rows: Vec<SupervisionTemplateSectionRow>,
    item_rows: Vec<SupervisionTemplateItemRow>,
    step_rows: Vec<SupervisionTemplateStepRow>,
) -> Result<SupervisionTemplate, AppError> {
    let mut items_by_section: HashMap<Uuid, Vec<SupervisionTemplateItem>> = HashMap::new();
    for item_row in item_rows {
        let section_id = item_row.section_id;
        items_by_section
            .entry(section_id)
            .or_default()
            .push(template_item_from_row(item_row)?);
    }

    let mut sections = Vec::with_capacity(section_rows.len());
    for section_row in section_rows {
        let section_id = section_row.id;
        sections.push(SupervisionTemplateSection {
            id: section_row.id,
            template_id: section_row.template_id,
            title: section_row.title,
            description: section_row.description,
            sort_order: section_row.sort_order,
            created_at: section_row.created_at,
            updated_at: section_row.updated_at,
            items: items_by_section.remove(&section_id).unwrap_or_default(),
        });
    }

    let mut steps = Vec::with_capacity(step_rows.len());
    for step_row in step_rows {
        steps.push(template_step_from_row(step_row)?);
    }

    Ok(SupervisionTemplate {
        id: row.id,
        title: row.title,
        description: row.description,
        status: parse_template_status(&row.status)?,
        rating_min: row.rating_min,
        rating_max: row.rating_max,
        created_by: row.created_by,
        created_at: row.created_at,
        updated_at: row.updated_at,
        sections,
        steps,
    })
}

fn template_item_from_row(
    row: SupervisionTemplateItemRow,
) -> Result<SupervisionTemplateItem, AppError> {
    Ok(SupervisionTemplateItem {
        id: row.id,
        section_id: row.section_id,
        label: row.label,
        description: row.description,
        item_type: parse_template_item_type(&row.item_type)?,
        required: row.required,
        sort_order: row.sort_order,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn template_step_from_row(
    row: SupervisionTemplateStepRow,
) -> Result<SupervisionTemplateStep, AppError> {
    Ok(SupervisionTemplateStep {
        id: row.id,
        template_id: row.template_id,
        step_order: row.step_order,
        step_code: row.step_code,
        label: row.label,
        actor_kind: parse_step_actor_kind(&row.actor_kind)?,
        actor_permission: row.actor_permission,
        organization_position_code: row.organization_position_code,
        action_kind: parse_step_action_kind(&row.action_kind)?,
        required: row.required,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CreateSupervisionTemplateItemRequest;
    #[tokio::test]
    async fn template_hydration_reuses_the_callers_only_connection() {
        let pool = school_test_db::create_named_test_pool_with_max_connections(
            "supervision_template_connection",
            1,
        )
        .await;
        school_test_db::run_test_migrations(&pool).await;
        let template = Uuid::new_v4();
        let section = Uuid::new_v4();
        sqlx::query("INSERT INTO supervision_templates (id,title) VALUES ($1,'Synthetic connection fixture')").bind(template).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO supervision_template_sections (id,template_id,title) VALUES ($1,$2,'Synthetic section')").bind(section).bind(template).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO supervision_template_items (section_id,label,item_type) VALUES ($1,'Synthetic rating','rating')").bind(section).execute(&pool).await.unwrap();
        let loaded = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            get_template(&pool, template),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(loaded.id, template);
        assert_eq!(loaded.sections.len(), 1);
        assert_eq!(loaded.sections[0].items.len(), 1);
        let mut connection = pool.acquire().await.unwrap();
        let borrowed = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            get_template_on_connection(&mut connection, template),
        )
        .await
        .expect("hydration must not reacquire its caller's pool")
        .unwrap();
        assert_eq!(borrowed.sections[0].items[0].label, "Synthetic rating");
    }
    #[test]
    fn template_bulk_rows_preserve_section_item_relationships() {
        let (section_rows, item_rows) =
            build_template_section_bulk_rows(&[CreateSupervisionTemplateSectionRequest {
                title: "ด้านการจัดกิจกรรม".to_string(),
                description: Some("ตรวจแผนและกิจกรรมการเรียนรู้".to_string()),
                sort_order: 1,
                items: vec![
                    CreateSupervisionTemplateItemRequest {
                        label: "จัดกิจกรรมตามแผน".to_string(),
                        description: None,
                        item_type: SupervisionTemplateItemType::Rating,
                        required: true,
                        sort_order: 1,
                    },
                    CreateSupervisionTemplateItemRequest {
                        label: "ข้อเสนอแนะ".to_string(),
                        description: Some("บันทึกเพิ่มเติม".to_string()),
                        item_type: SupervisionTemplateItemType::Text,
                        required: false,
                        sort_order: 2,
                    },
                ],
            }]);

        assert_eq!(section_rows.len(), 1);
        assert_eq!(item_rows.len(), 2);
        assert_ne!(section_rows[0].id, Uuid::nil());
        assert!(item_rows
            .iter()
            .all(|item| item.section_id == section_rows[0].id));
        assert_eq!(item_rows[0].item_type, SupervisionTemplateItemType::Rating);
        assert_eq!(item_rows[1].item_type, SupervisionTemplateItemType::Text);
    }
}
