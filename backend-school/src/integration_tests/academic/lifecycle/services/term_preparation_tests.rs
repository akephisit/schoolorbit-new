use school_authorization::ActorContext;
use std::collections::HashSet;

use uuid::Uuid;

use super::term_preparation::{apply, normalize_input, preview, validate_checksum};
use crate::integration_tests::academic::{
    core,
    delivery::services::offerings,
    lifecycle::models::{
        ApplyTermPreparationInput, PreviewTermPreparationInput, TermPreparationDateMapping,
        TermPreparationEntityMapping, TermPreparationMappings,
    },
};
use crate::test_permission_codes as codes;
use school_academic_core::ports::{TermPreparationMappingKind, TermPreparationModule};

fn preparation_mappings() -> TermPreparationMappings {
    TermPreparationMappings {
        entities: vec![],
        dates: vec![],
    }
}

#[test]
fn preparation_input_requires_unique_modules_and_bounded_unambiguous_mappings() {
    assert!(normalize_input(
        Uuid::new_v4(),
        Uuid::new_v4(),
        &[TermPreparationModule::Delivery],
        &preparation_mappings(),
    )
    .is_ok());

    assert!(
        normalize_input(Uuid::new_v4(), Uuid::new_v4(), &[], &preparation_mappings(),).is_err()
    );
    assert!(normalize_input(
        Uuid::new_v4(),
        Uuid::new_v4(),
        &[
            TermPreparationModule::Delivery,
            TermPreparationModule::Delivery,
        ],
        &preparation_mappings(),
    )
    .is_err());

    let source = Uuid::new_v4();
    let target_a = Uuid::new_v4();
    let target_b = Uuid::new_v4();
    let mappings = TermPreparationMappings {
        entities: vec![
            TermPreparationEntityMapping {
                kind: TermPreparationMappingKind::Teacher,
                source_id: source,
                target_id: target_a,
            },
            TermPreparationEntityMapping {
                kind: TermPreparationMappingKind::Teacher,
                source_id: source,
                target_id: target_b,
            },
        ],
        dates: Vec::new(),
    };
    assert!(normalize_input(
        Uuid::new_v4(),
        Uuid::new_v4(),
        &[TermPreparationModule::Timetable],
        &mappings,
    )
    .is_err());
}

#[test]
fn preparation_normalization_is_deterministic() {
    let first = Uuid::from_u128(1);
    let second = Uuid::from_u128(2);
    let mappings = TermPreparationMappings {
        entities: vec![
            TermPreparationEntityMapping {
                kind: TermPreparationMappingKind::Room,
                source_id: second,
                target_id: second,
            },
            TermPreparationEntityMapping {
                kind: TermPreparationMappingKind::Teacher,
                source_id: first,
                target_id: first,
            },
        ],
        dates: Vec::new(),
    };
    let normalized = normalize_input(
        Uuid::from_u128(10),
        Uuid::from_u128(11),
        &[
            TermPreparationModule::Timetable,
            TermPreparationModule::Delivery,
        ],
        &mappings,
    )
    .unwrap();
    assert_eq!(
        normalized.modules,
        vec![
            TermPreparationModule::Delivery,
            TermPreparationModule::Timetable
        ]
    );
    assert_eq!(
        normalized
            .mappings
            .entities
            .iter()
            .map(|mapping| (mapping.kind, mapping.source_id))
            .collect::<HashSet<_>>()
            .len(),
        2
    );
    assert!(validate_checksum(&"a".repeat(64)).is_ok());
    assert!(validate_checksum(&"A".repeat(64)).is_err());
    assert!(validate_checksum("short").is_err());
}

async fn delivery_preparation_fixture(name: &str) -> (sqlx::PgPool, ActorContext, Uuid, Uuid) {
    let pool = core::services_tests::prepare_core_fixture(name).await;
    let actor = ActorContext {
        user_id: sqlx::query_scalar(
            "SELECT id FROM users WHERE user_type='staff' ORDER BY id LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        permissions: vec![codes::ACADEMIC_LIFECYCLE_MANAGE_SCHOOL.into()],
    };
    let (source_term_id, source_year_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT id,academic_year_id FROM academic_terms WHERE status='active' ORDER BY sequence_no,id LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (target_term_id, target_year_id): (Uuid, Uuid) = sqlx::query_as(
        r#"SELECT term.id,term.academic_year_id
           FROM academic_terms term
           JOIN academic_years year ON year.id=term.academic_year_id
           WHERE term.status='planning'
             AND year.year > (SELECT year FROM academic_years WHERE id=$1)
           ORDER BY year.year,term.sequence_no
           LIMIT 1"#,
    )
    .bind(source_year_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO bell_schedule_periods(
               id,bell_schedule_id,name,start_time,end_time,order_index,applicable_days
           )
           SELECT gen_random_uuid(),target_term.bell_schedule_id,source_period.name,
                  source_period.start_time,source_period.end_time,source_period.order_index,
                  source_period.applicable_days
           FROM academic_terms source_term
           JOIN bell_schedule_periods source_period
             ON source_period.bell_schedule_id=source_term.bell_schedule_id
           CROSS JOIN academic_terms target_term
           WHERE source_term.id=$1 AND target_term.id=$2
             AND NOT EXISTS (
                 SELECT 1 FROM bell_schedule_periods target_period
                 WHERE target_period.bell_schedule_id=target_term.bell_schedule_id
                   AND target_period.order_index=source_period.order_index
             )"#,
    )
    .bind(source_term_id)
    .bind(target_term_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO academic_year_grade_levels(academic_year_id,grade_level_id)
           SELECT $1,grade_level_id
           FROM academic_year_grade_levels
           WHERE academic_year_id=$2
           ON CONFLICT DO NOTHING"#,
    )
    .bind(target_year_id)
    .bind(source_year_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO homerooms(
               id,code,name,academic_year_id,grade_level_id,room_number,is_active,
               metadata,study_program_id,capacity,row_version,migration_provenance
           )
           SELECT gen_random_uuid(),'PREP-' || code,name,$1,grade_level_id,room_number,true,
                  '{}'::jsonb,study_program_id,capacity,1,'{}'::jsonb
           FROM homerooms source
           WHERE academic_year_id=$2 AND is_active
             AND NOT EXISTS (
                 SELECT 1 FROM homerooms target
                 WHERE target.academic_year_id=$1
                   AND target.grade_level_id=source.grade_level_id
                   AND target.room_number=source.room_number
             )"#,
    )
    .bind(target_year_id)
    .bind(source_year_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE academic_terms SET status='closed',row_version=row_version+1 WHERE id=$1")
        .bind(source_term_id)
        .execute(&pool)
        .await
        .unwrap();
    (pool, actor, source_term_id, target_term_id)
}

#[tokio::test]
async fn preparation_requires_a_future_term_in_an_open_target_year() {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_future_boundary").await;
    let (source_year_id, target_year_id, target_year_number): (Uuid, Uuid, i32) = sqlx::query_as("SELECT source.academic_year_id,target.academic_year_id,year.year FROM academic_terms source CROSS JOIN academic_terms target JOIN academic_years year ON year.id=target.academic_year_id WHERE source.id=$1 AND target.id=$2")
        .bind(source_term_id).bind(target_term_id).fetch_one(&pool).await.unwrap();
    let request = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Delivery],
        mappings: preparation_mappings(),
    };
    let source_year_number: i32 = sqlx::query_scalar("SELECT year FROM academic_years WHERE id=$1")
        .bind(source_year_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE academic_years SET year=$2 WHERE id=$1")
        .bind(target_year_id)
        .bind(source_year_number - 100)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        preview(&pool, &actor, request.clone()).await,
        Err(school_errors::AppError::Conflict(_))
    ));
    sqlx::query("UPDATE academic_years SET year=$2 WHERE id=$1")
        .bind(target_year_id)
        .bind(target_year_number)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE academic_years SET status='closed' WHERE id=$1")
        .bind(target_year_id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        preview(&pool, &actor, request).await,
        Err(school_errors::AppError::Conflict(_))
    ));
}

#[tokio::test]
async fn delivery_preparation_preview_is_read_only_and_apply_saves_only_current_target_configuration(
) {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_current_delivery").await;
    let facts = |term| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_,serde_json::Value>("SELECT jsonb_build_object('offerings',(SELECT jsonb_agg(to_jsonb(o) ORDER BY id) FROM learning_offerings o WHERE academic_term_id=$1),'memberships',(SELECT jsonb_agg(to_jsonb(m) ORDER BY m.id) FROM learning_group_students m JOIN learning_groups g ON g.id=m.learning_group_id WHERE g.academic_term_id=$1))").bind(term).fetch_one(&pool).await.unwrap()
        }
    };
    let source_before = facts(source_term_id).await;
    let target_before = facts(target_term_id).await;
    let input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Delivery],
        mappings: preparation_mappings(),
    };
    let workspace = preview(&pool, &actor, input.clone()).await.unwrap();
    assert!(workspace.can_apply, "{:?}", workspace.findings);
    assert!(workspace.modules[0].proposed_count > 0);
    assert_eq!(target_before, facts(target_term_id).await);
    let request = ApplyTermPreparationInput {
        request_id: Uuid::new_v4(),
        source_checksum: workspace.source_checksum,
        source_term_id,
        target_term_id,
        modules: input.modules,
        mappings: input.mappings,
    };
    let outcome = apply(&pool, &actor, request.clone()).await.unwrap();
    assert!(outcome.modules[0].created_count > 0);
    let current = facts(target_term_id).await;
    assert!(current["offerings"].as_array().unwrap().len() > 0);
    assert!(current["memberships"].is_null());
    let replay = apply(&pool, &actor, request).await.unwrap();
    assert_eq!(
        serde_json::to_value(replay).unwrap(),
        serde_json::to_value(&outcome).unwrap()
    );
    assert_eq!(current, facts(target_term_id).await);
    assert_eq!(source_before, facts(source_term_id).await);
    let retained = preview(
        &pool,
        &actor,
        PreviewTermPreparationInput {
            source_term_id,
            target_term_id,
            modules: vec![TermPreparationModule::Delivery],
            mappings: preparation_mappings(),
        },
    )
    .await
    .unwrap();
    assert!(retained.can_apply, "{:?}", retained.findings);
    let retained = apply(
        &pool,
        &actor,
        ApplyTermPreparationInput {
            request_id: Uuid::new_v4(),
            source_checksum: retained.source_checksum,
            source_term_id,
            target_term_id,
            modules: vec![TermPreparationModule::Delivery],
            mappings: preparation_mappings(),
        },
    )
    .await
    .unwrap();
    assert_eq!(retained.modules[0].created_count, 0);
    assert_eq!(current, facts(target_term_id).await);
    assert!(
        sqlx::query("DELETE FROM academic_term_preparation_runs WHERE id=$1")
            .bind(outcome.run_id)
            .execute(&pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn selected_module_preparation_is_atomic_replay_safe_and_omits_operational_records() {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_all_modules").await;
    let base_mappings = preparation_mappings();
    let offering_date = chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    let date_mappings = vec![TermPreparationDateMapping {
        source_date: chrono::NaiveDate::from_ymd_opt(2025, 9, 15).unwrap(),
        target_date: offering_date + chrono::Duration::days(137),
    }];
    let source_facts_sql = r#"SELECT jsonb_build_object(
        'offerings',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM learning_offerings r WHERE academic_term_id=$1),
        'groups',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM learning_groups r WHERE academic_term_id=$1),
        'plans',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM course_assessment_plans r WHERE academic_term_id=$1),
        'phases',(SELECT jsonb_agg(to_jsonb(r) ORDER BY r.id) FROM course_assessment_phases r JOIN course_assessment_plans p ON p.id=r.plan_id WHERE p.academic_term_id=$1),
        'timetables',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM academic_timetables r WHERE academic_term_id=$1),
        'examRounds',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM academic_exam_rounds r WHERE academic_term_id=$1),
        'examDays',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM academic_exam_days r WHERE academic_term_id=$1),
        'cycles',(SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM supervision_cycles r WHERE academic_term_id=$1))"#;
    let source_before: serde_json::Value = sqlx::query_scalar(source_facts_sql)
        .bind(source_term_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let modules = TermPreparationModule::ALL.to_vec();
    let initial_workspace = preview(
        &pool,
        &actor,
        PreviewTermPreparationInput {
            source_term_id,
            target_term_id,
            modules: modules.clone(),
            mappings: base_mappings.clone(),
        },
    )
    .await
    .unwrap();
    assert!(
        initial_workspace
            .modules
            .iter()
            .all(|evidence| evidence.source_count > 0),
        "fixture must exercise every selected provider: {:?}",
        initial_workspace.modules
    );
    assert!(!initial_workspace.can_apply);
    assert!(initial_workspace
        .findings
        .iter()
        .any(|finding| finding.code.starts_with("mapping.")));
    let opening_preparation = preview(
        &pool,
        &actor,
        PreviewTermPreparationInput {
            source_term_id,
            target_term_id,
            modules: vec![
                TermPreparationModule::Delivery,
                TermPreparationModule::Assessments,
            ],
            mappings: base_mappings.clone(),
        },
    )
    .await
    .unwrap();
    assert!(
        opening_preparation.can_apply,
        "{:?}",
        opening_preparation.findings
    );
    let opening_request = ApplyTermPreparationInput {
        request_id: Uuid::new_v4(),
        source_checksum: opening_preparation.source_checksum,
        source_term_id,
        target_term_id,
        modules: vec![
            TermPreparationModule::Delivery,
            TermPreparationModule::Assessments,
        ],
        mappings: base_mappings.clone(),
    };
    let opening_outcome = apply(&pool, &actor, opening_request.clone()).await.unwrap();
    assert_eq!(opening_outcome.modules.len(), 2);
    assert!(opening_outcome
        .modules
        .iter()
        .all(|module| module.created_count > 0));
    let assessment_facts_sql = r#"SELECT jsonb_build_object(
        'plans',(SELECT jsonb_agg(to_jsonb(plan) ORDER BY plan.id) FROM course_assessment_plans plan WHERE academic_term_id=$1),
        'phases',(SELECT jsonb_agg(to_jsonb(phase) ORDER BY phase.id) FROM course_assessment_phases phase JOIN course_assessment_plans plan ON plan.id=phase.plan_id WHERE plan.academic_term_id=$1))"#;
    let prepared_assessments: serde_json::Value = sqlx::query_scalar(assessment_facts_sql)
        .bind(target_term_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    use school_academic_delivery::{models as delivery_models, services::groups};
    let target_groups: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id,row_version FROM learning_groups WHERE academic_term_id=$1 ORDER BY id",
    )
    .bind(target_term_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    for (group_id, row_version) in target_groups {
        groups::replace_teachers(
            &crate::adapters::assessment_current::ASSESSMENT_CURRENT,
            &pool,
            actor.user_id,
            group_id,
            delivery_models::ReplaceLearningGroupTeachersRequest {
                row_version,
                teachers: vec![delivery_models::TeacherAssignmentInput {
                    teacher_id: actor.user_id,
                    role: delivery_models::LearningTeacherRole::Primary,
                }],
            },
        )
        .await
        .unwrap();
    }
    let current_assessments: serde_json::Value = sqlx::query_scalar(assessment_facts_sql)
        .bind(target_term_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        current_assessments["phases"], prepared_assessments["phases"],
        "current teacher save preserves every prepared phase fact and identity"
    );
    let mut retained_assessments = current_assessments.clone();
    let before_plans = prepared_assessments["plans"].as_array().unwrap();
    let after_plans = retained_assessments["plans"].as_array_mut().unwrap();
    assert_eq!(after_plans.len(), before_plans.len());
    for after in after_plans {
        let before = before_plans
            .iter()
            .find(|plan| plan["id"] == after["id"])
            .unwrap();
        if before["assessment_coordinator_id"].is_null() {
            assert_eq!(
                after["assessment_coordinator_id"],
                serde_json::json!(actor.user_id)
            );
            assert_eq!(
                after["row_version"].as_i64().unwrap(),
                before["row_version"].as_i64().unwrap() + 1
            );
            let before_updated: chrono::DateTime<chrono::Utc> =
                serde_json::from_value(before["updated_at"].clone()).unwrap();
            let after_updated: chrono::DateTime<chrono::Utc> =
                serde_json::from_value(after["updated_at"].clone()).unwrap();
            assert!(after_updated >= before_updated);
            // Main146 initializes only a missing owner; every other prepared fact stays exact.
            for field in ["assessment_coordinator_id", "row_version", "updated_at"] {
                after[field] = before[field].clone();
            }
        }
        assert_eq!(
            after, before,
            "current teacher save preserves all other plan facts, including existing owners"
        );
    }
    assert_eq!(retained_assessments, prepared_assessments);
    let opening_replay = apply(&pool, &actor, opening_request).await.unwrap();
    assert_eq!(
        serde_json::to_value(&opening_replay).unwrap(),
        serde_json::to_value(&opening_outcome).unwrap()
    );
    let modules = TermPreparationModule::ALL
        .into_iter()
        .filter(|module| {
            !matches!(
                module,
                TermPreparationModule::Delivery | TermPreparationModule::Assessments
            )
        })
        .collect::<Vec<_>>();
    let mut tx = pool.begin().await.unwrap();
    let delivery_preview = offerings::preview_term_preparation(&mut tx, target_term_id)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let mut entity_mappings = Vec::new();
    for requirement in &initial_workspace.mapping_requirements {
        let target_id = if requirement.kind == TermPreparationMappingKind::LearningGroup {
            let source_offering_id: Uuid =
                sqlx::query_scalar("SELECT learning_offering_id FROM learning_groups WHERE id=$1")
                    .bind(requirement.source_id)
                    .fetch_one(&pool)
                    .await
                    .unwrap();
            let target_offering_id = initial_workspace
                .mapping_requirements
                .iter()
                .find(|candidate| {
                    candidate.kind == TermPreparationMappingKind::LearningOffering
                        && candidate.source_id == source_offering_id
                })
                .and_then(|candidate| candidate.selected_target_id)
                .unwrap();
            let proposal = delivery_preview
                .proposals
                .iter()
                .find(|proposal| {
                    proposal.existing_offering_id.unwrap_or_else(|| {
                        offerings::prepared_offering_id(
                            target_term_id,
                            proposal.resource_kind,
                            proposal.catalog_version_id,
                        )
                    }) == target_offering_id
                })
                .unwrap();
            offerings::prepared_group_id(target_offering_id, &proposal.default_groups[0].group_key)
        } else {
            requirement
                .selected_target_id
                .or_else(|| requirement.target_options.first().map(|option| option.id))
                .unwrap()
        };
        entity_mappings.push(TermPreparationEntityMapping {
            kind: requirement.kind,
            source_id: requirement.source_id,
            target_id,
        });
    }
    let mappings = TermPreparationMappings {
        entities: entity_mappings,
        dates: date_mappings.clone(),
    };
    let workspace = preview(
        &pool,
        &actor,
        PreviewTermPreparationInput {
            source_term_id,
            target_term_id,
            modules: modules.clone(),
            mappings: mappings.clone(),
        },
    )
    .await
    .unwrap();
    assert!(workspace.can_apply, "{:?}", workspace.findings);
    assert!(workspace
        .mapping_requirements
        .iter()
        .all(|requirement| requirement.selected_target_id.is_some()));
    assert!(workspace
        .date_requirements
        .iter()
        .all(|requirement| requirement.selected_target_date.is_some()));
    let request = ApplyTermPreparationInput {
        request_id: Uuid::new_v4(),
        source_checksum: workspace.source_checksum.clone(),
        source_term_id,
        target_term_id,
        modules,
        mappings,
    };
    let outcome = apply(&pool, &actor, request.clone()).await.unwrap();
    let replay = apply(&pool, &actor, request.clone()).await.unwrap();
    assert_eq!(replay.run_id, outcome.run_id);
    assert_eq!(outcome.modules.len(), TermPreparationModule::ALL.len() - 2);
    assert_ne!(outcome.run_id, opening_outcome.run_id);
    assert!(outcome
        .modules
        .iter()
        .all(|module| module.created_count > 0));
    let reviewed_dates = date_mappings
        .iter()
        .map(|mapping| (mapping.source_date, mapping.target_date))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        workspace
            .date_requirements
            .iter()
            .map(|requirement| (
                requirement.source_date,
                requirement.selected_target_date.unwrap()
            ))
            .collect::<std::collections::BTreeMap<_, _>>(),
        reviewed_dates
    );
    let exam_dates:Vec<chrono::NaiveDate> = sqlx::query_scalar("SELECT DISTINCT exam_date FROM academic_exam_days WHERE academic_term_id=$1 ORDER BY exam_date").bind(target_term_id).fetch_all(&pool).await.unwrap();
    assert_eq!(
        exam_dates,
        vec![offering_date + chrono::Duration::days(137)]
    );
    let cycles: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM supervision_cycles WHERE academic_term_id=$1 ORDER BY id",
    )
    .bind(target_term_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(cycles, vec!["draft".to_string()]);
    assert!(workspace.date_requirements.iter().all(|requirement| {
        !requirement
            .required_by
            .contains(&TermPreparationModule::Supervision)
    }));
    let source_after: serde_json::Value = sqlx::query_scalar(source_facts_sql)
        .bind(source_term_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        source_after, source_before,
        "preparation retains exact source graph and actual dated facts"
    );

    let different_actor = ActorContext {
        user_id: sqlx::query_scalar("SELECT id FROM users WHERE id<>$1 ORDER BY id LIMIT 1")
            .bind(actor.user_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        permissions: actor.permissions.clone(),
    };
    let different_actor_error = apply(&pool, &different_actor, request).await.unwrap_err();
    assert!(matches!(
        different_actor_error,
        school_errors::AppError::Conflict(ref message) if message.contains("requestId")
    ));

    let target_drafts: (i64, i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT
               (SELECT count(*) FROM course_assessment_plans WHERE academic_term_id=$1),
               (SELECT count(*) FROM academic_timetables WHERE academic_term_id=$1),
               (SELECT count(*) FROM academic_exam_rounds WHERE academic_term_id=$1),
               (SELECT count(*) FROM supervision_cycles WHERE academic_term_id=$1 AND status='draft'),
               (SELECT count(*) FROM academic_term_preparation_runs WHERE target_academic_term_id=$1)"#,
    )
    .bind(target_term_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(target_drafts.4, 2);
    assert!(target_drafts.0 > 0);
    assert!(target_drafts.1 > 0);
    assert!(target_drafts.2 > 0);
    assert!(target_drafts.3 > 0);
    let forbidden_copies: (i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT
               (SELECT count(*) FROM learning_group_students student
                JOIN learning_groups learning_group ON learning_group.id=student.learning_group_id
                WHERE learning_group.academic_term_id=$1),
               (SELECT count(*) FROM learning_group_student_scores score
                WHERE score.academic_term_id=$1),
               (SELECT count(*) FROM academic_exam_day_invigilators invigilator
                JOIN academic_exam_days day ON day.id=invigilator.exam_day_id
                WHERE day.academic_term_id=$1),
               (SELECT count(*) FROM supervision_observations WHERE academic_term_id=$1)"#,
    )
    .bind(target_term_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(forbidden_copies, (0, 0, 0, 0));
}

#[tokio::test]
async fn preparation_rejects_stale_preview_and_rolls_every_draft_back_when_audit_fails() {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_atomic").await;
    let preview_input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Delivery],
        mappings: preparation_mappings(),
    };
    let stale_workspace = preview(&pool, &actor, preview_input.clone()).await.unwrap();
    sqlx::query("UPDATE academic_terms SET row_version=row_version+1 WHERE id=$1")
        .bind(target_term_id)
        .execute(&pool)
        .await
        .unwrap();
    let stale = apply(
        &pool,
        &actor,
        ApplyTermPreparationInput {
            request_id: Uuid::new_v4(),
            source_checksum: stale_workspace.source_checksum,
            source_term_id,
            target_term_id,
            modules: preview_input.modules.clone(),
            mappings: preview_input.mappings.clone(),
        },
    )
    .await;
    assert!(matches!(stale, Err(school_errors::AppError::Conflict(_))));

    let workspace = preview(&pool, &actor, preview_input.clone()).await.unwrap();
    sqlx::raw_sql(
        r#"CREATE FUNCTION fail_term_preparation_audit() RETURNS trigger AS $$
           BEGIN
               IF NEW.event_code='academic_term.prepared' THEN
                   RAISE EXCEPTION 'TERM_PREPARATION_AUDIT_FAILURE';
               END IF;
               RETURN NEW;
           END;
           $$ LANGUAGE plpgsql;
           CREATE TRIGGER fail_term_preparation_audit
           BEFORE INSERT ON academic_audit_events
           FOR EACH ROW EXECUTE FUNCTION fail_term_preparation_audit();"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let failed = apply(
        &pool,
        &actor,
        ApplyTermPreparationInput {
            request_id: Uuid::new_v4(),
            source_checksum: workspace.source_checksum,
            source_term_id,
            target_term_id,
            modules: preview_input.modules,
            mappings: preview_input.mappings,
        },
    )
    .await;
    assert!(failed.is_err());
    let target_writes: (i64, i64, i64) = sqlx::query_as(
        r#"SELECT
               (SELECT count(*) FROM learning_offerings WHERE academic_term_id=$1),
               (SELECT count(*) FROM learning_groups WHERE academic_term_id=$1),
               (SELECT count(*) FROM academic_term_preparation_runs WHERE target_academic_term_id=$1)"#,
    )
    .bind(target_term_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(target_writes, (0, 0, 0));
}

#[tokio::test]
async fn preparation_checksum_changes_when_selected_module_content_changes() {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_content_checksum").await;
    let input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Assessments],
        mappings: preparation_mappings(),
    };
    let before = preview(&pool, &actor, input.clone()).await.unwrap();
    sqlx::query(
        r#"UPDATE course_assessment_phases
           SET max_score=max_score+0.01
           WHERE id=(
               SELECT phase.id
               FROM course_assessment_phases phase
               JOIN course_assessment_plans plan ON plan.id=phase.plan_id
               WHERE plan.academic_term_id=$1
               ORDER BY phase.id
               LIMIT 1
           )"#,
    )
    .bind(source_term_id)
    .execute(&pool)
    .await
    .unwrap();
    let after = preview(&pool, &actor, input).await.unwrap();
    assert_ne!(before.source_checksum, after.source_checksum);
}

#[tokio::test]
async fn preparation_preview_requires_school_manage_permission() {
    let (pool, mut actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_permission").await;
    actor.permissions.clear();
    let denied = preview(
        &pool,
        &actor,
        PreviewTermPreparationInput {
            source_term_id,
            target_term_id,
            modules: vec![TermPreparationModule::Delivery],
            mappings: preparation_mappings(),
        },
    )
    .await;
    assert!(matches!(denied, Err(school_errors::AppError::Forbidden(_))));
}

#[tokio::test]
async fn delivery_preparation_preview_preserves_managed_one_connection_read_only_snapshot() {
    use school_database::DbSession;
    use school_tenancy::{PoolManager, PoolManagerConfig, TenantPool};
    use std::time::Duration;

    let (fixture, _, _, target_term_id) =
        delivery_preparation_fixture("term_preparation_managed_read_only").await;
    // Managed pools enforce the current verified schema, unlike historical cutover fixtures.
    school_test_db::run_test_migrations(&fixture).await;
    let schema: String = sqlx::query_scalar("SELECT current_schema()::text")
        .fetch_one(&fixture)
        .await
        .unwrap();
    let mut url = reqwest::Url::parse(&std::env::var("TEST_DATABASE_URL").unwrap()).unwrap();
    url.query_pairs_mut()
        .append_pair("options", &format!("-csearch_path={schema},public"));
    fixture.close().await;
    let manager = PoolManager::with_config(
        PoolManagerConfig::for_tests(1, 1, 1),
        school_test_db::verify_tenant_schema,
    );
    let pool = manager
        .get_pool(url.as_str(), "preparation-read-only")
        .await
        .unwrap();
    assert!(TenantPool::retain_for_pool(&pool).unwrap().is_some());

    let mut tx = TenantPool::begin_observed(&pool, "test.preparation_read_only")
        .await
        .unwrap();
    DbSession::new(&mut tx)
        .query(
            "test.preparation_snapshot",
            "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY",
        )
        .execute()
        .await
        .unwrap();
    let preview = tokio::time::timeout(
        Duration::from_secs(5),
        offerings::preview_term_preparation(&mut tx, target_term_id),
    )
    .await
    .expect("preview must reuse the transaction's only connection")
    .unwrap();
    assert_eq!(preview.academic_term_id, target_term_id);
    assert!(!preview.proposals.is_empty());
    let state: (String, String, i32) = DbSession::new(&mut tx)
        .query_as("test.preparation_snapshot_usable", "SELECT current_setting('transaction_read_only'),current_setting('transaction_isolation'),1::integer")
        .fetch_one().await.unwrap();
    assert_eq!(state, ("on".into(), "repeatable read".into(), 1));
    tx.rollback().await.unwrap();

    let mut connection = tokio::time::timeout(
        Duration::from_secs(2),
        TenantPool::observed_checkout_pool(&pool, "test.preparation_after_rollback"),
    )
    .await
    .expect("rollback must release the only connection")
    .unwrap();
    let available: i32 = DbSession::new(&mut connection)
        .scalar("test.preparation_resource_available", "SELECT 1::integer")
        .fetch_one()
        .await
        .unwrap();
    assert_eq!(available, 1);
    drop(connection);
    pool.close().await;
}

#[tokio::test]
async fn preparation_database_failures_preserve_cause_and_release_managed_connection() {
    use school_database::DbSession;
    use school_tenancy::{PoolManager, PoolManagerConfig, TenantPool};
    use std::time::Duration;

    let (fixture, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_database_failure").await;
    // Managed pools enforce the current verified schema, unlike historical cutover fixtures.
    school_test_db::run_test_migrations(&fixture).await;
    let schema: String = sqlx::query_scalar("SELECT current_schema()::text")
        .fetch_one(&fixture)
        .await
        .unwrap();
    let mut url = reqwest::Url::parse(&std::env::var("TEST_DATABASE_URL").unwrap()).unwrap();
    url.query_pairs_mut()
        .append_pair("options", &format!("-csearch_path={schema},public"));
    fixture.close().await;
    let manager = PoolManager::with_config(
        PoolManagerConfig::for_tests(1, 1, 1),
        school_test_db::verify_tenant_schema,
    );
    let pool = manager
        .get_pool(url.as_str(), "preparation-database-failure")
        .await
        .unwrap();
    assert!(TenantPool::retain_for_pool(&pool).unwrap().is_some());

    // Verify the managed pool first, then fault only this disposable schema.
    let mut fault = TenantPool::observed_checkout_pool(&pool, "test.preparation_inject_fault")
        .await
        .unwrap();
    DbSession::new(&mut fault)
        .query(
            "test.preparation_missing_view",
            "ALTER VIEW published_study_programs RENAME TO preparation_fault_study_programs",
        )
        .execute()
        .await
        .unwrap();
    drop(fault);

    // Delivery uses the finding catch; Assessments uses the optional Delivery fallback.
    for module in [
        TermPreparationModule::Delivery,
        TermPreparationModule::Assessments,
    ] {
        let error = tokio::time::timeout(
            Duration::from_secs(5),
            preview(
                &pool,
                &actor,
                PreviewTermPreparationInput {
                    source_term_id,
                    target_term_id,
                    modules: vec![module],
                    mappings: preparation_mappings(),
                },
            ),
        )
        .await
        .expect("database failure must release its transaction")
        .unwrap_err();
        let school_errors::AppError::DbError(sqlx::Error::Database(error)) = error else {
            panic!("preview must preserve the original typed database error");
        };
        assert_eq!(error.code().as_deref(), Some("42P01"));

        let mut connection = tokio::time::timeout(
            Duration::from_secs(2),
            TenantPool::observed_checkout_pool(&pool, "test.preparation_after_error"),
        )
        .await
        .expect("failed preview must release the only connection")
        .unwrap();
        let available: i32 = DbSession::new(&mut connection)
            .scalar(
                "test.preparation_failure_resource_available",
                "SELECT 1::integer",
            )
            .fetch_one()
            .await
            .unwrap();
        assert_eq!(available, 1);
        drop(connection);
    }
    pool.close().await;
}

// These accepted requests predate explicit offering dates and current Delivery.
// Keep their immutable145→155 migration contract at its actual schema boundary;
// current replay is exercised by selected_module_preparation and the current
// generated-group identity/receipt regression, without invoking new SQL at155.
#[tokio::test]
async fn legacy_offering_receipts_preserve_unbound_identity_at_historical155() {
    use school_test_db::academic_context_receipt_fixture::{
        legacy_offering_receipt_facts, retime_legacy_created_offerings,
        seed_legacy_curriculum_receipt, seed_legacy_preparation_receipt,
    };
    for preparation in [false, true] {
        for created in [1, 2] {
            let pool = core::services_tests::prepare_core_fixture_through(
                &format!("legacy_date_replay_{preparation}_{created}"),
                145,
            )
            .await;
            let (nonce, target, checksum, original) = if preparation {
                let (nonce, _, _, checksum) = seed_legacy_preparation_receipt(&pool, created).await;
                let (target,original):(Uuid,serde_json::Value)=sqlx::query_as("SELECT target_academic_term_id,to_jsonb(r)-'offering_starts_on' FROM academic_term_preparation_runs r WHERE request_id=$1").bind(nonce).fetch_one(&pool).await.unwrap();
                (nonce, target, checksum, original)
            } else {
                let receipt = seed_legacy_curriculum_receipt(&pool, created).await;
                let original:serde_json::Value=sqlx::query_scalar("SELECT to_jsonb(r)-'starts_on' FROM learning_delivery_apply_runs r WHERE idempotency_key=$1").bind(receipt.request_id).fetch_one(&pool).await.unwrap();
                (
                    receipt.request_id,
                    receipt.target_term_id,
                    receipt.request_hash,
                    original,
                )
            };
            let dates = retime_legacy_created_offerings(&pool, nonce, preparation).await;
            assert_eq!(dates.len(), created);
            school_test_db::cutover_test_support::apply_migrations_through(&pool, 155)
                .await
                .unwrap();
            let (stored_date, stored_checksum, mut retained): (
                Option<chrono::NaiveDate>,
                String,
                serde_json::Value,
            ) = if preparation {
                sqlx::query_as("SELECT offering_starts_on,request_checksum,to_jsonb(r)-'offering_starts_on' FROM academic_term_preparation_runs r WHERE request_id=$1").bind(nonce).fetch_one(&pool).await.unwrap()
            } else {
                sqlx::query_as("SELECT starts_on,request_hash::text,to_jsonb(r)-'starts_on' FROM learning_delivery_apply_runs r WHERE idempotency_key=$1").bind(nonce).fetch_one(&pool).await.unwrap()
            };
            assert_eq!(stored_date, None);
            assert_eq!(stored_checksum.trim_end(), checksum);
            let mut original = original;
            if preparation {
                for value in [&mut original, &mut retained] {
                    value["mappings"]
                        .as_object_mut()
                        .unwrap()
                        .remove("offeringStartsOn");
                }
            }
            assert_eq!(
                retained, original,
                "original accepted intent/output remains exact"
            );
            for (id, date) in dates {
                assert_eq!(
                    sqlx::query_scalar::<_, chrono::NaiveDate>(
                        "SELECT starts_on FROM learning_offerings WHERE id=$1"
                    )
                    .bind(id)
                    .fetch_one(&pool)
                    .await
                    .unwrap(),
                    date
                );
            }
            let facts = legacy_offering_receipt_facts(&pool, target).await;
            for _ in 0..2 {
                school_test_db::cutover_test_support::apply_migrations_through(&pool, 155)
                    .await
                    .unwrap();
                assert_eq!(legacy_offering_receipt_facts(&pool, target).await, facts);
            }
            assert_eq!(
                sqlx::query_scalar::<_, i64>("SELECT max(version) FROM _sqlx_migrations")
                    .fetch_one(&pool)
                    .await
                    .unwrap(),
                155
            );
        }
    }
}

#[tokio::test]
async fn preparation_teacher_options_use_canonical_current_names_and_only_active_staff() {
    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_prep_staff_names").await;
    let teacher:Uuid=sqlx::query_scalar("SELECT teacher_id FROM learning_group_teachers WHERE academic_term_id=$1 ORDER BY id LIMIT 1").bind(source_term_id).fetch_one(&pool).await.unwrap();
    sqlx::query(
        "UPDATE course_assessment_plans SET assessment_coordinator_id=$2 WHERE academic_term_id=$1",
    )
    .bind(source_term_id)
    .bind(teacher)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE users SET title='',first_name='',last_name='',title_en='Dr.',first_name_en='Ada',last_name_en='Rivers' WHERE id=$1").bind(teacher).execute(&pool).await.unwrap();
    let mut nonstaff = Vec::new();
    for kind in ["student", "parent"] {
        nonstaff.push(sqlx::query_scalar::<_,Uuid>("INSERT INTO users(username,password_hash,first_name,last_name,user_type,status) VALUES('prep-nonstaff-'||uuidv7()::text,'not-login','Nonstaff','Target',$1,'active') RETURNING id").bind(kind).fetch_one(&pool).await.unwrap());
    }
    let input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Assessments],
        mappings: preparation_mappings(),
    };
    let first = preview(&pool, &actor, input.clone()).await.unwrap();
    let requirement = first
        .mapping_requirements
        .iter()
        .find(|r| r.kind == TermPreparationMappingKind::Teacher && r.source_id == teacher)
        .unwrap();
    assert_eq!(requirement.source_label, "Dr. Ada Rivers");
    assert!(requirement
        .target_options
        .iter()
        .any(|option| option.id == teacher && option.label == "Dr. Ada Rivers"));
    assert!(requirement
        .target_options
        .iter()
        .all(|option| !nonstaff.contains(&option.id)));
    let mut invalid = input.clone();
    invalid
        .mappings
        .entities
        .push(TermPreparationEntityMapping {
            kind: TermPreparationMappingKind::Teacher,
            source_id: teacher,
            target_id: nonstaff[0],
        });
    let denied = preview(&pool, &actor, invalid).await.unwrap();
    assert!(denied
        .findings
        .iter()
        .any(|f| f.code == format!("mapping.teacher.{teacher}.invalid")));
    sqlx::query("UPDATE users SET last_name_en='Changed' WHERE id=$1")
        .bind(teacher)
        .execute(&pool)
        .await
        .unwrap();
    let renamed = preview(&pool, &actor, input.clone()).await.unwrap();
    assert_ne!(first.source_checksum, renamed.source_checksum);
    assert_eq!(
        renamed
            .mapping_requirements
            .iter()
            .find(|r| r.kind == TermPreparationMappingKind::Teacher && r.source_id == teacher)
            .unwrap()
            .source_label,
        "Dr. Ada Changed"
    );
    sqlx::query("UPDATE users SET status='inactive' WHERE id=$1")
        .bind(teacher)
        .execute(&pool)
        .await
        .unwrap();
    let inactive = preview(&pool, &actor, input).await.unwrap();
    let retained = inactive
        .mapping_requirements
        .iter()
        .find(|r| r.kind == TermPreparationMappingKind::Teacher && r.source_id == teacher)
        .unwrap();
    assert_eq!(
        retained.source_label, "Dr. Ada Changed",
        "saved source identity remains visible"
    );
    assert_eq!(retained.suggested_target_id, None);
    assert!(retained
        .target_options
        .iter()
        .all(|option| option.id != teacher));
}

#[tokio::test]
async fn supervision_preparation_copies_draft_rubric_and_rebinds_a_booking_committed_while_waiting()
{
    use school_academic_core::services::lifecycle_guard::{
        lock_transition_shared, TRANSITION_KEY, TRANSITION_NAMESPACE,
    };
    use school_supervision::{
        models::{
            CreateSupervisionTemplateItemRequest, CreateSupervisionTemplateRequest,
            CreateSupervisionTemplateSectionRequest, SupervisionTemplateItemType,
            UpdateSupervisionTemplateRequest,
        },
        services as supervision,
    };

    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_manual_supervision").await;
    let source_cycle: Uuid = sqlx::query_scalar(
        "SELECT id FROM supervision_cycles WHERE academic_term_id=$1 ORDER BY id LIMIT 1",
    )
    .bind(source_term_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let rubric_sections = |label: &str| {
        vec![CreateSupervisionTemplateSectionRequest {
            title: "Teaching".into(),
            description: None,
            sort_order: 1,
            items: vec![CreateSupervisionTemplateItemRequest {
                label: label.into(),
                description: None,
                item_type: SupervisionTemplateItemType::Rating,
                required: true,
                sort_order: 1,
            }],
        }]
    };
    let catalog = supervision::create_template(
        &pool,
        CreateSupervisionTemplateRequest {
            title: "Catalog rubric".into(),
            description: None,
            status: None,
            rating_min: 1,
            rating_max: 5,
            sections: rubric_sections("Catalog topic"),
            steps: vec![],
        },
        actor.user_id,
    )
    .await
    .unwrap();
    sqlx::query("UPDATE academic_terms SET status='planning' WHERE id=$1")
        .bind(source_term_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE supervision_cycles SET template_id=$2 WHERE id=$1")
        .bind(source_cycle)
        .bind(catalog.id)
        .execute(&pool)
        .await
        .unwrap();
    let source_rubric = supervision::update_template_for_term(
        &pool,
        catalog.id,
        Some(source_term_id),
        UpdateSupervisionTemplateRequest {
            rating_max: Some(9),
            sections: Some(rubric_sections("Source term topic")),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(source_term_id)
        .execute(&pool)
        .await
        .unwrap();
    let mapped_staff: Uuid = sqlx::query_scalar(
        "SELECT id FROM users WHERE user_type='staff' AND status='active' ORDER BY id LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO supervision_cycle_targets(cycle_id,target_type,target_id,required_observations,priority) VALUES($1,'staff',$2,3,7)")
        .bind(source_cycle).bind(mapped_staff).execute(&pool).await.unwrap();
    let input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Supervision],
        mappings: TermPreparationMappings {
            entities: vec![TermPreparationEntityMapping {
                kind: TermPreparationMappingKind::Teacher,
                source_id: mapped_staff,
                target_id: mapped_staff,
            }],
            dates: vec![],
        },
    };
    sqlx::query("UPDATE supervision_cycles SET observation_start_date='2026-01-01',observation_end_date='2026-12-31' WHERE id=$1")
        .bind(source_cycle).execute(&pool).await.unwrap();
    let source_before: serde_json::Value = sqlx::query_scalar("SELECT jsonb_agg(to_jsonb(cycle) ORDER BY id) FROM supervision_cycles cycle WHERE academic_term_id=$1")
        .bind(source_term_id).fetch_one(&pool).await.unwrap();
    let workspace = preview(&pool, &actor, input.clone()).await.unwrap();
    assert!(workspace.can_apply, "{:?}", workspace.findings);
    assert!(workspace.date_requirements.is_empty());

    let schema: String = sqlx::query_scalar("SELECT current_schema()::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    let application_name = format!("supervision-preparation-{}", Uuid::new_v4().simple());
    let apply_options = pool
        .connect_options()
        .as_ref()
        .clone()
        .application_name(&application_name)
        .options([("search_path", format!("{schema},public"))]);
    let apply_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(apply_options)
        .await
        .unwrap();
    let apply_schema: String = sqlx::query_scalar("SELECT current_schema()::text")
        .fetch_one(&apply_pool)
        .await
        .unwrap();
    assert_eq!(apply_schema, schema);

    let mut booking = pool.begin().await.unwrap();
    lock_transition_shared(&mut booking).await.unwrap();
    let preparation = tokio::spawn({
        let actor = actor.clone();
        let request = ApplyTermPreparationInput {
            request_id: Uuid::new_v4(),
            source_checksum: workspace.source_checksum,
            source_term_id,
            target_term_id,
            modules: input.modules,
            mappings: input.mappings,
        };
        async move { apply(&apply_pool, &actor, request).await }
    });
    // Insert only after preparation waits on the booking transaction. A
    // serializable snapshot taken before the lock grant would miss this row.
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (
                    SELECT 1 FROM pg_locks locks JOIN pg_stat_activity activity ON activity.pid=locks.pid
                    WHERE locks.locktype='advisory' AND locks.mode='ExclusiveLock' AND NOT locks.granted
                      AND locks.database=(SELECT oid FROM pg_database WHERE datname=current_database())
                      AND locks.objsubid=2 AND locks.classid=$1::int::oid AND locks.objid=$2::int::oid
                      AND activity.application_name=$3
                )",
            )
            .bind(TRANSITION_NAMESPACE)
            .bind(TRANSITION_KEY)
            .bind(&application_name)
            .fetch_one(&mut *booking)
            .await
            .unwrap();
            if waiting {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("term preparation should wait on the shared transition lock");
    let (booking_id, period_id): (Uuid, Uuid) = sqlx::query_as(
        r#"
        WITH year_cycle AS (
            INSERT INTO supervision_cycles(academic_year_id,title,template_id,status)
            SELECT academic_year_id,'Year cycle',$2,'open' FROM academic_terms WHERE id=$1
            RETURNING id,academic_year_id
        ), observation AS (
            INSERT INTO supervision_observations
                (cycle_id,academic_year_id,academic_term_id,observed_user_id,template_id)
            SELECT id,academic_year_id,$1,$3,$2 FROM year_cycle
            RETURNING id,academic_year_id
        ), period AS (
            INSERT INTO supervision_observation_periods
                (observation_id,position,academic_year_id,academic_term_id,observed_at,manual_period_label,lesson_snapshot)
            SELECT id,1,academic_year_id,$1,'2026-12-14T03:00:00Z','Saved booking period','{}'
            FROM observation RETURNING observation_id,id
        )
        SELECT observation_id,id FROM period
        "#,
    )
    .bind(target_term_id)
    .bind(catalog.id)
    .bind(mapped_staff)
    .fetch_one(&mut *booking)
    .await
    .unwrap();
    booking.commit().await.unwrap();
    let outcome = tokio::time::timeout(std::time::Duration::from_secs(15), preparation)
        .await
        .expect("term preparation should continue after the booking commits")
        .unwrap()
        .unwrap();
    assert_eq!(outcome.modules[0].created_count, 1);
    let target_cycle = outcome.modules[0].target_ids[0];
    assert_ne!(target_cycle, source_cycle);
    let copied: (String, Uuid, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT status,template_id,created_by,academic_term_id FROM supervision_cycles WHERE id=$1",
    )
    .bind(target_cycle)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(copied.0, "draft");
    assert_eq!(copied.1, catalog.id);
    assert_eq!(copied.2, Some(actor.user_id));
    assert_eq!(copied.3, target_term_id);
    let target_rubric_id = supervision::get_cycle(&pool, target_cycle)
        .await
        .unwrap()
        .template_id;
    assert_ne!(target_rubric_id, source_rubric.id);
    assert_ne!(target_rubric_id, catalog.id);
    let rebound = supervision::get_observation(&pool, booking_id)
        .await
        .unwrap();
    assert_eq!(rebound.template_id, target_rubric_id);
    assert_eq!(rebound.periods[0].id, period_id);
    let target_rubric = supervision::get_template(&pool, target_rubric_id)
        .await
        .unwrap();
    assert_eq!(target_rubric.rating_max, 9);
    assert_eq!(
        target_rubric.sections[0].items[0].label,
        "Source term topic"
    );
    assert_ne!(
        target_rubric.sections[0].items[0].id,
        source_rubric.sections[0].items[0].id
    );
    let updated_target_rubric = supervision::update_template_for_term(
        &pool,
        target_rubric.id,
        Some(target_term_id),
        UpdateSupervisionTemplateRequest {
            sections: Some(rubric_sections("Target term topic")),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        updated_target_rubric.sections[0].items[0].label,
        "Target term topic"
    );
    let preserved_source = supervision::get_template(&pool, source_rubric.id)
        .await
        .unwrap();
    assert_eq!(
        preserved_source.sections[0].items[0].label,
        "Source term topic"
    );
    let copied_dates: (Option<chrono::NaiveDate>, Option<chrono::NaiveDate>) = sqlx::query_as(
        "SELECT observation_start_date,observation_end_date FROM supervision_cycles WHERE id=$1",
    )
    .bind(target_cycle)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        copied_dates,
        (None, None),
        "preparation drafts must not guess observation dates from source cycles"
    );
    let target: (Uuid, i32, i32) = sqlx::query_as("SELECT target_id,required_observations,priority FROM supervision_cycle_targets WHERE cycle_id=$1 AND target_type='staff'")
        .bind(target_cycle).fetch_one(&pool).await.unwrap();
    assert_eq!(target, (mapped_staff, 3, 7));
    let observations: i64 =
        sqlx::query_scalar("SELECT count(*) FROM supervision_observations WHERE cycle_id=$1")
            .bind(target_cycle)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(observations, 0);
    let source_after: serde_json::Value = sqlx::query_scalar("SELECT jsonb_agg(to_jsonb(cycle) ORDER BY id) FROM supervision_cycles cycle WHERE academic_term_id=$1")
        .bind(source_term_id).fetch_one(&pool).await.unwrap();
    assert_eq!(source_after, source_before);
}

#[tokio::test]
async fn supervision_preparation_previews_grade_protection_and_preserves_target_rubric() {
    use school_supervision::{models::UpdateSupervisionTemplateRequest, services as supervision};

    let (pool, actor, source_term_id, target_term_id) =
        delivery_preparation_fixture("term_preparation_supervision_target_rubric").await;
    let root_template_id: Uuid = sqlx::query_scalar(
        "SELECT template_id FROM supervision_cycles WHERE academic_term_id=$1 ORDER BY id LIMIT 1",
    )
    .bind(source_term_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let graded_target: Uuid = sqlx::query_scalar(
        r#"
        WITH year_cycle AS (
            INSERT INTO supervision_cycles(academic_year_id,title,template_id,status)
            SELECT academic_year_id,'Year cycle',$2,'open' FROM academic_terms WHERE id=$1
            RETURNING id,academic_year_id
        )
        INSERT INTO supervision_observations
            (cycle_id,academic_year_id,academic_term_id,observed_user_id,template_id,status)
        SELECT id,academic_year_id,$1,$3,$2,'published' FROM year_cycle
        RETURNING id
        "#,
    )
    .bind(target_term_id)
    .bind(root_template_id)
    .bind(actor.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let input = PreviewTermPreparationInput {
        source_term_id,
        target_term_id,
        modules: vec![TermPreparationModule::Supervision],
        mappings: preparation_mappings(),
    };
    let blocked = preview(&pool, &actor, input.clone()).await.unwrap();
    assert!(!blocked.can_apply);
    assert!(blocked.findings.iter().any(|finding| {
        finding.code == "supervision.target_rubric_has_grading_evidence" && finding.count == 1
    }));
    sqlx::query("DELETE FROM supervision_observations WHERE id=$1")
        .bind(graded_target)
        .execute(&pool)
        .await
        .unwrap();
    let empty_target = preview(&pool, &actor, input.clone()).await.unwrap();
    assert!(empty_target.can_apply);

    let saved = supervision::update_template_for_term(
        &pool,
        root_template_id,
        Some(target_term_id),
        UpdateSupervisionTemplateRequest {
            title: Some("Target rubric".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let existing_target = preview(&pool, &actor, input.clone()).await.unwrap();
    assert!(existing_target.can_apply);
    assert_ne!(
        existing_target.source_checksum,
        empty_target.source_checksum
    );
    assert!(existing_target.findings.iter().any(|finding| {
        finding.code == "supervision.target_rubric_retained" && finding.count == 1
    }));
    supervision::update_template_for_term(
        &pool,
        saved.id,
        Some(target_term_id),
        UpdateSupervisionTemplateRequest {
            title: Some("Revised target rubric".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let apply_input = |source_checksum| ApplyTermPreparationInput {
        request_id: Uuid::new_v4(),
        source_checksum,
        source_term_id,
        target_term_id,
        modules: input.modules.clone(),
        mappings: input.mappings.clone(),
    };
    assert!(matches!(
        apply(&pool, &actor, apply_input(existing_target.source_checksum)).await,
        Err(school_errors::AppError::Conflict(_))
    ));
    let current = preview(&pool, &actor, input.clone()).await.unwrap();
    let applied = apply(&pool, &actor, apply_input(current.source_checksum))
        .await
        .unwrap();
    assert_eq!(applied.modules[0].created_count, 1);
    let cycle = supervision::get_cycle(&pool, applied.modules[0].target_ids[0])
        .await
        .unwrap();
    assert_eq!(cycle.template_id, saved.id);
    let target = supervision::get_template(&pool, saved.id).await.unwrap();
    assert_eq!(target.title, "Revised target rubric");
}
