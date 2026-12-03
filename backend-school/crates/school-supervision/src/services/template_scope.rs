use school_database::DbSession;
use school_errors::AppError;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(super) struct TemplateScope {
    pub(super) root_id: Uuid,
    pub(super) academic_term_id: Option<Uuid>,
}

pub(super) async fn template_scope(
    connection: &mut PgConnection,
    template_id: Uuid,
) -> Result<TemplateScope, AppError> {
    DbSession::new(connection)
        .query_as(
            "supervision.template_scope.template_scope",
            "SELECT COALESCE(source_template_id, id) AS root_id, academic_term_id
             FROM supervision_templates WHERE id = $1",
        )
        .bind(template_id)
        .fetch_optional()
        .await?
        .ok_or_else(|| AppError::NotFound("ไม่พบแบบประเมินนิเทศ".into()))
}

pub(super) async fn term_template_id(
    connection: &mut PgConnection,
    root_id: Uuid,
    term_id: Uuid,
) -> Result<Option<Uuid>, AppError> {
    Ok(DbSession::new(connection)
        .scalar(
            "supervision.template_scope.term_template_id",
            "SELECT id FROM supervision_templates
             WHERE source_template_id = $1 AND academic_term_id = $2",
        )
        .bind(root_id)
        .bind(term_id)
        .fetch_optional()
        .await?)
}

pub(super) async fn effective_template_id(
    connection: &mut PgConnection,
    template_id: Uuid,
    term_id: Uuid,
) -> Result<Uuid, AppError> {
    let scope = template_scope(connection, template_id).await?;
    Ok(term_template_id(connection, scope.root_id, term_id)
        .await?
        .unwrap_or(scope.root_id))
}

pub(super) async fn require_no_rubric_evidence(
    connection: &mut PgConnection,
    root_id: Uuid,
    term_id: Uuid,
) -> Result<(), AppError> {
    if !roots_with_rubric_evidence(connection, &[root_id], term_id)
        .await?
        .is_empty()
    {
        return Err(AppError::Conflict(
            "เปลี่ยนหัวข้อหรือเกณฑ์ในแบบประเมินที่มีการบันทึกผลประเมินแล้วไม่ได้".into(),
        ));
    }
    Ok(())
}

pub(super) async fn roots_with_rubric_evidence(
    connection: &mut PgConnection,
    root_ids: &[Uuid],
    term_id: Uuid,
) -> Result<Vec<Uuid>, AppError> {
    Ok(DbSession::new(connection)
        .scalar(
            "supervision.template_scope.roots_with_rubric_evidence",
            r#"
            SELECT DISTINCT COALESCE(template.source_template_id, template.id)
            FROM supervision_templates template
            JOIN supervision_observations o ON o.template_id = template.id
            WHERE (template.id = ANY($1) OR template.source_template_id = ANY($1))
              AND o.academic_term_id = $2
              AND (
                o.status IN ('published', 'acknowledged', 'completed')
                OR EXISTS (
                    SELECT 1 FROM supervision_evaluators e
                    WHERE e.observation_id = o.id
                      AND (e.status = 'submitted' OR e.submission_reopened OR e.submitted_at IS NOT NULL)
                  )
                OR EXISTS (
                    SELECT 1 FROM supervision_evaluator_responses r WHERE r.observation_id = o.id
                )
              )
            "#,
        )
        .bind(root_ids)
        .bind(term_id)
        .fetch_all()
        .await?)
}

/// The term's writer has excluded booking and evaluation writes before copying and rebinding.
pub(super) async fn copy_template_for_term(
    connection: &mut PgConnection,
    source_id: Uuid,
    root_id: Uuid,
    term_id: Uuid,
) -> Result<Uuid, AppError> {
    let template_id: Uuid = DbSession::new(&mut *connection)
        .scalar(
            "supervision.template_scope.copy_template_for_term",
            r#"
            INSERT INTO supervision_templates (
                title, description, status, rating_min, rating_max, created_by,
                academic_term_id, source_template_id
            )
            SELECT title, description, status, rating_min, rating_max, created_by, $2, $3
            FROM supervision_templates WHERE id = $1
            RETURNING id
            "#,
        )
        .bind(source_id)
        .bind(term_id)
        .bind(root_id)
        .fetch_one()
        .await?;
    DbSession::new(&mut *connection)
        .query(
            "supervision.template_scope.copy_sections_and_items",
            r#"
            WITH sections AS MATERIALIZED (
                SELECT id AS old_id, uuidv7() AS new_id, title, description, sort_order
                FROM supervision_template_sections WHERE template_id = $1
            ), copied AS (
                INSERT INTO supervision_template_sections (id, template_id, title, description, sort_order)
                SELECT new_id, $2, title, description, sort_order FROM sections
                RETURNING id
            )
            INSERT INTO supervision_template_items (section_id, label, description, item_type, required, sort_order)
            SELECT copied.id, i.label, i.description, i.item_type, i.required, i.sort_order
            FROM sections
            JOIN copied ON copied.id = sections.new_id
            JOIN supervision_template_items i ON i.section_id = sections.old_id
            "#,
        )
        .bind(source_id)
        .bind(template_id)
        .execute()
        .await?;
    DbSession::new(&mut *connection)
        .query(
            "supervision.template_scope.copy_template_steps",
            r#"
            INSERT INTO supervision_template_steps (
                template_id, step_order, step_code, label, actor_kind, actor_permission,
                organization_position_code, action_kind, required
            )
            SELECT $2, step_order, step_code, label, actor_kind, actor_permission,
                   organization_position_code, action_kind, required
            FROM supervision_template_steps WHERE template_id = $1
            "#,
        )
        .bind(source_id)
        .bind(template_id)
        .execute()
        .await?;
    DbSession::new(connection)
        .query(
            "supervision.template_scope.rebind_term_bookings",
            "UPDATE supervision_observations SET template_id = $3
             WHERE academic_term_id = $1 AND template_id = $2
               AND status IN ('requested', 'planned', 'in_progress', 'returned')",
        )
        .bind(term_id)
        .bind(root_id)
        .bind(template_id)
        .execute()
        .await?;
    Ok(template_id)
}
