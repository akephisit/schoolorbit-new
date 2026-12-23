use super::*;
use crate::test_permission_codes as codes;
#[path = "academic_retention_tests.rs"]
mod academic_retention_tests;
#[path = "publication_source_tests.rs"]
mod publication_source_tests;
use crate::integration_tests::academic::{
    core::services_tests::prepare_core_fixture_through,
    cutover_test_support::apply_migrations_through,
};
use school_attendance::{
    rules::FACE_MODEL,
    services::{faces, notifications, reports},
};
pub(super) const TEACHER: Uuid = Uuid::from_u128(0x50000000000000000000000000000002);
pub(super) const STUDENT: Uuid = Uuid::from_u128(0x50000000000000000000000000000001);
pub(super) const TERM: Uuid = Uuid::from_u128(0x11000000000000000000000000000251);
pub(super) struct Fixture {
    pub(super) pool: PgPool,
    actor: ActorContext,
    pub(super) students: Vec<AttendanceRosterStudent>,
    // Assigned-only lesson access follows the teacher's learning group (since the
    // current-board policy), not the session teacher list.
    pub(super) lesson_group: Option<(Uuid, Uuid)>,
}
pub(super) async fn fixture(name: &str) -> Fixture {
    // Ordinary service tests use current provider contracts. Historical migration
    // tests opt into their exact predecessor through fixture_at instead.
    let latest = sqlx::migrate!("./migrations")
        .iter()
        .map(|migration| migration.version)
        .max()
        .expect("the active migration timeline must not be empty");
    fixture_at(name, latest).await
}
async fn fixture_at(name: &str, version: i64) -> Fixture {
    let pool = prepare_core_fixture_through(name, version).await;
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_UPDATE_ASSIGNED.into(),
            codes::ATTENDANCE_READ_ASSIGNED.into(),
            codes::ATTENDANCE_VERIFY_ASSIGNED.into(),
        ],
    };
    let first:AttendanceRosterStudent=sqlx::query_as("SELECT student_id,id student_academic_year_id,1::integer class_number FROM student_academic_years WHERE student_id=$1 AND academic_year_id=(SELECT academic_year_id FROM academic_terms WHERE id=$2)").bind(STUDENT).bind(TERM).fetch_one(&pool).await.unwrap();
    let second = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status) VALUES($1,$2,$2,'fixture-not-a-login','คนที่สอง','ทดสอบ','student','active')").bind(second).bind(format!("{}@example.invalid",second.simple())).execute(&pool).await.unwrap();
    let year:Uuid=sqlx::query_scalar("INSERT INTO student_academic_years(id,student_id,academic_year_id,grade_level_id,study_program_id,status) SELECT gen_random_uuid(),$1,academic_year_id,grade_level_id,study_program_id,'active' FROM student_academic_years WHERE id=$2 RETURNING id").bind(second).bind(first.student_academic_year_id).fetch_one(&pool).await.unwrap();
    let students = vec![
        first,
        AttendanceRosterStudent {
            student_id: second,
            student_academic_year_id: year,
            class_number: Some(2),
        },
    ];
    let lesson_group = sqlx::query_as("SELECT g.id,g.learning_offering_id FROM learning_groups g JOIN learning_group_teachers t ON t.learning_group_id=g.id WHERE t.teacher_id=$1 AND g.academic_term_id=$2 ORDER BY g.id LIMIT 1")
        .bind(TEACHER).bind(TERM).fetch_optional(&pool).await.unwrap();
    Fixture {
        pool,
        actor,
        students,
        lesson_group,
    }
}
fn seed(f: &Fixture, kind: AttendanceKind, date: NaiveDate) -> AttendanceSeed {
    let lesson = f.lesson_group.filter(|_| kind == AttendanceKind::Lesson);
    AttendanceSeed {
        session: seed_session(
            TERM,
            date,
            kind,
            "fixture-room".into(),
            "เช็คชื่อทดสอบ".into(),
            vec![TEACHER],
            None,
            lesson.map(|(group, _)| group),
            lesson.map(|(_, offering)| offering),
            NaiveTime::MIN,
            NaiveTime::MIN,
        ),
        students: f.students.clone(),
    }
}
// Migration-boundary fixtures stop at an old schema, so they cannot call current session
// services (which read tables added later). Insert the session row the old schema had.
async fn historical_session(f: &Fixture, seed: AttendanceSeed) -> AttendanceSession {
    let s = &seed.session;
    sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,homeroom_id,learning_group_id,offering_id,special_round_id,start_time,end_time,count_override,roster) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)")
        .bind(s.id).bind(s.academic_term_id).bind(s.date).bind(s.kind).bind(&s.source_key).bind(&s.title).bind(&s.teacher_ids)
        .bind(s.homeroom_id).bind(s.learning_group_id).bind(s.offering_id).bind(s.special_round_id).bind(s.start_time).bind(s.end_time)
        .bind(s.count_override).bind(sqlx::types::Json(&seed.students)).execute(&f.pool).await.unwrap();
    seed.session
}
// Report/history fixtures represent already accepted sources whose old timetable
// need not exist today. New lesson materialization is exercised with real owner
// seeds in publication_source_tests, rather than fabricated "fixture-room" keys.
async fn accepted_historical_lesson(f: &Fixture, seed: AttendanceSeed) -> AttendanceSession {
    assert_eq!(seed.session.kind, AttendanceKind::Lesson);
    let s = &seed.session;
    sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,homeroom_id,learning_group_id,offering_id,special_round_id,start_time,end_time,count_override,roster) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)")
        .bind(s.id).bind(s.academic_term_id).bind(s.date).bind(s.kind).bind(&s.source_key).bind(&s.title).bind(&s.teacher_ids)
        .bind(s.homeroom_id).bind(s.learning_group_id).bind(s.offering_id).bind(s.special_round_id).bind(s.start_time).bind(s.end_time)
        .bind(s.count_override).bind(sqlx::types::Json(&seed.students)).execute(&f.pool).await.unwrap();
    sessions::get(&f.pool, s.id).await.unwrap()
}
fn save_payload(
    detail: &AttendanceDetail,
    student: Uuid,
    result: AttendanceResult,
) -> SaveAttendanceResults {
    SaveAttendanceResults {
        session: session_context(&detail.session),
        roster_token: detail.session.roster_token.clone(),
        row_version: detail.session.row_version,
        reason: if detail.session.saved_at.is_some() {
            "ปรับผลทดสอบ".into()
        } else {
            String::new()
        },
        students: vec![AttendanceResultInput {
            student_id: student,
            result,
        }],
    }
}
async fn legacy_present(f: &Fixture, session: &AttendanceSession) {
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result,origin,updated_by) VALUES($1,$2,$3,'present','teacher',$4)")
        .bind(session.id).bind(STUDENT).bind(f.students[0].student_academic_year_id).bind(TEACHER).execute(&f.pool).await.unwrap();
    sqlx::query("UPDATE attendance_sessions SET saved_at=now(),saved_by=$2,row_version=row_version+1 WHERE id=$1")
        .bind(session.id).bind(TEACHER).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO audit_logs(user_id,action,entity_type,entity_id,old_values,new_values,description) VALUES($1,'update','attendance',$2,'[]',$3,'historical fixture')")
        .bind(TEACHER).bind(session.id).bind(sqlx::types::Json(serde_json::json!([[STUDENT,"present","",1]]))).execute(&f.pool).await.unwrap();
}
async fn drain_score_changes(pool: &PgPool) {
    loop {
        let mut tx = pool.begin().await.unwrap();
        let changes =
            school_attendance::services::score_changes::pending_on_connection(&mut tx, 100)
                .await
                .unwrap();
        if changes.is_empty() {
            tx.commit().await.unwrap();
            break;
        }
        for change in changes {
            assert!(
                school_attendance::services::score_changes::acknowledge(&mut tx, &change)
                    .await
                    .unwrap()
            );
        }
        tx.commit().await.unwrap();
    }
}
async fn parents(f: &Fixture) {
    for number in 0..2 {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status) VALUES($1,$2,$2,'fixture-not-a-login','ผู้ปกครอง','ทดสอบ','parent','active')").bind(id).bind(format!("parent-{number}@example.invalid")).execute(&f.pool).await.unwrap();
        sqlx::query("INSERT INTO student_parents(student_user_id,parent_user_id,relationship) VALUES($1,$2,'parent')").bind(STUDENT).bind(id).execute(&f.pool).await.unwrap();
    }
}
#[tokio::test]
async fn attendance_note_migration_preserves_results_and_audits_without_note_text() {
    let f = fixture_at("attendance_note_preservation", 105).await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let saved_session = historical_session(&f, source).await;
    legacy_present(&f, &saved_session).await;
    sqlx::query("UPDATE attendance_records SET note='old person note' WHERE session_id=$1")
        .bind(saved_session.id)
        .execute(&f.pool)
        .await
        .unwrap();
    let old_audit = Uuid::new_v4();
    let missing_session = Uuid::new_v4();
    sqlx::query("INSERT INTO audit_logs(id,user_id,action,entity_type,entity_id,old_values,new_values,description) VALUES($1,$2,'update','attendance',$3,$4,$5,'correction reason')")
        .bind(old_audit).bind(TEACHER).bind(missing_session)
        .bind(sqlx::types::Json(serde_json::json!([[STUDENT,"absent","old note"]])))
        .bind(sqlx::types::Json(serde_json::json!([[STUDENT,"present","new note",12]])))
        .execute(&f.pool).await.unwrap();
    let unrelated = Uuid::new_v4();
    sqlx::query("INSERT INTO audit_logs(id,user_id,action,entity_type,old_values,new_values,description) VALUES($1,$2,'update','calendar',$3,$3,'unrelated')")
        .bind(unrelated).bind(TEACHER).bind(sqlx::types::Json(serde_json::json!({"note":"calendar note"})))
        .execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted,note) VALUES($1,$2,true,'calendar day note')")
        .bind(TERM).bind(date).execute(&f.pool).await.unwrap();
    let facts: sqlx::types::Json<serde_json::Value> = sqlx::query_scalar(
        "SELECT jsonb_agg(to_jsonb(r)-'note' ORDER BY r.student_id) FROM attendance_records r",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    let identity: sqlx::types::Json<serde_json::Value> = sqlx::query_scalar(
        "SELECT to_jsonb(a)-'old_values'-'new_values' FROM audit_logs a WHERE id=$1",
    )
    .bind(old_audit)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    let unrelated_before: sqlx::types::Json<serde_json::Value> =
        sqlx::query_scalar("SELECT to_jsonb(a) FROM audit_logs a WHERE id=$1")
            .bind(unrelated)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    apply_migrations_through(&f.pool, 106).await.unwrap();
    apply_migrations_through(&f.pool, 106).await.unwrap();
    let after: sqlx::types::Json<serde_json::Value> = sqlx::query_scalar(
        "SELECT jsonb_agg(to_jsonb(r) ORDER BY r.student_id) FROM attendance_records r",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(facts.0, after.0);
    let retained: sqlx::types::Json<serde_json::Value> = sqlx::query_scalar(
        "SELECT to_jsonb(a)-'old_values'-'new_values' FROM audit_logs a WHERE id=$1",
    )
    .bind(old_audit)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert_eq!(identity.0, retained.0);
    let (old, new): (
        sqlx::types::Json<serde_json::Value>,
        sqlx::types::Json<serde_json::Value>,
    ) = sqlx::query_as("SELECT old_values,new_values FROM audit_logs WHERE id=$1")
        .bind(old_audit)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(
        old.0,
        serde_json::json!([{"studentId":STUDENT,"result":"absent"}])
    );
    assert_eq!(
        new.0,
        serde_json::json!([{"studentId":STUDENT,"result":"present","rowVersion":12}])
    );
    let unrelated_after: sqlx::types::Json<serde_json::Value> =
        sqlx::query_scalar("SELECT to_jsonb(a) FROM audit_logs a WHERE id=$1")
            .bind(unrelated)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(unrelated_before.0, unrelated_after.0);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT note FROM attendance_days WHERE academic_term_id=$1 AND date=$2"
        )
        .bind(TERM)
        .bind(date)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        "calendar day note"
    );
    apply_migrations_through(&f.pool, 108).await.unwrap();
    // Historical preservation is verified above; current saves require the current dispatch schema.
    apply_migrations_through(&f.pool, school_migrations::latest_migration_version())
        .await
        .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, saved_session.id)
        .await
        .unwrap();
    assert_eq!(detail.session.id, saved_session.id);
    assert!(sqlx::query("SELECT note FROM attendance_records")
        .execute(&f.pool)
        .await
        .is_err());
    let mut correction = save_payload(&detail, STUDENT, AttendanceResult::Late);
    correction.reason = "verified correction".into();
    let corrected = sessions::save(&f.pool, &f.actor, detail.session.id, correction)
        .await
        .unwrap();
    assert_eq!(
        corrected
            .students
            .iter()
            .find(|r| r.student_id == STUDENT)
            .unwrap()
            .result,
        AttendanceResult::Late
    );
    let latest:sqlx::types::Json<serde_json::Value>=sqlx::query_scalar("SELECT new_values FROM audit_logs WHERE entity_type='attendance' AND entity_id=$1 AND action='update' ORDER BY created_at DESC,id DESC LIMIT 1")
        .bind(detail.session.id).fetch_one(&f.pool).await.unwrap();
    assert!(latest
        .0
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item.get("note").is_none() && item.get("rowVersion").is_some()));
}

#[tokio::test]
async fn attendance_note_migration_refuses_ambiguous_snapshots_and_can_retry() {
    let f = fixture_at("attendance_note_refusal", 105).await;
    let source = seed(
        &f,
        AttendanceKind::Arrival,
        NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
    );
    let s = historical_session(&f, source).await;
    legacy_present(&f, &s).await;
    sqlx::query(
        "UPDATE attendance_records SET note='must survive refused cleanup' WHERE session_id=$1",
    )
    .bind(s.id)
    .execute(&f.pool)
    .await
    .unwrap();
    let audit = Uuid::new_v4();
    sqlx::query("INSERT INTO audit_logs(id,user_id,action,entity_type,entity_id,old_values,new_values) VALUES($1,$2,'update','attendance',$3,'[]','[]')")
        .bind(audit).bind(TEACHER).bind(s.id).execute(&f.pool).await.unwrap();
    let cases = [
        serde_json::json!({"unexpected":"shape"}),
        serde_json::json!([[STUDENT, "present"]]),
        serde_json::json!([[STUDENT, "present", 42, 1]]),
        serde_json::json!([["invalid-id", "present", "note", 1]]),
        serde_json::json!([[STUDENT, "invalid-result", "note", 1]]),
        serde_json::json!([[STUDENT, "present", "note", 0]]),
        serde_json::json!([[STUDENT, "present", "note", 1, "extra"]]),
        serde_json::json!([{"studentId":STUDENT,"result":"present","rowVersion":1,"note":"unknown named shape"}]),
        serde_json::json!([{"studentId":STUDENT,"result":"present"}]),
    ];
    for bad in cases {
        sqlx::query("UPDATE audit_logs SET new_values=$2 WHERE id=$1")
            .bind(audit)
            .bind(sqlx::types::Json(&bad))
            .execute(&f.pool)
            .await
            .unwrap();
        let failure = apply_migrations_through(&f.pool, 106).await.unwrap_err();
        assert!(failure
            .to_string()
            .contains("ATTENDANCE_NOTE_AUDIT_UNMAPPABLE"));
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                "SELECT note FROM attendance_records WHERE session_id=$1 AND student_id=$2"
            )
            .bind(s.id)
            .bind(STUDENT)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
            "must survive refused cleanup"
        );
        let untouched: sqlx::types::Json<serde_json::Value> =
            sqlx::query_scalar("SELECT new_values FROM audit_logs WHERE id=$1")
                .bind(audit)
                .fetch_one(&f.pool)
                .await
                .unwrap();
        assert_eq!(untouched.0, bad);
    }
    sqlx::query("UPDATE audit_logs SET new_values=NULL WHERE id=$1")
        .bind(audit)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(apply_migrations_through(&f.pool, 106)
        .await
        .unwrap_err()
        .to_string()
        .contains("ATTENDANCE_NOTE_AUDIT_UNMAPPABLE"));
    sqlx::query("UPDATE audit_logs SET new_values='[]' WHERE id=$1")
        .bind(audit)
        .execute(&f.pool)
        .await
        .unwrap();
    apply_migrations_through(&f.pool, 106).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_records WHERE result='present'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit_logs WHERE id=$1")
            .bind(audit)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn attendance_note_migration_blocks_cleanup_when_audit_preservation_fails() {
    let f = fixture_at("attendance_note_reconcile", 105).await;
    let source = seed(
        &f,
        AttendanceKind::Arrival,
        NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
    );
    let s = historical_session(&f, source).await;
    legacy_present(&f, &s).await;
    sqlx::query(
        "UPDATE attendance_records SET note='retained until reconciliation' WHERE session_id=$1",
    )
    .bind(s.id)
    .execute(&f.pool)
    .await
    .unwrap();
    sqlx::raw_sql("CREATE FUNCTION corrupt_note_audit_fixture() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW.description='corrupted'; RETURN NEW; END $$; CREATE TRIGGER corrupt_note_audit_fixture BEFORE UPDATE ON audit_logs FOR EACH ROW EXECUTE FUNCTION corrupt_note_audit_fixture();")
        .execute(&f.pool).await.unwrap();
    let failure = apply_migrations_through(&f.pool, 106).await.unwrap_err();
    assert!(failure
        .to_string()
        .contains("ATTENDANCE_NOTE_PRESERVATION_FAILED"));
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT note FROM attendance_records WHERE session_id=$1")
            .bind(s.id)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "retained until reconciliation"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit_logs WHERE description='corrupted'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        0
    );
    sqlx::raw_sql("DROP TRIGGER corrupt_note_audit_fixture ON audit_logs; DROP FUNCTION corrupt_note_audit_fixture();").execute(&f.pool).await.unwrap();
    apply_migrations_through(&f.pool, 106).await.unwrap();
    assert!(sqlx::query("SELECT note FROM attendance_records")
        .execute(&f.pool)
        .await
        .is_err());
}

#[tokio::test]
async fn attendance_calendar_can_be_first_save_and_stale_settings_cannot_overwrite_it() {
    let f = fixture("attendance_first_calendar").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE academic_terms SET school_days='MON,TUE,WED,THU,FRI,SAT' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    let before = settings::get(&f.pool, TERM).await.unwrap();
    assert_eq!(before.row_version, 0);
    assert_eq!(before.configuration.weekdays, vec![1, 2, 3, 4, 5, 6]);
    let saved = settings::save_days(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceDays {
            row_version: 0,
            days: vec![AttendanceDay {
                date,
                counted: false,
                note: "วันหยุด".into(),
            }],
        },
    )
    .await
    .unwrap();
    assert_eq!(saved.row_version, 1);
    assert_eq!(saved.configuration.weekdays, vec![1, 2, 3, 4, 5, 6]);
    sqlx::query("UPDATE academic_terms SET school_days='MON' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(
        settings::get(&f.pool, TERM)
            .await
            .unwrap()
            .configuration
            .weekdays,
        vec![1, 2, 3, 4, 5, 6]
    );
    assert!(matches!(
        settings::get(&f.pool, Uuid::new_v4()).await,
        Err(school_errors::AppError::NotFound(_))
    ));
    assert_eq!(
        saved.configuration.late_after,
        before.configuration.late_after
    );
    assert!(
        !settings::is_counted(&f.pool, TERM, date, &saved.configuration)
            .await
            .unwrap()
    );
    assert!(settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            auto_finalize_from: None,
            row_version: 0,
            configuration: before.configuration,
        }
    )
    .await
    .is_err());
    assert_eq!(settings::get(&f.pool, TERM).await.unwrap().row_version, 1);
}
#[tokio::test]
async fn attendance_partial_save_preserves_unchecked_and_deduplicates_every_guardian() {
    let f = fixture("attendance_save_results").await;
    parents(&f).await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let s = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let d = sessions::detail(&f.pool, &f.actor, s.id).await.unwrap();
    assert!(d
        .students
        .iter()
        .all(|r| r.result == AttendanceResult::Unchecked));
    assert!(sessions::save(
        &f.pool,
        &f.actor,
        s.id,
        SaveAttendanceResults {
            session: session_context(&d.session),
            roster_token: d.session.roster_token.clone(),
            row_version: d.session.row_version,
            reason: String::new(),
            students: vec![]
        }
    )
    .await
    .is_err());
    let payload = save_payload(&d, STUDENT, AttendanceResult::Present);
    let saved = sessions::save(&f.pool, &f.actor, s.id, payload)
        .await
        .unwrap();
    assert_eq!(
        saved
            .students
            .iter()
            .filter(|r| r.result == AttendanceResult::Unchecked)
            .count(),
        1
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM attendance_notifications")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(count, 3);
    let payload = save_payload(&saved, STUDENT, AttendanceResult::Present);
    let saved = sessions::save(&f.pool, &f.actor, s.id, payload)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        3
    );
    let payload = save_payload(&saved, STUDENT, AttendanceResult::Late);
    sessions::save(&f.pool, &f.actor, s.id, payload)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        6
    );
    let unrelated = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: f.actor.permissions.clone(),
    };
    assert!(sessions::detail(&f.pool, &unrelated, s.id).await.is_err());
    assert!(
        reports::summaries(&f.pool, TERM, None, Some(unrelated.user_id))
            .await
            .unwrap()
            .summaries
            .is_empty()
    );
    for n in school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap()
    {
        school_notifications::dispatch::consume(
            &f.pool,
            &n,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
        school_notifications::dispatch::consume(
            &f.pool,
            &n,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM notifications WHERE title IN('เข้าโรงเรียนแล้ว','ผลเช็คชื่อ','แก้ไขผลเช็คชื่อ')"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        6
    );
    notifications::queue_digest(
        &f.pool,
        TERM,
        date,
        NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
    )
    .await
    .unwrap();
    notifications::queue_digest(
        &f.pool,
        TERM,
        date,
        NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_notifications WHERE dedup_key LIKE 'digest:%'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        1
    );
}
#[tokio::test]
async fn attendance_calendar_cancelled_and_unchecked_results_survive_verified_purge() {
    let f = fixture("attendance_verified_purge").await;
    let config = settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            auto_finalize_from: None,
            configuration: AttendanceConfiguration::default(),
            row_version: 0,
        },
    )
    .await
    .unwrap();
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let s = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let d = sessions::detail(&f.pool, &f.actor, s.id).await.unwrap();
    let p = save_payload(&d, STUDENT, AttendanceResult::Activity);
    let saved = sessions::save(&f.pool, &f.actor, s.id, p).await.unwrap();
    let excluded = NaiveDate::from_ymd_opt(2025, 10, 10).unwrap();
    settings::save_days(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceDays {
            row_version: config.row_version,
            days: vec![AttendanceDay {
                date: excluded,
                counted: false,
                note: "วันหยุด".into(),
            }],
        },
    )
    .await
    .unwrap();
    let holiday = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(&f, AttendanceKind::Arrival, excluded),
    )
    .await
    .unwrap();
    let d = sessions::detail(&f.pool, &f.actor, holiday.id)
        .await
        .unwrap();
    assert!(!d.counted);
    let p = save_payload(&d, STUDENT, AttendanceResult::Present);
    sessions::save(&f.pool, &f.actor, holiday.id, p)
        .await
        .unwrap();
    let cancelled = accepted_historical_lesson(&f, seed(&f, AttendanceKind::Lesson, date)).await;
    let d = sessions::detail(&f.pool, &f.actor, cancelled.id)
        .await
        .unwrap();
    sessions::cancel(
        &f.pool,
        &f.actor,
        cancelled.id,
        AttendanceCancellation {
            session: session_context(&d.session),
            roster_token: d.session.roster_token.clone(),
            row_version: d.session.row_version,
            cancelled: true,
            reason: "กิจกรรมแทนเรียน".into(),
        },
    )
    .await
    .unwrap();
    let unchecked = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(
            &f,
            AttendanceKind::Arrival,
            NaiveDate::from_ymd_opt(2025, 10, 8).unwrap(),
        ),
    )
    .await
    .unwrap();
    assert!(sessions::detail(&f.pool, &f.actor, unchecked.id)
        .await
        .unwrap()
        .students
        .iter()
        .all(|r| r.result == AttendanceResult::Unchecked));
    let before = reports::summaries(&f.pool, TERM, None, None).await.unwrap();
    assert!(before.summaries.iter().any(|s| s.student_id == STUDENT
        && s.category == "school"
        && s.activity == 1
        && s.unchecked == 1));
    assert!(before.summaries.iter().all(|s| s.category != "lesson"));
    let scoped = reports::summaries(&f.pool, TERM, None, Some(TEACHER))
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&scoped.summaries).unwrap(),
        serde_json::to_value(&before.summaries).unwrap()
    );
    let impact = reports::impact(&f.pool, TERM).await.unwrap();
    assert!(reports::purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: impact.records,
            reason: "ทดสอบ".into()
        }
    )
    .await
    .is_err());
    for n in school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap()
    {
        school_notifications::dispatch::consume(
            &f.pool,
            &n,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
    }
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(reports::purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: impact.records + 1,
            reason: "ทดสอบ".into()
        }
    )
    .await
    .is_err());
    drain_score_changes(&f.pool).await;
    reports::purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: impact.records,
            reason: "ทดสอบเก็บสรุป".into(),
        },
    )
    .await
    .unwrap();
    let after = reports::summaries(&f.pool, TERM, None, None).await.unwrap();
    let archived_first = serde_json::to_value(&after.summaries[0]).unwrap();
    assert!(after.archived);
    assert_eq!(
        serde_json::to_value(before.summaries).unwrap(),
        serde_json::to_value(after.summaries).unwrap()
    );
    assert_eq!(
        serde_json::to_value(scoped.summaries).unwrap(),
        serde_json::to_value(
            reports::summaries(&f.pool, TERM, None, Some(TEACHER))
                .await
                .unwrap()
                .summaries
        )
        .unwrap()
    );
    let archived_page = report(&f.pool, &f.actor, report_query(None, 1, 1))
        .await
        .unwrap();
    assert!(archived_page.archived);
    assert_eq!(archived_page.total, scoped.total);
    assert_eq!(archived_page.summaries.len(), 1);
    assert_eq!(
        serde_json::to_value(&archived_page.summaries[0]).unwrap(),
        archived_first
    );
    assert_eq!(reports::impact(&f.pool, TERM).await.unwrap().records, 0);
    assert!(sessions::save(
        &f.pool,
        &f.actor,
        s.id,
        save_payload(&saved, STUDENT, AttendanceResult::Present)
    )
    .await
    .is_err());
}
#[tokio::test]
async fn attendance_special_round_refuses_overlapping_students_and_distinct_rounds_are_valid() {
    let f = fixture("attendance_special_groups").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let definition = SpecialAttendanceDefinition {
        scoring: None,
        title: "ชุมนุม".into(),
        dates: vec![date],
        start_time: NaiveTime::MIN,
        end_time: NaiveTime::from_hms_opt(1, 0, 0).unwrap(),
        counted: true,
        notify: true,
        groups: vec![SpecialAttendanceGroup {
            name: "กลุ่ม 1".into(),
            teacher_ids: vec![TEACHER],
            homeroom_ids: vec![],
            audience_group_ids: vec![],
            student_ids: vec![STUDENT],
            use_homeroom_advisors: false,
        }],
    };
    let s = seed(&f, AttendanceKind::Special, date);
    let overlapping = vec![s.clone(), s.clone()];
    assert!(specials::create_template(
        &f.pool,
        TEACHER,
        TERM,
        definition.clone(),
        vec![overlapping]
    )
    .await
    .is_err());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_special_templates")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    specials::create_template(
        &f.pool,
        TEACHER,
        TERM,
        definition.clone(),
        vec![vec![s.clone()]],
    )
    .await
    .unwrap();
    specials::create_template(&f.pool, TEACHER, TERM, definition, vec![vec![s]])
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}
#[tokio::test]
async fn attendance_scans_commit_evidence_once_and_do_not_mark_other_students_absent() {
    let f = fixture("attendance_scan_evidence").await;
    parents(&f).await;
    let date = Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true) ON CONFLICT(academic_term_id,date) DO UPDATE SET counted=EXCLUDED.counted")
        .bind(TERM).bind(date).execute(&f.pool).await.unwrap();
    let configuration = AttendanceConfiguration {
        late_after: NaiveTime::from_hms_opt(23, 59, 59).unwrap(),
        ..Default::default()
    };
    settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            auto_finalize_from: None,
            configuration,
            row_version: 0,
        },
    )
    .await
    .unwrap();
    let descriptor = FaceDescriptor {
        values: vec![0.01; 128],
    };
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![descriptor.clone(), descriptor.clone()],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let encrypted: String = sqlx::query_scalar(
        "SELECT encrypted_descriptors FROM attendance_face_enrollments WHERE student_id=$1",
    )
    .bind(STUDENT)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert!(!encrypted.contains("values"));
    let device = specials::save_device(
        &f.pool,
        TEACHER,
        Uuid::new_v4(),
        SaveAttendanceDevice {
            name: "เว็บแคม".into(),
            enabled: true,
            operator_id: TEACHER,
        },
    )
    .await
    .unwrap();
    let s = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let file = evidence_file(&f.pool, STUDENT).await;
    let scan = AttendanceScan {
        event_id: Uuid::new_v4(),
        device_id: device.id,
        session_id: s.id,
        session: session_context(&s),
        roster_token: s.roster_token.clone(),
        student_id: STUDENT,
        descriptor,
        evidence_file_id: file,
        captured_at: Utc::now(),
    };
    let old_gallery = faces::gallery(&f.pool, TERM).await.unwrap();
    faces::remove(&f.pool, TEACHER, STUDENT).await.unwrap();
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![
                FaceDescriptor {
                    values: vec![0.8; 128]
                };
                2
            ],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        old_gallery[0].row_version,
        faces::gallery(&f.pool, TERM).await.unwrap()[0].row_version
    );
    assert!(matches!(
        faces::scan_with_gallery(&f.pool, &f.actor, scan.clone(), &old_gallery).await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_scan_events")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert!(sessions::detail(&f.pool, &f.actor, s.id)
        .await
        .unwrap()
        .students
        .iter()
        .all(|r| r.result == AttendanceResult::Unchecked));
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![scan.descriptor.clone(); 2],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let result = faces::scan(&f.pool, &f.actor, scan.clone()).await.unwrap();
    assert!(!result.duplicate);
    assert_eq!(result.result, AttendanceResult::Present);
    assert!(
        faces::scan(&f.pool, &f.actor, scan.clone())
            .await
            .unwrap()
            .duplicate
    );
    let mut expired_replay = scan.clone();
    expired_replay.captured_at -= chrono::Duration::minutes(6);
    sqlx::query("UPDATE attendance_scan_events SET captured_at=$2 WHERE id=$1")
        .bind(scan.event_id)
        .bind(expired_replay.captured_at)
        .execute(&f.pool)
        .await
        .unwrap();
    faces::remove(&f.pool, TEACHER, STUDENT).await.unwrap();
    assert!(
        faces::scan(&f.pool, &f.actor, expired_replay.clone())
            .await
            .unwrap()
            .duplicate
    );
    let mut altered = expired_replay.clone();
    altered.evidence_file_id = Uuid::new_v4();
    assert!(matches!(
        faces::scan(&f.pool, &f.actor, altered).await,
        Err(AppError::Conflict(_))
    ));
    expired_replay.event_id = Uuid::new_v4();
    assert!(faces::scan(&f.pool, &f.actor, expired_replay)
        .await
        .is_err());
    let d = sessions::detail(&f.pool, &f.actor, s.id).await.unwrap();
    assert_eq!(
        d.students
            .iter()
            .filter(|r| r.result == AttendanceResult::Unchecked)
            .count(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        3
    );
    let flag = accepted_historical_lesson(&f, seed(&f, AttendanceKind::Lesson, date)).await;
    let d = sessions::detail(&f.pool, &f.actor, flag.id).await.unwrap();
    let payload = save_payload(&d, STUDENT, AttendanceResult::Present);
    sessions::save(&f.pool, &f.actor, flag.id, payload)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        6
    );
    let impact = reports::impact(&f.pool, TERM).await.unwrap();
    assert_eq!(impact.evidence_bytes, 50000);
    sqlx::query("UPDATE files SET expires_at=now()-interval '1 minute' WHERE id=$1")
        .bind(file)
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(faces::expire_evidence(&f.pool).await.unwrap(), 1);
    let status: String = sqlx::query_scalar("SELECT lifecycle_status FROM files WHERE id=$1")
        .bind(file)
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(status, "delete_requested");
    assert!(sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM file_operations WHERE file_id=$1 AND operation_type='delete_object')").bind(file).fetch_one(&f.pool).await.unwrap());
    // An explicit lesson absence remains independent of an accepted arrival scan.
    let second = f.students[1].student_id;
    let lesson = sessions::detail(&f.pool, &f.actor, flag.id).await.unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        flag.id,
        save_payload(&lesson, second, AttendanceResult::Absent),
    )
    .await
    .unwrap();
    sqlx::query("INSERT INTO student_parents(student_user_id,parent_user_id,relationship) SELECT $1,parent_user_id,'parent' FROM student_parents WHERE student_user_id=$2")
        .bind(second).bind(STUDENT).execute(&f.pool).await.unwrap();
    let descriptor = FaceDescriptor {
        values: vec![0.2; 128],
    };
    faces::enroll(
        &f.pool,
        TEACHER,
        second,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![descriptor.clone(), descriptor.clone()],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let mut config = settings::get(&f.pool, TERM).await.unwrap();
    config.configuration.late_after = NaiveTime::MIN;
    config.configuration.weekdays = vec![1, 2, 3, 4, 5, 6, 7];
    settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            auto_finalize_from: None,
            configuration: config.configuration,
            row_version: config.row_version,
        },
    )
    .await
    .unwrap();
    let late = AttendanceScan {
        event_id: Uuid::new_v4(),
        device_id: device.id,
        session_id: s.id,
        session: session_context(&s),
        roster_token: s.roster_token.clone(),
        student_id: second,
        descriptor,
        evidence_file_id: evidence_file(&f.pool, second).await,
        captured_at: Utc::now(),
    };
    assert_eq!(
        faces::scan(&f.pool, &f.actor, late.clone())
            .await
            .unwrap()
            .result,
        AttendanceResult::Late
    );
    assert!(
        faces::scan(&f.pool, &f.actor, late)
            .await
            .unwrap()
            .duplicate
    );
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM attendance_notifications WHERE student_id=$1 AND dedup_key LIKE 'arrival:%'").bind(second).fetch_one(&f.pool).await.unwrap(), 3);
    let live = reports::summaries(&f.pool, TERM, Some(second), None)
        .await
        .unwrap();
    let school = live
        .summaries
        .iter()
        .find(|r| r.category == "school")
        .unwrap();
    assert_eq!((school.late, school.absent, school.expected), (1, 0, 1));
    assert_eq!(
        live.summaries
            .iter()
            .find(|r| r.category == "lesson")
            .unwrap()
            .absent,
        1
    );
    for n in school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap()
    {
        school_notifications::dispatch::consume(
            &f.pool,
            &n,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
    }
    let impact = reports::impact(&f.pool, TERM).await.unwrap();
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    drain_score_changes(&f.pool).await;
    reports::purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: impact.records,
            reason: "เก็บสรุปการมาหลังหน้าเสาธง".into(),
        },
    )
    .await
    .unwrap();
    let archived = reports::summaries(&f.pool, TERM, Some(second), None)
        .await
        .unwrap();
    assert!(archived.archived);
    let school = archived
        .summaries
        .iter()
        .find(|r| r.category == "school")
        .unwrap();
    assert_eq!((school.late, school.absent, school.expected), (1, 0, 1));
    assert_eq!(
        archived
            .summaries
            .iter()
            .find(|r| r.category == "lesson")
            .unwrap()
            .absent,
        1
    );
}

#[tokio::test]
async fn attendance_scoped_arrival_timing_and_query_plan() {
    let f = fixture("attendance_arrival_timing").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    let original = seeds(&f.pool, TERM, date)
        .await
        .unwrap()
        .into_iter()
        .find(|s| {
            s.session.kind == AttendanceKind::Arrival
                && s.students.iter().any(|r| r.student_id == STUDENT)
        })
        .unwrap();
    let original_room = original.session.homeroom_id.unwrap();
    let mut selected_room = original_room;
    for index in 0..40 {
        let room = Uuid::new_v4();
        sqlx::query("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT $1,$2,$2,academic_year_id,grade_level_id,$2,study_program_id,40,true FROM homerooms WHERE id=$3")
            .bind(room).bind(format!("PERF-{index}")).bind(original_room).execute(&f.pool).await.unwrap();
        sqlx::query(r#"WITH source AS MATERIALIZED (
            SELECT gen_random_uuid() student_id,gen_random_uuid() year_id,n number FROM generate_series(1,30) n
        ), added_users AS (
            INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status)
            SELECT student_id,student_id::text||'@example.invalid',student_id::text,'fixture-not-a-login','นักเรียนทดสอบ','ระบบ','student','active' FROM source RETURNING id
        ), added_years AS (
            INSERT INTO student_academic_years(id,student_id,academic_year_id,grade_level_id,study_program_id,status)
            SELECT s.year_id,s.student_id,y.academic_year_id,y.grade_level_id,y.study_program_id,'active'
            FROM source s JOIN added_users u ON u.id=s.student_id CROSS JOIN student_academic_years y WHERE y.id=$2
            RETURNING id,student_id,academic_year_id
        ) INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,start_date,status,enrollment_type,class_number)
          SELECT gen_random_uuid(),y.id,y.academic_year_id,$1,'2025-05-01','current','regular',s.number
          FROM added_years y JOIN source s ON s.student_id=y.student_id"#)
            .bind(room).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
        selected_room = room;
    }
    sqlx::query("ANALYZE homeroom_placements")
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("ANALYZE student_academic_years")
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("ANALYZE users").execute(&f.pool).await.unwrap();
    let context = OpenAttendanceSession {
        academic_term_id: TERM,
        date,
        kind: AttendanceKind::Arrival,
        source_key: selected_room.to_string(),
    };
    let mut baseline_times = vec![];
    let mut scoped_times = vec![];
    for sample in 0..6 {
        let started = std::time::Instant::now();
        let mut all = seeds(&f.pool, TERM, date).await.unwrap();
        all.extend(specials::seeds(&f.pool, TERM, date).await.unwrap());
        let source = all
            .into_iter()
            .find(|s| s.session.kind == context.kind && s.session.source_key == context.source_key)
            .unwrap();
        let baseline = preview_seed(&f.pool, &actor, source).await.unwrap();
        let baseline_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = std::time::Instant::now();
        let scoped = open(&f.pool, &actor, context.clone()).await.unwrap();
        let scoped_ms = started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(
            serde_json::to_value(&baseline).unwrap(),
            serde_json::to_value(&scoped).unwrap()
        );
        assert_eq!(scoped.students.len(), 30);
        if sample > 0 {
            baseline_times.push(baseline_ms);
            scoped_times.push(scoped_ms);
        }
    }
    baseline_times.sort_by(f64::total_cmp);
    scoped_times.sort_by(f64::total_cmp);
    println!(
        "attendance_preview_timing synthetic_rooms=40 synthetic_students=1200 samples=5 baseline_median_ms={:.3} scoped_median_ms={:.3}",
        baseline_times[2], scoped_times[2]
    );
    for (label, sql) in [
        ("all_students", core::ALL_STUDENTS_SQL),
        ("selected_room", core::ROOM_ROSTER_SQL),
    ] {
        let statement = format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {sql}");
        let query = sqlx::query_scalar::<_, sqlx::types::Json<serde_json::Value>>(
            sqlx::AssertSqlSafe(statement),
        )
        .bind(TERM)
        .bind(date);
        let plan = if label == "selected_room" {
            query.bind(selected_room).fetch_one(&f.pool).await.unwrap()
        } else {
            query.fetch_one(&f.pool).await.unwrap()
        };
        let item = &plan.0[0];
        println!(
            "attendance_roster_plan scope={label} execution_ms={} rows={} shared_hit_blocks={} shared_read_blocks={}",
            item["Execution Time"],
            item["Plan"]["Actual Rows"],
            item["Plan"]["Shared Hit Blocks"],
            item["Plan"]["Shared Read Blocks"]
        );
    }
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_scoped_arrival_preserves_roster_identity_and_read_only_scope() {
    let f = fixture("attendance_scoped_arrival").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let source = seeds(&f.pool, TERM, date)
        .await
        .unwrap()
        .into_iter()
        .find(|s| {
            s.session.kind == AttendanceKind::Arrival
                && s.students.iter().any(|s| s.student_id == STUDENT)
        })
        .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_READ_SCHOOL.into(),
            codes::ATTENDANCE_UPDATE_SCHOOL.into(),
        ],
    };
    let context = session_context(&source.session);
    let baseline = preview_seed(&f.pool, &actor, source.clone()).await.unwrap();
    let current = open(&f.pool, &actor, context.clone()).await.unwrap();
    assert_eq!(
        serde_json::to_value(&current).unwrap(),
        serde_json::to_value(&baseline).unwrap()
    );
    let unrelated = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: vec![codes::ATTENDANCE_READ_ASSIGNED.into()],
    };
    assert!(matches!(
        open(&f.pool, &unrelated, context.clone()).await,
        Err(AppError::Forbidden(_))
    ));
    let mut missing = context.clone();
    missing.source_key = Uuid::new_v4().to_string();
    assert!(matches!(
        open(&f.pool, &actor, missing).await,
        Err(AppError::NotFound(_))
    ));
    let mut malformed = context.clone();
    malformed.source_key = "invalid-room".into();
    assert!(matches!(
        open(&f.pool, &actor, malformed).await,
        Err(AppError::NotFound(_))
    ));
    let other_term:Uuid=sqlx::query_scalar("SELECT term.id FROM academic_terms term JOIN academic_years year ON year.id=term.academic_year_id WHERE term.academic_year_id<>(SELECT academic_year_id FROM academic_terms WHERE id=$1) ORDER BY year.year,term.sequence_no,term.id LIMIT 1")
        .bind(TERM).fetch_one(&f.pool).await.unwrap();
    let mut cross_year = context.clone();
    cross_year.academic_term_id = other_term;
    assert!(matches!(
        open(&f.pool, &actor, cross_year).await,
        Err(AppError::NotFound(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    // Opening arrival is independent of unrelated timetable availability.
    sqlx::query(
        "ALTER TABLE academic_timetable_blocks RENAME TO attendance_test_unavailable_blocks",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let independent = open(&f.pool, &actor, context.clone()).await.unwrap();
    assert_eq!(
        serde_json::to_value(&independent).unwrap(),
        serde_json::to_value(&baseline).unwrap()
    );
    let saved = save(
        &f.pool,
        &actor,
        current.session.id,
        save_payload(&current, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    assert_eq!(
        saved
            .students
            .iter()
            .filter(|r| r.result == AttendanceResult::Present)
            .count(),
        1
    );
    assert!(saved
        .students
        .iter()
        .filter(|r| r.student_id != STUDENT)
        .all(|r| r.result == AttendanceResult::Unchecked));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn attendance_annual_membership_transfer_projects_exact_daily_roster_and_score_room() {
    use school_academic_core::{models as cm, services::student_years};
    use school_academic_delivery::services::roster_tracking::RoomRosterTracking;
    use school_attendance::services::score_changes;
    let f = fixture("attendance_annual_membership_transfer").await;
    let before = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let transfer = before.succ_opt().unwrap();
    let after = transfer.succ_opt().unwrap();
    let annual = f.students[0].student_academic_year_id;
    sqlx::query("UPDATE homeroom_placements SET placement_scope='academic_year',start_date=NULL,class_number=7 WHERE student_academic_year_id=$1 AND status='current'")
        .bind(annual).execute(&f.pool).await.unwrap();
    let placement = student_years::list_placements(&f.pool, annual)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.status == cm::HomeroomPlacementStatus::Current)
        .unwrap();
    let old_room = placement.homeroom_id;
    let old_name = student_years::get_homeroom(&f.pool, old_room)
        .await
        .unwrap()
        .name;
    let new_room = Uuid::now_v7();
    sqlx::query("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT $1,'ANNUAL-MOVED','Annual destination',academic_year_id,grade_level_id,'ANNUAL-MOVED',study_program_id,40,true FROM homerooms WHERE id=$2")
        .bind(new_room).bind(old_room).execute(&f.pool).await.unwrap();
    sqlx::query("DELETE FROM attendance_days WHERE academic_term_id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    for day in [before, transfer, after] {
        sqlx::query(
            "INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true)",
        )
        .bind(TERM)
        .bind(day)
        .execute(&f.pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(before)
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO attendance_settings(academic_term_id,configuration,updated_by) VALUES($1,$2,$3) ON CONFLICT(academic_term_id) DO UPDATE SET configuration=EXCLUDED.configuration")
        .bind(TERM).bind(sqlx::types::Json(AttendanceConfiguration {enabled:true,..Default::default()})).bind(TEACHER).execute(&f.pool).await.unwrap();
    // The same pupil also has ended annual history in another year. Its open
    // civil bounds must neither enter this term nor change during the transfer.
    let other_year: Uuid = sqlx::query_scalar("INSERT INTO academic_years(year,name,default_school_days,status) SELECT min(year)-1,'Excluded annual history','MON','closed' FROM academic_years RETURNING id").fetch_one(&f.pool).await.unwrap();
    let other_room: Uuid = sqlx::query_scalar("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT uuidv7(),'OTHER-YEAR','Other year room',$1,grade_level_id,'OTHER-YEAR',study_program_id,40,true FROM homerooms WHERE id=$2 RETURNING id")
        .bind(other_year).bind(old_room).fetch_one(&f.pool).await.unwrap();
    let other_annual: Uuid = sqlx::query_scalar("INSERT INTO student_academic_years(id,student_id,academic_year_id,grade_level_id,study_program_id,status) SELECT uuidv7(),student_id,$1,grade_level_id,study_program_id,'completed' FROM student_academic_years WHERE id=$2 RETURNING id")
        .bind(other_year).bind(annual).fetch_one(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,placement_scope,status,enrollment_type,class_number) VALUES(uuidv7(),$1,$2,$3,'academic_year','ended','promotion',99)")
        .bind(other_annual).bind(other_year).bind(other_room).execute(&f.pool).await.unwrap();
    let foreign_facts: serde_json::Value = sqlx::query_scalar("SELECT jsonb_build_object('annual',to_jsonb(y),'placements',(SELECT jsonb_agg(to_jsonb(p) ORDER BY id) FROM homeroom_placements p WHERE p.student_academic_year_id=y.id)) FROM student_academic_years y WHERE id=$1")
        .bind(other_annual).fetch_one(&f.pool).await.unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_READ_SCHOOL.into(),
            codes::ATTENDANCE_UPDATE_SCHOOL.into(),
        ],
    };
    let annual_virtual = history(
        &f.pool,
        &actor,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: before,
            end: before,
        },
    )
    .await
    .unwrap();
    let annual_arrivals: Vec<_> = annual_virtual
        .iter()
        .filter(|row| row.kind == AttendanceKind::Arrival)
        .collect();
    assert_eq!(annual_arrivals.len(), 1);
    assert_eq!(annual_arrivals[0].result, AttendanceResult::Unchecked);
    assert!(annual_arrivals[0].title.contains(&old_name));
    let mut initial_query = report_query(Some(STUDENT), 1, 100);
    initial_query.category = Some("school".into());
    let initial_report = report(&f.pool, &actor, initial_query).await.unwrap();
    assert_eq!(initial_report.summaries.len(), 1);
    assert_eq!(initial_report.summaries[0].expected, 3);
    assert_eq!(initial_report.summaries[0].unchecked, 3);
    let original = seeds(&f.pool, TERM, before)
        .await
        .unwrap()
        .into_iter()
        .find(|s| {
            s.session.kind == AttendanceKind::Arrival
                && s.students.iter().any(|s| s.student_id == STUDENT)
        })
        .unwrap();
    assert_eq!(original.session.homeroom_id, Some(old_room));
    let preview = open(&f.pool, &actor, session_context(&original.session))
        .await
        .unwrap();
    let saved_before = save(
        &f.pool,
        &actor,
        preview.session.id,
        save_payload(&preview, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let request = cm::TransferHomeroomPlacementRequest {
        target_homeroom_id: new_room,
        transfer_date: transfer,
        enrollment_type: "room_transfer".into(),
        class_number: Some(42),
        reason: "Annual membership actual transfer".into(),
        row_version: placement.row_version,
        idempotency_key: Uuid::now_v7(),
    };
    let moved = student_years::transfer_placement(
        &f.pool,
        &RoomRosterTracking,
        TEACHER,
        placement.id,
        request.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        (
            moved.ended_placement.start_date,
            moved.ended_placement.end_date
        ),
        (None, Some(before))
    );
    assert_eq!(
        (
            moved.new_placement.placement_scope,
            moved.new_placement.start_date
        ),
        (cm::HomeroomPlacementScope::Dated, Some(transfer))
    );
    let replay = student_years::transfer_placement(
        &f.pool,
        &RoomRosterTracking,
        TEACHER,
        placement.id,
        request,
    )
    .await
    .unwrap();
    assert!(replay.replayed);
    assert_eq!(replay.new_placement.id, moved.new_placement.id);
    for (day, room, number) in [
        (before, old_room, 7),
        (transfer, new_room, 42),
        (after, new_room, 42),
    ] {
        let daily = workspace(
            &f.pool,
            &actor,
            AttendanceQuery {
                academic_term_id: TERM,
                date: day,
            },
        )
        .await
        .unwrap();
        let eligible_seeds: Vec<_> = seeds(&f.pool, TERM, day)
            .await
            .unwrap()
            .into_iter()
            .filter(|s| {
                s.session.kind == AttendanceKind::Arrival
                    && s.students.iter().any(|p| p.student_id == STUDENT)
            })
            .collect();
        assert_eq!(
            eligible_seeds.len(),
            1,
            "one eligible pupil arrival from the canonical attendance provider on {day}"
        );
        assert_eq!(eligible_seeds[0].session.homeroom_id, Some(room));
        let arrivals: Vec<_> = daily
            .sessions
            .iter()
            .filter(|s| s.kind == AttendanceKind::Arrival && s.homeroom_id == Some(room))
            .collect();
        assert_eq!(
            arrivals.len(),
            1,
            "one arrival for the selected pupil on {day}"
        );
        assert_eq!(arrivals[0].homeroom_id, Some(room));
        let detail = open(&f.pool, &actor, session_context(arrivals[0]))
            .await
            .unwrap();
        let pupil = detail
            .students
            .iter()
            .find(|p| p.student_id == STUDENT)
            .unwrap();
        assert_eq!(
            (pupil.student_academic_year_id, pupil.class_number),
            (annual, Some(number))
        );
        if day == before {
            assert_eq!(
                detail.session.roster_token,
                saved_before.session.roster_token
            );
            assert_eq!(pupil.result, AttendanceResult::Present);
        } else if day == transfer {
            save(
                &f.pool,
                &actor,
                detail.session.id,
                save_payload(&detail, STUDENT, AttendanceResult::Late),
            )
            .await
            .unwrap();
        }
    }
    let items = history(
        &f.pool,
        &actor,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: before,
            end: after,
        },
    )
    .await
    .unwrap();
    let arrivals: Vec<_> = items
        .iter()
        .filter(|r| r.kind == AttendanceKind::Arrival)
        .collect();
    assert_eq!(arrivals.len(), 3);
    for (day, result, name) in [
        (before, AttendanceResult::Present, old_name.as_str()),
        (transfer, AttendanceResult::Late, "Annual destination"),
        (after, AttendanceResult::Unchecked, "Annual destination"),
    ] {
        let rows: Vec<_> = arrivals.iter().filter(|r| r.date == day).collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].result, result);
        assert!(rows[0].title.contains(name));
    }
    let mut query = report_query(Some(STUDENT), 1, 100);
    query.category = Some("school".into());
    let projected = report(&f.pool, &actor, query).await.unwrap();
    assert_eq!(projected.summaries.len(), 1);
    let summary = &projected.summaries[0];
    assert_eq!(
        (
            summary.expected,
            summary.present,
            summary.late,
            summary.unchecked,
            summary.absent
        ),
        (3, 1, 1, 1, 0)
    );
    let mut connection = f.pool.acquire().await.unwrap();
    for (day, room, result) in [
        (before, old_room, AttendanceResult::Present),
        (transfer, new_room, AttendanceResult::Late),
    ] {
        let facts = score_changes::day_facts_on_connection(&mut connection, TERM, day)
            .await
            .unwrap();
        let pupil: Vec<_> = facts
            .iter()
            .filter(|r| r.student_id == STUDENT && r.kind == AttendanceKind::Arrival)
            .collect();
        assert_eq!(pupil.len(), 1);
        assert_eq!(
            (
                pupil[0].student_academic_year_id,
                pupil[0].homeroom_id,
                pupil[0].result
            ),
            (annual, Some(room), result)
        );
    }
    assert!(
        score_changes::day_facts_on_connection(&mut connection, TERM, after)
            .await
            .unwrap()
            .iter()
            .all(|r| r.student_id != STUDENT)
    );
    drop(connection);
    let retained: serde_json::Value = sqlx::query_scalar("SELECT jsonb_build_object('annual',to_jsonb(y),'placements',(SELECT jsonb_agg(to_jsonb(p) ORDER BY id) FROM homeroom_placements p WHERE p.student_academic_year_id=y.id)) FROM student_academic_years y WHERE id=$1")
        .bind(other_annual).fetch_one(&f.pool).await.unwrap();
    assert_eq!(retained, foreign_facts);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_sessions WHERE academic_term_id=$1"
        )
        .bind(TERM)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        2
    );
}

#[tokio::test]
async fn attendance_scoped_arrival_uses_latest_dated_placement_and_keeps_saved_roster() {
    let f = fixture("attendance_scoped_arrival_transfer").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_READ_SCHOOL.into(),
            codes::ATTENDANCE_UPDATE_SCHOOL.into(),
        ],
    };
    let original = seeds(&f.pool, TERM, date)
        .await
        .unwrap()
        .into_iter()
        .find(|s| {
            s.session.kind == AttendanceKind::Arrival
                && s.students.iter().any(|s| s.student_id == STUDENT)
        })
        .unwrap();
    let context = session_context(&original.session);
    let old_room = original.session.homeroom_id.unwrap();
    let preview = open(&f.pool, &actor, context.clone()).await.unwrap();
    let saved = save(
        &f.pool,
        &actor,
        preview.session.id,
        save_payload(&preview, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let original_number = saved
        .students
        .iter()
        .find(|r| r.student_id == STUDENT)
        .unwrap()
        .class_number;
    let new_room = Uuid::new_v4();
    sqlx::query("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT $1,'SCOPED-NEW','ห้องทดสอบย้าย',academic_year_id,grade_level_id,'SCOPED-NEW',study_program_id,40,true FROM homerooms WHERE id=$2")
        .bind(new_room).bind(old_room).execute(&f.pool).await.unwrap();
    let year = f.students[0].student_academic_year_id;
    sqlx::query("UPDATE homeroom_placements SET status='ended',end_date=$2 WHERE student_academic_year_id=$1 AND status='current'")
        .bind(year).bind(date).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,start_date,status,enrollment_type,class_number) SELECT gen_random_uuid(),id,academic_year_id,$1,$2,'current','regular',42 FROM student_academic_years WHERE id=$3")
        .bind(new_room).bind(date).bind(year).execute(&f.pool).await.unwrap();
    let before = core::students_in_room(&f.pool, TERM, date.pred_opt().unwrap(), old_room)
        .await
        .unwrap();
    assert!(before.iter().any(|r| r.student_id == STUDENT));
    let old = core::students_in_room(&f.pool, TERM, date, old_room)
        .await
        .unwrap();
    assert!(!old.iter().any(|r| r.student_id == STUDENT));
    let new = core::students_in_room(&f.pool, TERM, date, new_room)
        .await
        .unwrap();
    assert_eq!(
        new.iter()
            .find(|r| r.student_id == STUDENT)
            .unwrap()
            .class_number,
        Some(42)
    );
    let all = core::students(&f.pool, TERM, date).await.unwrap();
    assert_eq!(
        all.iter()
            .find(|r| r.student_id == STUDENT)
            .unwrap()
            .homeroom_id,
        Some(new_room)
    );
    let preserved = open(&f.pool, &actor, context).await.unwrap();
    let retained = preserved
        .students
        .iter()
        .find(|r| r.student_id == STUDENT)
        .unwrap();
    assert_eq!(retained.result, AttendanceResult::Present);
    assert_eq!(retained.class_number, original_number);
    assert_eq!(preserved.session.roster_token, saved.session.roster_token);
    let cancelled = cancel(
        &f.pool,
        &actor,
        saved.session.id,
        AttendanceCancellation {
            session: session_context(&saved.session),
            roster_token: saved.session.roster_token.clone(),
            row_version: saved.session.row_version,
            cancelled: true,
            reason: "งดรอบหลังย้ายห้อง".into(),
        },
    )
    .await
    .unwrap();
    let items = history(
        &f.pool,
        &actor,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: date,
            end: date,
        },
    )
    .await
    .unwrap();
    let arrivals: Vec<_> = items
        .iter()
        .filter(|r| r.kind == AttendanceKind::Arrival)
        .collect();
    assert_eq!(
        arrivals.len(),
        1,
        "the new room must not recreate the saved school day"
    );
    assert_eq!(arrivals[0].session_id, cancelled.session.id);
    assert!(arrivals[0].cancelled);
    assert_eq!(arrivals[0].result, AttendanceResult::Present);
}

#[tokio::test]
async fn attendance_history_student_scope_does_not_recreate_a_frozen_roster_exclusion() {
    let f = fixture("attendance_history_frozen_exclusion").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_READ_SCHOOL.into(),
            codes::ATTENDANCE_UPDATE_SCHOOL.into(),
        ],
    };
    let mut source = seeds(&f.pool, TERM, date)
        .await
        .unwrap()
        .into_iter()
        .find(|s| {
            s.session.kind == AttendanceKind::Arrival
                && s.students.iter().any(|s| s.student_id == STUDENT)
        })
        .unwrap();
    // The occurrence was frozen before this pupil joined; the later placement
    // must not make that existing occurrence virtual again for this pupil.
    source.students = vec![f.students[1].clone()];
    let frozen = sessions::ensure(&f.pool, &actor, source).await.unwrap();
    let query = |student_id| AttendanceHistoryQuery {
        academic_term_id: TERM,
        student_id,
        start: date,
        end: date,
    };
    let excluded = history(&f.pool, &actor, query(STUDENT)).await.unwrap();
    assert!(!excluded.iter().any(|r| r.session_id == frozen.id));
    let included = history(&f.pool, &actor, query(f.students[1].student_id))
        .await
        .unwrap();
    assert_eq!(
        included
            .iter()
            .filter(|r| r.session_id == frozen.id)
            .count(),
        1
    );
    cancel(
        &f.pool,
        &actor,
        frozen.id,
        AttendanceCancellation {
            session: session_context(&frozen),
            roster_token: frozen.roster_token.clone(),
            row_version: frozen.row_version,
            cancelled: true,
            reason: "งดรอบรายชื่อเดิม".into(),
        },
    )
    .await
    .unwrap();
    assert!(!history(&f.pool, &actor, query(STUDENT))
        .await
        .unwrap()
        .iter()
        .any(|r| r.session_id == frozen.id));
    let included = history(&f.pool, &actor, query(f.students[1].student_id))
        .await
        .unwrap();
    let row = included.iter().find(|r| r.session_id == frozen.id).unwrap();
    assert!(row.cancelled);
    assert_eq!(row.result, AttendanceResult::Unchecked);
}

#[tokio::test]
async fn attendance_history_student_scope_providers_match_full_dated_rosters() {
    use school_academic_delivery::services::attendance_roster as delivery;
    let f = fixture("attendance_history_scoped_providers").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let second = &f.students[1];
    sqlx::query("INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,start_date,end_date,status,enrollment_type,class_number) SELECT gen_random_uuid(),$1,academic_year_id,homeroom_id,start_date,$3,'ended','regular',2 FROM homeroom_placements WHERE student_academic_year_id=$2 AND status='current'")
        .bind(second.student_academic_year_id).bind(f.students[0].student_academic_year_id).bind(date)
        .execute(&f.pool).await.unwrap();
    let group: Uuid = sqlx::query_scalar("SELECT learning_group_id FROM learning_group_students WHERE student_id=$1 AND academic_term_id=$2 AND membership_status='active' ORDER BY learning_group_id LIMIT 1")
        .bind(STUDENT).bind(TERM).fetch_one(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO learning_group_students(id,learning_group_id,academic_term_id,academic_year_id,student_academic_year_id,student_id,membership_status,roster_source,joined_at,left_at) SELECT gen_random_uuid(),learning_group_id,academic_term_id,academic_year_id,$1,$2,'ended','manual',joined_at,$4 FROM learning_group_students WHERE learning_group_id=$3 AND student_id=$5 AND membership_status='active'")
        .bind(second.student_academic_year_id).bind(second.student_id).bind(group).bind(date).bind(STUDENT)
        .execute(&f.pool).await.unwrap();
    let mut connection = f.pool.acquire().await.unwrap();
    for selected in [STUDENT, second.student_id, Uuid::new_v4()] {
        for day in [date, date.succ_opt().unwrap()] {
            let all = core::placement_spans(&mut connection, TERM, day, day)
                .await
                .unwrap();
            let scoped =
                core::placement_spans_for_student(&mut connection, TERM, day, day, selected)
                    .await
                    .unwrap();
            let fields = |p: &core::AttendancePlacementSpan| {
                (
                    p.student_id,
                    p.student_academic_year_id,
                    p.homeroom_id,
                    p.class_number,
                    p.start_date,
                    p.end_date,
                )
            };
            assert_eq!(
                scoped.iter().map(fields).collect::<Vec<_>>(),
                all.iter()
                    .filter(|p| p.student_id == selected)
                    .map(fields)
                    .collect::<Vec<_>>()
            );
            assert!(all.iter().any(|p| p.student_id == STUDENT));
            let all = delivery::membership_spans(&mut connection, &[group], day, day)
                .await
                .unwrap();
            let scoped = delivery::membership_spans_for_student(
                &mut connection,
                &[group],
                day,
                day,
                selected,
            )
            .await
            .unwrap();
            let fields = |m: &delivery::AttendanceMembershipSpan| {
                (m.learning_group_id, m.student_id, m.joined_at, m.left_at)
            };
            assert_eq!(
                scoped.iter().map(fields).collect::<Vec<_>>(),
                all.iter()
                    .filter(|m| m.student_id == selected)
                    .map(fields)
                    .collect::<Vec<_>>()
            );
            assert!(all.iter().any(|m| m.student_id == STUDENT));
            if selected == second.student_id {
                assert_eq!(scoped.len(), usize::from(day == date));
            }
        }
    }
    assert!(
        delivery::membership_spans_for_student(&mut connection, &[], date, date, STUDENT)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn attendance_history_student_scope_timing_and_rows() {
    use school_academic_delivery::services::attendance_roster as delivery;
    let f = fixture("attendance_history_scope_timing").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let original_room: Uuid = sqlx::query_scalar("SELECT homeroom_id FROM homeroom_placements WHERE student_academic_year_id=$1 AND status='current'")
        .bind(f.students[0].student_academic_year_id).fetch_one(&f.pool).await.unwrap();
    let group: Uuid = sqlx::query_scalar("SELECT learning_group_id FROM learning_group_students WHERE student_id=$1 AND academic_term_id=$2 AND membership_status='active' ORDER BY learning_group_id LIMIT 1")
        .bind(STUDENT).bind(TERM).fetch_one(&f.pool).await.unwrap();
    for index in 0..100 {
        let room = Uuid::new_v4();
        sqlx::query("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT $1,$2,$2,academic_year_id,grade_level_id,$2,study_program_id,40,true FROM homerooms WHERE id=$3")
            .bind(room).bind(format!("HISTORY-PERF-{index}")).bind(original_room).execute(&f.pool).await.unwrap();
        sqlx::query(r#"WITH source AS MATERIALIZED (
            SELECT gen_random_uuid() student_id,gen_random_uuid() year_id,n number FROM generate_series(1,30) n
        ), added_users AS (
            INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status)
            SELECT student_id,student_id::text||'@example.invalid',student_id::text,'fixture-not-a-login','นักเรียนทดสอบ','ระบบ','student','active' FROM source RETURNING id
        ), added_years AS (
            INSERT INTO student_academic_years(id,student_id,academic_year_id,grade_level_id,study_program_id,status)
            SELECT s.year_id,s.student_id,y.academic_year_id,y.grade_level_id,y.study_program_id,'active'
            FROM source s JOIN added_users u ON u.id=s.student_id CROSS JOIN student_academic_years y WHERE y.id=$2
            RETURNING id,student_id,academic_year_id
        ), added_placements AS (
            INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,start_date,status,enrollment_type,class_number)
            SELECT gen_random_uuid(),y.id,y.academic_year_id,$1,'2025-05-01','current','regular',s.number
            FROM added_years y JOIN source s ON s.student_id=y.student_id RETURNING student_academic_year_id
        ) INSERT INTO learning_group_students(id,learning_group_id,academic_term_id,academic_year_id,student_academic_year_id,student_id,membership_status,roster_source,joined_at)
          SELECT gen_random_uuid(),m.learning_group_id,m.academic_term_id,y.academic_year_id,y.id,y.student_id,'active','manual',m.joined_at
          FROM added_years y JOIN added_placements p ON p.student_academic_year_id=y.id
          CROSS JOIN learning_group_students m WHERE m.learning_group_id=$3 AND m.student_id=$4 AND m.membership_status='active'"#)
            .bind(room).bind(f.students[0].student_academic_year_id).bind(group).bind(STUDENT).execute(&f.pool).await.unwrap();
    }
    for table in [
        "homeroom_placements",
        "student_academic_years",
        "learning_group_students",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!("ANALYZE {table}")))
            .execute(&f.pool)
            .await
            .unwrap();
    }
    let mut baseline_times = Vec::new();
    let mut scoped_times = Vec::new();
    let mut counts = (0, 0, 0, 0);
    for sample in 0..6 {
        let started = std::time::Instant::now();
        let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
            .await
            .unwrap();
        let placements = core::placement_spans(&mut snapshot, TERM, date, date)
            .await
            .unwrap();
        let memberships = delivery::membership_spans(&mut snapshot, &[group], date, date)
            .await
            .unwrap();
        snapshot.rollback().await.unwrap();
        let baseline_ms = started.elapsed().as_secs_f64() * 1000.0;
        let started = std::time::Instant::now();
        let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
            .await
            .unwrap();
        let selected_placements =
            core::placement_spans_for_student(&mut snapshot, TERM, date, date, STUDENT)
                .await
                .unwrap();
        let selected_memberships =
            delivery::membership_spans_for_student(&mut snapshot, &[group], date, date, STUDENT)
                .await
                .unwrap();
        snapshot.rollback().await.unwrap();
        let scoped_ms = started.elapsed().as_secs_f64() * 1000.0;
        let placement_fields = |p: &core::AttendancePlacementSpan| {
            (
                p.student_id,
                p.student_academic_year_id,
                p.homeroom_id,
                p.class_number,
                p.start_date,
                p.end_date,
            )
        };
        let membership_fields = |m: &delivery::AttendanceMembershipSpan| {
            (m.learning_group_id, m.student_id, m.joined_at, m.left_at)
        };
        assert_eq!(
            selected_placements
                .iter()
                .map(placement_fields)
                .collect::<Vec<_>>(),
            placements
                .iter()
                .filter(|p| p.student_id == STUDENT)
                .map(placement_fields)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            selected_memberships
                .iter()
                .map(membership_fields)
                .collect::<Vec<_>>(),
            memberships
                .iter()
                .filter(|m| m.student_id == STUDENT)
                .map(membership_fields)
                .collect::<Vec<_>>()
        );
        assert!(placements.len() >= 3001 && memberships.len() >= 3001);
        assert_eq!(
            (selected_placements.len(), selected_memberships.len()),
            (1, 1)
        );
        counts = (
            placements.len(),
            memberships.len(),
            selected_placements.len(),
            selected_memberships.len(),
        );
        if sample > 0 {
            baseline_times.push(baseline_ms);
            scoped_times.push(scoped_ms);
        }
    }
    baseline_times.sort_by(f64::total_cmp);
    scoped_times.sort_by(f64::total_cmp);
    println!("attendance_history_provider_cost synthetic_rooms=100 synthetic_students=3000 samples=5 full_placement_rows={} full_membership_rows={} selected_placement_rows={} selected_membership_rows={} full_snapshot_hold_median_ms={:.3} scoped_snapshot_hold_median_ms={:.3}", counts.0, counts.1, counts.2, counts.3, baseline_times[2], scoped_times[2]);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_lesson_choices_use_current_rooms_and_respect_assigned_scope() {
    let f = fixture("attendance_lesson_choices").await;
    let (term, start): (Uuid, NaiveDate) = sqlx::query_as("SELECT v.academic_term_id,(clock_timestamp() AT TIME ZONE 'Asia/Bangkok')::date FROM academic_timetables v JOIN academic_terms t ON t.id=v.academic_term_id WHERE t.status='active' AND EXISTS(SELECT 1 FROM academic_timetable_blocks b JOIN academic_timetable_block_groups g ON g.block_id=b.id AND g.is_active WHERE b.timetable_id=v.id AND b.is_active AND b.block_kind<>'structural') ORDER BY v.id LIMIT 1")
        .fetch_one(&f.pool).await.unwrap();
    let school = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    let mut found = None;
    for offset in 0..7 {
        let date = start + chrono::Duration::days(offset);
        let w = workspace(
            &f.pool,
            &school,
            AttendanceQuery {
                academic_term_id: term,
                date,
            },
        )
        .await
        .unwrap();
        if !w.lesson_choices.is_empty() {
            found = Some(w);
            break;
        }
    }
    let w = found.expect("current fixture must contain a teaching day");
    let rooms = core::rooms(&f.pool, term).await.unwrap();
    assert!(w.lesson_choices.iter().any(|c| !c.homerooms.is_empty()));
    for choice in &w.lesson_choices {
        assert!(w
            .sessions
            .iter()
            .any(|s| s.id == choice.session_id && s.kind == AttendanceKind::Lesson));
        assert!(!choice.period_name.is_empty());
        assert!(!choice.offering_name.is_empty());
        for room in &choice.homerooms {
            assert!(rooms.iter().any(|r| r.id == room.id && r.name == room.name));
        }
    }
    let unrelated = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: vec![codes::ATTENDANCE_READ_ASSIGNED.into()],
    };
    let denied = workspace(
        &f.pool,
        &unrelated,
        AttendanceQuery {
            academic_term_id: term,
            date: w.date,
        },
    )
    .await
    .unwrap();
    assert!(denied.sessions.is_empty());
    assert!(denied.lesson_choices.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_dated_providers_and_workspace_read_do_not_create_facts() {
    let f = fixture("attendance_dated_providers").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let mut actor = f.actor.clone();
    actor.permissions.push(codes::ATTENDANCE_READ_SCHOOL.into());
    let w = workspace(
        &f.pool,
        &actor,
        AttendanceQuery {
            academic_term_id: TERM,
            date,
        },
    )
    .await
    .unwrap();
    assert!(w.sessions.iter().any(|s| s.kind == AttendanceKind::Arrival));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    let preview = w
        .sessions
        .iter()
        .find(|s| s.kind == AttendanceKind::Arrival)
        .unwrap();
    let detail = open(&f.pool, &actor, session_context(preview))
        .await
        .unwrap();
    assert_eq!(detail.session.row_version, 0);
    let _again = open(&f.pool, &actor, session_context(preview))
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    let rows = core::students(&f.pool, TERM, date).await.unwrap();
    assert!(rows.iter().any(|s| s.student_id == STUDENT));
    let opts = options(
        &f.pool,
        &ActorContext {
            user_id: TEACHER,
            permissions: vec![codes::ATTENDANCE_ENROLL_SCHOOL.into()],
        },
        TERM,
    )
    .await
    .unwrap();
    assert!(opts.audiences.is_empty());
}

#[tokio::test]
async fn attendance_concurrent_saves_keep_one_revision_and_do_not_grant_own_access_to_others() {
    let f = fixture("attendance_concurrent_save").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let s = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, s.id).await.unwrap();
    let a = save_payload(&detail, STUDENT, AttendanceResult::Present);
    let b = save_payload(&detail, STUDENT, AttendanceResult::SickLeave);
    let (a, b) = tokio::join!(
        sessions::save(&f.pool, &f.actor, s.id, a),
        sessions::save(&f.pool, &f.actor, s.id, b)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let failure = if let Err(error) = a {
        error
    } else {
        b.unwrap_err()
    };
    assert!(matches!(failure, AppError::Conflict(_)));
    let final_detail = sessions::detail(&f.pool, &f.actor, s.id).await.unwrap();
    assert_eq!(
        final_detail.session.row_version,
        detail.session.row_version + 1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    let student = ActorContext {
        user_id: STUDENT,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    let own = report(&f.pool, &student, report_query(Some(STUDENT), 1, 50))
        .await
        .unwrap();
    assert!(own.summaries.iter().all(|s| s.student_id == STUDENT));
    assert!(!own.summaries.is_empty());
    assert!(report(
        &f.pool,
        &student,
        report_query(Some(f.students[1].student_id), 1, 50)
    )
    .await
    .is_err());
    assert!(report(&f.pool, &student, report_query(None, 1, 50))
        .await
        .is_err());
}

async fn evidence_file(pool: &PgPool, student: Uuid) -> Uuid {
    let file:Uuid=sqlx::query_scalar("INSERT INTO files(display_filename,purpose_code,visibility,lifecycle_status,retention_class,inspection_metadata,created_by,owner_user_id) VALUES('scan.jpg','attendance_evidence','private','ready','temporary','{\"kind\":\"image\",\"width_px\":640,\"height_px\":480}',$1,$2) RETURNING id").bind(TEACHER).bind(student).fetch_one(pool).await.unwrap();
    let version:Uuid=sqlx::query_scalar("INSERT INTO file_versions(file_id,version_number,provider_code,storage_class,storage_status,object_key,detected_mime_type,canonical_extension,byte_size,checksum,scan_status,created_by) VALUES($1,1,'r2','private','stored',$2,'image/jpeg','jpg',50000,repeat('a',64),'clean',$3) RETURNING id").bind(file).bind(format!("tenants/{}/attendance/evidence/{file}/v1/original.jpg", Uuid::new_v4())).bind(TEACHER).fetch_one(pool).await.unwrap();
    sqlx::query("UPDATE files SET current_version_id=$2 WHERE id=$1")
        .bind(file)
        .bind(version)
        .execute(pool)
        .await
        .unwrap();
    file
}

#[tokio::test]
async fn attendance_concurrent_arrival_notices_do_not_notify_twice() {
    let f = fixture("attendance_concurrent_daily_notice").await;
    parents(&f).await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let arrival = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let mut other = seed(&f, AttendanceKind::Arrival, date);
    other.session.source_key = "another-room".into();
    other.session.id = Uuid::new_v4();
    let flag = sessions::ensure(&f.pool, &f.actor, other).await.unwrap();
    let mut arrival_tx = f.pool.begin().await.unwrap();
    notifications::queue_result(
        &mut arrival_tx,
        &arrival,
        STUDENT,
        AttendanceResult::Present,
        2,
        false,
    )
    .await
    .unwrap();
    let mut flag_tx = f.pool.begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *flag_tx)
        .await
        .unwrap();
    let flag_task = tokio::spawn(async move {
        notifications::queue_result(
            &mut flag_tx,
            &flag,
            STUDENT,
            AttendanceResult::Present,
            2,
            false,
        )
        .await
        .unwrap();
        flag_tx.commit().await.unwrap();
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_locks WHERE pid=$1 AND locktype='advisory' AND NOT granted)").bind(pid).fetch_one(&f.pool).await.unwrap();
            if waiting { break; }
            tokio::task::yield_now().await;
        }
    }).await.expect("flag notice must wait for the uncommitted arrival decision");
    arrival_tx.commit().await.unwrap();
    flag_task.await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        3
    );
}

#[tokio::test]
async fn attendance_mixed_own_and_assigned_permissions_cannot_expand_student_history() {
    let f = fixture("attendance_mixed_scope").await;
    parents(&f).await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let own = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let another_teacher = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status) VALUES($1,$2,$2,'fixture-not-a-login','ครู','อื่น','staff','active')").bind(another_teacher).bind(format!("{}@example.invalid",another_teacher)).execute(&f.pool).await.unwrap();
    let other_actor = ActorContext {
        user_id: another_teacher,
        permissions: vec![codes::ATTENDANCE_UPDATE_ASSIGNED.into()],
    };
    // Lesson scope follows group assignment: give the other teacher a group that the
    // fixture teacher does not teach.
    let (other_group, other_offering): (Uuid, Uuid) = sqlx::query_as("SELECT g.id,g.learning_offering_id FROM learning_groups g WHERE g.academic_term_id=$1 AND NOT EXISTS(SELECT 1 FROM learning_group_teachers t WHERE t.learning_group_id=g.id AND t.teacher_id=$2) ORDER BY g.id LIMIT 1")
        .bind(TERM).bind(TEACHER).fetch_one(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO learning_group_teachers(id,learning_group_id,academic_term_id,academic_year_id,teacher_id,role) SELECT uuidv7(),id,academic_term_id,academic_year_id,$2,'primary' FROM learning_groups WHERE id=$1")
        .bind(other_group).bind(another_teacher).execute(&f.pool).await.unwrap();
    let mut other_seed = seed(&f, AttendanceKind::Lesson, date);
    other_seed.session.teacher_ids = vec![another_teacher];
    other_seed.session.learning_group_id = Some(other_group);
    other_seed.session.offering_id = Some(other_offering);
    let other = accepted_historical_lesson(&f, other_seed).await;
    let mut mixed = f.actor.clone();
    mixed.permissions.push(codes::ATTENDANCE_READ_OWN.into());
    let query = || AttendanceHistoryQuery {
        academic_term_id: TERM,
        student_id: STUDENT,
        start: date,
        end: date,
    };
    let items = history(&f.pool, &mixed, query()).await.unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].session_id, own.id);
    assert_ne!(items[0].session_id, other.id);
    let parent: Uuid = sqlx::query_scalar(
        "SELECT parent_user_id FROM student_parents WHERE student_user_id=$1 LIMIT 1",
    )
    .bind(STUDENT)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    for user_id in [STUDENT, parent] {
        let actor = ActorContext {
            user_id,
            permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
        };
        assert_eq!(history(&f.pool, &actor, query()).await.unwrap().len(), 2);
    }
    let school = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    assert_eq!(history(&f.pool, &school, query()).await.unwrap().len(), 2);
    let unrelated = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    assert!(history(&f.pool, &unrelated, query()).await.is_err());
    let file = evidence_file(&f.pool, STUDENT).await;
    let detail = sessions::detail(&f.pool, &other_actor, other.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &other_actor,
        other.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    sqlx::query("INSERT INTO attendance_scan_events(id,session_id,student_id,device_id,evidence_file_id,captured_at) VALUES(gen_random_uuid(),$1,$2,$4,$3,now())").bind(other.id).bind(STUDENT).bind(file).bind(specials::save_device(&f.pool, TEACHER, Uuid::new_v4(), SaveAttendanceDevice { name: "fixture".into(), enabled: true, operator_id: TEACHER }).await.unwrap().id).execute(&f.pool).await.unwrap();
    use school_file_platform::repository::FileRepository;
    let repository = school_file_platform::repository::SqlFileRepository::new(f.pool.clone());
    let platform_file = repository.load_delivery(file).await.unwrap().unwrap().file;
    assert!(require_evidence_file(
        &f.pool,
        &mixed,
        &platform_file,
        school_file_contracts::access::FilePolicyAction::Read,
        Some(STUDENT)
    )
    .await
    .is_err());
    let linked = ActorContext {
        user_id: parent,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    require_evidence_file(
        &f.pool,
        &linked,
        &platform_file,
        school_file_contracts::access::FilePolicyAction::Read,
        Some(STUDENT),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn attendance_retention_drains_more_than_one_batch_after_term_closes() {
    let f = fixture("attendance_retention_batches").await;
    for _ in 0..105 {
        evidence_file(&f.pool, STUDENT).await;
    }
    sqlx::query("UPDATE files SET expires_at=now()-interval '1 minute' WHERE purpose_code='attendance_evidence'").execute(&f.pool).await.unwrap();
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(
        faces::expire_evidence(&f.pool).await.unwrap(),
        faces::EVIDENCE_EXPIRY_BATCH
    );
    assert_eq!(faces::expire_evidence(&f.pool).await.unwrap(), 5);
    assert_eq!(faces::expire_evidence(&f.pool).await.unwrap(), 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM file_operations WHERE operation_type='delete_object'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        105
    );
}

mod retention_tests {
    use super::*;
    use crate::services::cleaner::FileCleaner;
    use async_trait::async_trait;
    use bytes::Bytes;
    use school_file_contracts::platform_types::DownloadGrant;
    use school_file_platform::platform_service::FilePlatform;
    use school_file_platform::{
        malware_scanner::{MalwareScanner, ScanOutcome},
        storage_provider::{ObjectMetadata, StorageError, StorageProvider, StoredObject},
    };
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::{
        collections::HashSet,
        sync::{Arc, Mutex},
        time::Duration,
    };
    use url::Url;

    #[derive(Default)]
    struct RetentionStorage {
        deleted_objects: AtomicUsize,
        objects: Mutex<HashSet<String>>,
    }
    #[async_trait]
    impl StorageProvider for RetentionStorage {
        fn namespace(
            &self,
            storage_class: school_file_contracts::platform_types::StorageClass,
        ) -> Result<
            school_file_platform::storage_namespace::StorageNamespace,
            school_file_platform::storage_provider::StorageError,
        > {
            school_file_platform::storage_namespace::StorageNamespace::from_provider_locator(
                "fixture",
                "https://fixture.invalid",
                match storage_class {
                    school_file_contracts::platform_types::StorageClass::Public => "public",
                    school_file_contracts::platform_types::StorageClass::Private => "private",
                },
            )
        }

        async fn check_readiness(&self) -> Result<(), StorageError> {
            panic!("retention must not probe readiness")
        }
        async fn put(&self, _: &StoredObject, _: Bytes) -> Result<(), StorageError> {
            panic!("retention must not upload")
        }
        async fn get(&self, _: &StoredObject, _: u64) -> Result<Bytes, StorageError> {
            panic!("retention must not read bytes")
        }
        async fn head(
            &self,
            object: &StoredObject,
        ) -> Result<Option<ObjectMetadata>, StorageError> {
            Ok(self
                .objects
                .lock()
                .unwrap()
                .contains(object.object_key.as_str())
                .then(|| ObjectMetadata {
                    content_type: Some(object.content_type.clone()),
                    content_length: Some(50_000),
                }))
        }
        async fn delete(&self, object: &StoredObject) -> Result<(), StorageError> {
            if self
                .objects
                .lock()
                .unwrap()
                .remove(object.object_key.as_str())
            {
                self.deleted_objects.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        }
        async fn private_download_grant(
            &self,
            _: &StoredObject,
            _: &str,
            _: Duration,
        ) -> Result<DownloadGrant, StorageError> {
            panic!("retention must not grant downloads")
        }
        fn public_location(&self, _: &StoredObject) -> Result<Url, StorageError> {
            panic!("private evidence must not become public")
        }
    }
    struct RetentionScanner;
    #[async_trait]
    impl MalwareScanner for RetentionScanner {
        async fn scan(&self, _: &[u8]) -> ScanOutcome {
            panic!("retention must not scan content")
        }
    }

    #[tokio::test]
    async fn attendance_expiry_and_queued_deletions_drain_past_first_hourly_batch() {
        let f = fixture("attendance_file_cleaner_capacity").await;
        let pool = f.pool;
        let actor = f.actor.user_id;
        let storage = Arc::new(RetentionStorage::default());
        let mut version_ids = Vec::new();
        for _ in 0..105 {
            let file = Uuid::new_v4();
            let object_key = format!(
                "tenants/{}/attendance/evidence/{file}/v1/original.jpg",
                Uuid::new_v4()
            );
            assert!(storage.objects.lock().unwrap().insert(object_key.clone()));
            sqlx::query("INSERT INTO files(id,owner_user_id,purpose_code,display_filename,visibility,lifecycle_status,retention_class,created_by,expires_at,inspection_metadata) VALUES($1,$2,'attendance_evidence','fixture.jpg','private','ready','temporary',$2,now()-interval '1 minute','{\"kind\":\"image\",\"width_px\":640,\"height_px\":480}')").bind(file).bind(actor).execute(&pool).await.unwrap();
            let version:Uuid=sqlx::query_scalar("INSERT INTO file_versions(file_id,version_number,provider_code,storage_class,storage_status,object_key,detected_mime_type,canonical_extension,byte_size,checksum,scan_status,created_by) VALUES($1,1,'r2','private','stored',$2,'image/jpeg','jpg',50000,repeat('a',64),'clean',$3) RETURNING id").bind(file).bind(object_key).bind(actor).fetch_one(&pool).await.unwrap();
            version_ids.push(version);
            sqlx::query("UPDATE files SET current_version_id=$2 WHERE id=$1")
                .bind(file)
                .bind(version)
                .execute(&pool)
                .await
                .unwrap();
        }
        // All locators and their fake provider routing are owned by this fixture.
        // Bind that evidence through the real owner/revision/identity checks.
        let namespaces =
            school_file_platform::namespace_binding::ConfiguredNamespaces::from_provider(
                storage.as_ref(),
            )
            .unwrap();
        let watch_ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM file_storage_cleanup_watches WHERE target_kind='version' AND target_id=ANY($1) ORDER BY id")
            .bind(&version_ids).fetch_all(&pool).await.unwrap();
        assert_eq!(watch_ids.len(), 105);
        let mut object_keys = storage
            .objects
            .lock()
            .unwrap()
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        object_keys.sort();
        let attestation = hex::encode(Sha256::digest(
            serde_json::to_vec(&("fixture", "https://fixture.invalid", "private", object_keys))
                .unwrap(),
        ));
        let manifest = school_file_platform::namespace_binding::prepare_binding_manifest(
            &pool,
            &watch_ids,
            attestation,
            &namespaces,
        )
        .await
        .unwrap();
        assert_eq!(
            school_file_platform::namespace_binding::bind_attested_namespaces(
                &pool,
                &manifest,
                &namespaces,
                true
            )
            .await
            .unwrap(),
            105
        );
        assert_eq!(
            school_attendance::services::faces::expire_evidence(&pool)
                .await
                .unwrap(),
            100
        );
        let platform = Arc::new(FilePlatform::new(
            storage.clone(),
            Arc::new(RetentionScanner),
        ));
        FileCleaner::new(pool.clone(), platform)
            .reconcile_file_operations()
            .await;
        // Ordinary deletes and cleanup watches may repeat an idempotent provider request.
        assert_eq!(storage.deleted_objects.load(Ordering::SeqCst), 105);
        assert!(storage.objects.lock().unwrap().is_empty());
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM files WHERE lifecycle_status='deleted' AND purpose_code='attendance_evidence'").fetch_one(&pool).await.unwrap(), 105);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM file_operations WHERE operation_type='delete_object' AND status='succeeded'").fetch_one(&pool).await.unwrap(), 105);
    }
}

fn report_query(student: Option<Uuid>, page: i64, page_size: i64) -> AttendanceReportQuery {
    AttendanceReportQuery {
        academic_term_id: TERM,
        student_id: student,
        page,
        page_size,
        search: String::new(),
        category: None,
    }
}
#[tokio::test]
async fn attendance_report_pages_preserve_counts_filters_and_teacher_scope() {
    let f = fixture("attendance_report_pages").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let own = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, own.id).await.unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        own.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let mut foreign = seed(
        &f,
        AttendanceKind::Arrival,
        date + chrono::Duration::days(1),
    );
    foreign.session.source_key = "other-room".into();
    foreign.session.id = Uuid::new_v4();
    foreign.session.teacher_ids = vec![Uuid::new_v4()];
    let admin = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_UPDATE_SCHOOL.into()],
    };
    sessions::ensure(&f.pool, &admin, foreign).await.unwrap();
    let full = reports::summaries(&f.pool, TERM, None, Some(TEACHER))
        .await
        .unwrap();
    let mut rows = vec![];
    for page_number in 1..=full.total {
        let page = report(&f.pool, &f.actor, report_query(None, page_number, 1))
            .await
            .unwrap();
        assert_eq!(page.total, full.total);
        assert_eq!(page.summaries.len(), 1);
        rows.extend(page.summaries);
    }
    assert_eq!(
        serde_json::to_value(rows).unwrap(),
        serde_json::to_value(full.summaries).unwrap()
    );
    let empty = report(&f.pool, &f.actor, report_query(None, 100, 1))
        .await
        .unwrap();
    assert!(empty.summaries.is_empty());
    assert_eq!(empty.total, full.total);
    let mut filtered = report_query(None, 1, 100);
    filtered.category = Some("school".into());
    let school = report(&f.pool, &f.actor, filtered.clone()).await.unwrap();
    assert_eq!(school.total, 2);
    assert!(school.summaries.iter().all(|row| row.expected == 1));
    filtered.search = "%".into();
    assert_eq!(report(&f.pool, &f.actor, filtered).await.unwrap().total, 0);
    assert!(report(&f.pool, &f.actor, report_query(None, 0, 1))
        .await
        .is_err());
    assert!(report(&f.pool, &f.actor, report_query(None, 1, 101))
        .await
        .is_err());
    let outsider = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: vec![codes::ATTENDANCE_READ_ASSIGNED.into()],
    };
    assert_eq!(
        report(&f.pool, &outsider, report_query(None, 1, 50))
            .await
            .unwrap()
            .total,
        0
    );
    assert!(matches!(
        report(&f.pool, &outsider, report_query(Some(STUDENT), 1, 50)).await,
        Err(AppError::Forbidden(_))
    ));
}
#[tokio::test]
async fn attendance_parent_migration_repairs_missing_roles_and_preserves_role_history() {
    let f = fixture_at("attendance_parent_role", 101).await;
    assert!(!sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM roles WHERE code='PARENT')"
    )
    .fetch_one(&f.pool)
    .await
    .unwrap());
    let mut parents = vec![];
    for index in 0..3 {
        let parent = Uuid::new_v4();
        sqlx::query("INSERT INTO users(id,username,password_hash,first_name,last_name,user_type,status) VALUES($1,$2,'not-a-login','Parent','Fixture','parent',$3)")
            .bind(parent).bind(format!("parent-{parent}" )).bind(if index == 2 { "inactive" } else { "active" }).execute(&f.pool).await.unwrap();
        sqlx::query("INSERT INTO student_parents(student_user_id,parent_user_id,relationship) VALUES($1,$2,'parent')").bind(STUDENT).bind(parent).execute(&f.pool).await.unwrap();
        parents.push(parent);
    }
    let custom = Uuid::new_v4();
    sqlx::query("INSERT INTO roles(id,code,name,user_type) VALUES($1,'CUSTOM_PARENT','Custom parent','parent')").bind(custom).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO user_roles(user_id,role_id,started_at,ended_at) VALUES($1,$2,CURRENT_DATE-2,CURRENT_DATE-1)").bind(parents[1]).bind(custom).execute(&f.pool).await.unwrap();
    async fn role_history(pool: &PgPool, parents: &[Uuid]) -> serde_json::Value {
        sqlx::query_scalar(
            "SELECT COALESCE(jsonb_agg(jsonb_build_object('id',id,'userId',user_id,
                'roleId',role_id,'isPrimary',is_primary,'startedAt',started_at,
                'endedAt',ended_at) ORDER BY id),'[]'::jsonb)
             FROM user_roles WHERE user_id=ANY($1)",
        )
        .bind(parents)
        .fetch_one(pool)
        .await
        .unwrap()
    }
    let ended_history = role_history(&f.pool, &parents[1..2]).await;
    apply_migrations_through(&f.pool, 102).await.unwrap();
    let default_role: Uuid = sqlx::query_scalar(
        "SELECT id FROM roles WHERE code='PARENT' AND user_type='parent' AND is_active",
    )
    .fetch_one(&f.pool)
    .await
    .unwrap();
    let granted = role_history(&f.pool, &parents[..1]).await;
    assert_eq!(granted.as_array().unwrap().len(), 1);
    assert_eq!(granted[0]["roleId"], serde_json::json!(default_role));
    assert!(sqlx::query_scalar::<_,bool>("SELECT is_primary AND started_at<=CURRENT_DATE AND ended_at IS NULL FROM user_roles WHERE user_id=$1 AND role_id=$2")
        .bind(parents[0]).bind(default_role).fetch_one(&f.pool).await.unwrap());
    assert!(sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM role_permissions grant_row JOIN permissions permission ON permission.id=grant_row.permission_id WHERE grant_row.role_id=$1 AND permission.code='attendance.read.own')")
        .bind(default_role).fetch_one(&f.pool).await.unwrap());
    assert_eq!(role_history(&f.pool, &parents[1..2]).await, ended_history);
    for parent in &parents[1..] {
        assert!(!sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM user_roles ur JOIN roles r ON r.id=ur.role_id WHERE ur.user_id=$1 AND r.code='PARENT')").bind(parent).fetch_one(&f.pool).await.unwrap());
    }
    apply_migrations_through(&f.pool, 108).await.unwrap();
    let historical_assignments = role_history(&f.pool, &parents).await;
    assert_eq!(role_history(&f.pool, &parents[1..2]).await, ended_history);
    // Current reporting requires later schema; the canonical runner owns the 149 transition.
    school_migrations::run_tenant_migrations(&f.pool)
        .await
        .expect("the canonical upgrade preserves the repaired parent-role history");
    assert_eq!(
        role_history(&f.pool, &parents).await,
        historical_assignments
    );
    let cache = school_authorization::PermissionCache::new();
    let actor = school_authorization::load_actor_context(parents[0], "fixture", &f.pool, &cache)
        .await
        .unwrap();
    assert!(actor.has_permission(codes::ATTENDANCE_READ_OWN));
    report(&f.pool, &actor, report_query(Some(STUDENT), 1, 50))
        .await
        .expect("the repaired parent role can report its own child on the current schema");
    assert!(matches!(
        report(
            &f.pool,
            &actor,
            report_query(Some(f.students[1].student_id), 1, 50)
        )
        .await,
        Err(AppError::Forbidden(_))
    ));
}

#[tokio::test]
async fn attendance_enrollment_metadata_is_scoped_and_withdrawal_reconciles_it() {
    let f = fixture("attendance_enrollment_metadata").await;
    sqlx::query("INSERT INTO homeroom_advisors (homeroom_id,user_id,role) SELECT p.homeroom_id,$1,'primary' FROM homeroom_placements p JOIN student_academic_years y ON y.id=p.student_academic_year_id JOIN academic_terms t ON t.academic_year_id=y.academic_year_id WHERE y.student_id=$2 AND t.id=$3 AND p.status='current'")
        .bind(TEACHER)
        .bind(STUDENT)
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![
                FaceDescriptor {
                    values: vec![0.01; 128]
                };
                3
            ],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let scoped = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_ENROLL_ASSIGNED.into()],
    };
    let rows = face_enrollments(&f.pool, &scoped, TERM).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].student_id, STUDENT);
    let wire = serde_json::to_value(&rows).unwrap();
    assert!(wire[0].get("descriptors").is_none());
    assert!(wire[0].get("model").is_none());
    let outsider = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: scoped.permissions.clone(),
    };
    assert!(face_enrollments(&f.pool, &outsider, TERM)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        face_enrollments(&f.pool, &f.actor, TERM).await,
        Err(AppError::Forbidden(_))
    ));
    let school = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_ENROLL_SCHOOL.into()],
    };
    assert_eq!(
        face_enrollments(&f.pool, &school, TERM)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("UPDATE users SET status='inactive' WHERE id=$1")
        .bind(STUDENT)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(face_enrollments(&f.pool, &school, TERM)
        .await
        .unwrap()
        .is_empty());
    sqlx::query("UPDATE users SET status='active' WHERE id=$1")
        .bind(STUDENT)
        .execute(&f.pool)
        .await
        .unwrap();
    faces::remove(&f.pool, TEACHER, STUDENT).await.unwrap();
    assert!(face_enrollments(&f.pool, &scoped, TERM)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn attendance_navigation_migration_repairs_only_generated_default_names() {
    let f = fixture_at("attendance_navigation_names", 102).await;
    sqlx::query("INSERT INTO menu_groups(code,name) VALUES('academic_delivery','academic_delivery') ON CONFLICT(code) DO UPDATE SET name='academic_delivery'").execute(&f.pool).await.unwrap();
    apply_migrations_through(&f.pool, 103).await.unwrap();
    let name: String =
        sqlx::query_scalar("SELECT name FROM menu_groups WHERE code='academic_delivery'")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(name, "งานจัดการเรียนการสอน");
    sqlx::query("UPDATE menu_groups SET name='งานสอนของโรงเรียน' WHERE code='academic_delivery'")
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../migrations/103_attendance_navigation_labels.sql"
    ))
    .execute(&f.pool)
    .await
    .unwrap();
    let name: String =
        sqlx::query_scalar("SELECT name FROM menu_groups WHERE code='academic_delivery'")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(name, "งานสอนของโรงเรียน");
}

fn session_context(s: &AttendanceSession) -> OpenAttendanceSession {
    OpenAttendanceSession {
        academic_term_id: s.academic_term_id,
        date: s.date,
        kind: s.kind,
        source_key: s.source_key.clone(),
    }
}

#[tokio::test]
async fn attendance_sparse_first_save_additions_corrections_and_stale_roster_are_atomic() {
    let f = fixture("attendance_sparse_first_save").await;
    sqlx::query("UPDATE users SET title='เด็กชาย',first_name='ทดสอบ',last_name='ระบบ' WHERE id=$1")
        .bind(STUDENT)
        .execute(&f.pool)
        .await
        .unwrap();
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let mut source = seed(&f, AttendanceKind::Arrival, date);
    source.session.roster = source.students.clone();
    source.session = sessions::with_token(&f.pool, source.session).await.unwrap();
    let preview = sessions::detail_unchecked(&f.pool, source.session.clone())
        .await
        .unwrap();
    assert_eq!(
        preview
            .students
            .iter()
            .find(|s| s.student_id == STUDENT)
            .unwrap()
            .display_name,
        "เด็กชายทดสอบ ระบบ"
    );
    let mut stale_source = source.clone();
    stale_source.students.pop();
    stale_source.session.roster = stale_source.students.clone();
    assert!(matches!(
        sessions::save_with_seed(
            &f.pool,
            &f.actor,
            source.session.id,
            save_payload(&preview, STUDENT, AttendanceResult::Present),
            Some(stale_source)
        )
        .await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    let first = sessions::save_with_seed(
        &f.pool,
        &f.actor,
        source.session.id,
        save_payload(&preview, STUDENT, AttendanceResult::Present),
        Some(source.clone()),
    )
    .await
    .unwrap();
    assert_eq!(
        first
            .students
            .iter()
            .filter(|s| s.result == AttendanceResult::Unchecked && s.row_version == 0)
            .count(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    assert!(matches!(
        sessions::save_with_seed(
            &f.pool,
            &f.actor,
            source.session.id,
            save_payload(&preview, STUDENT, AttendanceResult::Present),
            Some(source)
        )
        .await,
        Err(AppError::Conflict(_))
    ));
    let unchanged = sessions::save(
        &f.pool,
        &f.actor,
        first.session.id,
        save_payload(&first, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    assert_eq!(unchanged.session.row_version, first.session.row_version);
    let second = f.students[1].student_id;
    let mut addition = save_payload(&first, second, AttendanceResult::SickLeave);
    addition.reason.clear();
    let added = sessions::save(&f.pool, &f.actor, first.session.id, addition)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        2
    );
    let mut correction = save_payload(&added, STUDENT, AttendanceResult::Absent);
    correction.reason.clear();
    assert!(
        sessions::save(&f.pool, &f.actor, first.session.id, correction.clone())
            .await
            .is_err()
    );
    assert_eq!(
        sessions::get(&f.pool, first.session.id)
            .await
            .unwrap()
            .row_version,
        added.session.row_version
    );
    correction.reason = "ตรวจสอบกับครูผู้รับผิดชอบ".into();
    let corrected = sessions::save(&f.pool, &f.actor, first.session.id, correction)
        .await
        .unwrap();
    assert_eq!(
        corrected
            .students
            .iter()
            .find(|s| s.student_id == STUDENT)
            .unwrap()
            .result,
        AttendanceResult::Absent
    );
    assert!(sessions::save(
        &f.pool,
        &f.actor,
        first.session.id,
        save_payload(&corrected, STUDENT, AttendanceResult::Unchecked)
    )
    .await
    .is_err());
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM audit_logs WHERE entity_type='attendance' AND old_values IS NOT NULL AND new_values IS NOT NULL").fetch_one(&f.pool).await.unwrap(),3);
}

#[tokio::test]
async fn attendance_reset_is_scoped_reconciled_and_invalidates_old_requests() {
    let f = fixture("attendance_scoped_reset").await;
    let other = fixture("attendance_reset_other_tenant").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let other_round = sessions::ensure(
        &other.pool,
        &other.actor,
        seed(&other, AttendanceKind::Arrival, date),
    )
    .await
    .unwrap();
    let other_detail = sessions::detail(&other.pool, &other.actor, other_round.id)
        .await
        .unwrap();
    sessions::save(
        &other.pool,
        &other.actor,
        other_round.id,
        save_payload(&other_detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let seed = seed(&f, AttendanceKind::Arrival, date);
    let mut virtual_session = seed.session.clone();
    virtual_session.roster = seed.students.clone();
    let preview = sessions::detail_unchecked(
        &f.pool,
        sessions::with_token(&f.pool, virtual_session)
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let saved = sessions::save_with_seed(
        &f.pool,
        &f.actor,
        preview.session.id,
        save_payload(&preview, STUDENT, AttendanceResult::Present),
        Some(seed.clone()),
    )
    .await
    .unwrap();
    let pending = school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap();
    assert!(school_notifications::dispatch::consume(
        &f.pool,
        &pending[0],
        &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY
    )
    .await
    .unwrap()
    .is_some());
    let owned_notice = pending[0].notification_id;
    let evidence = evidence_file(&f.pool, STUDENT).await;
    let unrelated_file = evidence_file(&f.pool, STUDENT).await;
    sqlx::query("UPDATE files SET purpose_code='profile_avatar' WHERE id=$1")
        .bind(unrelated_file)
        .execute(&f.pool)
        .await
        .unwrap();
    let unrelated_notice:Uuid=sqlx::query_scalar("INSERT INTO notifications(user_id,title,message,type) VALUES($1,'อื่น','fixture','info') RETURNING id").bind(TEACHER).fetch_one(&f.pool).await.unwrap();
    let before_users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let mut request = ResetAttendanceModule {
        generation: impact.generation,
        token: impact.token.clone(),
        reason: "เริ่มใช้โมดูลใหม่".into(),
    };
    sqlx::query("UPDATE attendance_records SET result='late' WHERE session_id=$1")
        .bind(saved.session.id)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(matches!(
        super::reset(&f.pool, TEACHER, request.clone()).await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(reports::impact(&f.pool, TERM).await.unwrap().records, 1);
    let current = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    request.token = current.token;
    // A provider failure must roll back both the notice deletion and the reset.
    sqlx::raw_sql("CREATE FUNCTION reject_reset_file() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'fixture_delete_failure'; END $$; CREATE TRIGGER reject_reset_file BEFORE UPDATE ON file_versions FOR EACH ROW EXECUTE FUNCTION reject_reset_file();")
        .execute(&f.pool).await.unwrap();
    assert!(matches!(
        super::reset(&f.pool, TEACHER, request.clone()).await,
        Err(AppError::ServiceUnavailable(_))
    ));
    assert_eq!(reports::impact(&f.pool, TERM).await.unwrap().records, 1);
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM notifications WHERE id=$1)"
    )
    .bind(owned_notice)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    assert_eq!(
        sessions::module_generation(&f.pool).await.unwrap(),
        impact.generation
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT lifecycle_status FROM files WHERE id=$1")
            .bind(evidence)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "ready"
    );
    sqlx::raw_sql(
        "DROP TRIGGER reject_reset_file ON file_versions; DROP FUNCTION reject_reset_file();",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    let reset = super::reset(&f.pool, TEACHER, request.clone())
        .await
        .unwrap();
    assert_eq!(reset.prepared_deletes.len(), 1);
    let reset = reset.impact;
    assert!(reset.counts.iter().all(|r| r.count == 0));
    assert_eq!(reports::impact(&other.pool, TERM).await.unwrap().records, 1);
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT lifecycle_status FROM files WHERE id=$1")
            .bind(unrelated_file)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "ready"
    );
    assert_ne!(reset.generation, impact.generation);
    assert_eq!(
        reset.coverage_start,
        Utc::now()
            .with_timezone(&chrono_tz::Asia::Bangkok)
            .date_naive()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        before_users
    );
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM notifications WHERE id=$1)"
    )
    .bind(unrelated_notice)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT lifecycle_status FROM files WHERE id=$1")
            .bind(evidence)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "delete_requested"
    );
    assert!(sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM file_operations WHERE file_id=$1 AND operation_type='delete_object')").bind(evidence).fetch_one(&f.pool).await.unwrap());
    assert!(!sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM notifications WHERE id=$1)"
    )
    .bind(owned_notice)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    for notice in pending {
        assert!(school_notifications::dispatch::consume(
            &f.pool,
            &notice,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY
        )
        .await
        .unwrap()
        .is_none());
    }
    assert!(matches!(
        sessions::save_with_seed(
            &f.pool,
            &f.actor,
            preview.session.id,
            save_payload(&preview, STUDENT, AttendanceResult::Present),
            Some(seed)
        )
        .await,
        Err(AppError::Conflict(_))
    ));
    assert!(matches!(
        super::reset(&f.pool, TEACHER, request).await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_migration_preserves_explicit_legacy_ceremony_facts_and_retries() {
    let pool = prepare_core_fixture_through("attendance_legacy_sparse_migration", 103).await;
    let session = Uuid::new_v4();
    sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,start_time,end_time,saved_by) VALUES($1,$2,'2025-10-09','flag','legacy','ceremony',$3,'08:00','08:15',$4)").bind(session).bind(TERM).bind(vec![TEACHER]).bind(TEACHER).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,class_number,result,origin,note,row_version) SELECT $1,$2,id,11,'present','teacher','preserved',7 FROM student_academic_years WHERE student_id=$2 AND academic_year_id=(SELECT academic_year_id FROM academic_terms WHERE id=$3)").bind(session).bind(STUDENT).bind(TERM).execute(&pool).await.unwrap();
    apply_migrations_through(&pool, 105).await.unwrap();
    apply_migrations_through(&pool, 105).await.unwrap();
    let migrated = sessions::get(&pool, session).await.unwrap();
    assert_eq!(migrated.kind, AttendanceKind::Special);
    assert_eq!(migrated.roster.len(), 1);
    assert_eq!(migrated.roster[0].class_number, Some(11));
    let fact: (String, String, String, i64) = sqlx::query_as(
        "SELECT result,origin,note,row_version FROM attendance_records WHERE session_id=$1",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        fact,
        ("present".into(), "teacher".into(), "preserved".into(), 7)
    );
    apply_migrations_through(&pool, 108).await.unwrap();
    // The current reader uses explicit dates materialized from preserved legacy counting rules.
    apply_migrations_through(&pool, school_migrations::latest_migration_version())
        .await
        .unwrap();
    let report = reports::summaries(&pool, TERM, Some(STUDENT), None)
        .await
        .unwrap();
    assert_eq!(report.summaries.len(), 1);
    assert_eq!(report.summaries[0].category, "special");
    assert_eq!(report.summaries[0].present, 1);
}

#[tokio::test]
async fn attendance_first_scan_and_virtual_cancellation_create_no_placeholder_results() {
    let f = fixture("attendance_virtual_scan_cancel").await;
    let date = Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true) ON CONFLICT(academic_term_id,date) DO UPDATE SET counted=EXCLUDED.counted")
        .bind(TERM).bind(date).execute(&f.pool).await.unwrap();
    let descriptor = FaceDescriptor {
        values: vec![0.01; 128],
    };
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![descriptor.clone(); 2],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let device = specials::save_device(
        &f.pool,
        TEACHER,
        Uuid::new_v4(),
        SaveAttendanceDevice {
            name: "fixture".into(),
            enabled: true,
            operator_id: TEACHER,
        },
    )
    .await
    .unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let mut virtual_session = source.session.clone();
    virtual_session.roster = source.students.clone();
    let virtual_session = sessions::with_token(&f.pool, virtual_session)
        .await
        .unwrap();
    let scan = AttendanceScan {
        event_id: Uuid::new_v4(),
        device_id: device.id,
        session_id: virtual_session.id,
        session: session_context(&virtual_session),
        roster_token: virtual_session.roster_token.clone(),
        student_id: STUDENT,
        descriptor,
        evidence_file_id: evidence_file(&f.pool, STUDENT).await,
        captured_at: Utc::now(),
    };
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    let cache_key = Uuid::new_v4().to_string();
    assert!(
        !faces::scan_with_seed_and_cached_gallery(
            &f.pool,
            &cache_key,
            &f.actor,
            scan.clone(),
            Some(source)
        )
        .await
        .unwrap()
        .duplicate
    );
    assert!(
        faces::scan_with_seed_and_cached_gallery(&f.pool, &cache_key, &f.actor, scan, None)
            .await
            .unwrap()
            .duplicate
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    let detail = sessions::detail(&f.pool, &f.actor, virtual_session.id)
        .await
        .unwrap();
    assert_eq!(
        detail
            .students
            .iter()
            .filter(|s| s.result == AttendanceResult::Unchecked && s.row_version == 0)
            .count(),
        1
    );
    // The current board supplies lessons from the migration cutover (today) onward;
    // earlier dates keep only saved lesson facts. Use the fixture's next Monday.
    let lesson_date = (0..7)
        .map(|offset| date + chrono::Duration::days(offset))
        .find(|day| chrono::Datelike::weekday(day) == chrono::Weekday::Mon)
        .unwrap();
    let mut cancelled_seed = seeds(&f.pool, TERM, lesson_date)
        .await
        .unwrap()
        .into_iter()
        .find(|seed| {
            seed.session.kind == AttendanceKind::Lesson
                && seed.session.teacher_ids.contains(&TEACHER)
        })
        .expect("fixture provides a real published Monday lesson");
    assert_eq!(cancelled_seed.session.academic_term_id, TERM);
    assert_eq!(cancelled_seed.session.date, lesson_date);
    assert!(cancelled_seed.session.learning_group_id.is_some());
    assert!(cancelled_seed.session.offering_id.is_some());
    cancelled_seed.session.roster = cancelled_seed.students.clone();
    let preview = sessions::with_token(&f.pool, cancelled_seed.session.clone())
        .await
        .unwrap();
    let cancelled = sessions::cancel_with_seed(
        &f.pool,
        &f.actor,
        preview.id,
        AttendanceCancellation {
            session: session_context(&preview),
            roster_token: preview.roster_token,
            row_version: 0,
            cancelled: true,
            reason: "งดรอบ".into(),
        },
        Some(cancelled_seed),
    )
    .await
    .unwrap();
    assert!(cancelled.session.cancelled);
    assert_eq!(cancelled.session.source_key, preview.source_key);
    let restored = sessions::cancel(
        &f.pool,
        &f.actor,
        cancelled.session.id,
        AttendanceCancellation {
            session: session_context(&cancelled.session),
            roster_token: cancelled.session.roster_token,
            row_version: cancelled.session.row_version,
            cancelled: false,
            reason: "คืนรอบ".into(),
        },
    )
    .await
    .unwrap();
    assert!(!restored.session.cancelled);
    assert_eq!(restored.session.source_key, preview.source_key);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
}

#[tokio::test]
async fn attendance_migration_refuses_roster_drift_and_fact_corruption() {
    for corrupt_fact in [false, true] {
        let f = fixture_at(
            if corrupt_fact {
                "attendance_fact_corruption"
            } else {
                "attendance_roster_drift"
            },
            103,
        )
        .await;
        let session = Uuid::new_v4();
        sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,start_time,end_time) VALUES($1,$2,'2025-10-09','flag','legacy','ceremony',$3,'08:00','08:15')").bind(session).bind(TERM).bind(vec![TEACHER]).execute(&f.pool).await.unwrap();
        sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result,note) VALUES($1,$2,$3,'present','preserved')").bind(session).bind(STUDENT).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
        apply_migrations_through(&f.pool, 104).await.unwrap();
        let trigger = if corrupt_fact {
            "CREATE FUNCTION corrupt_fixture() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW.note='corrupted'; RETURN NEW; END $$; CREATE TRIGGER corrupt_fixture BEFORE UPDATE ON attendance_records FOR EACH ROW EXECUTE FUNCTION corrupt_fixture();"
        } else {
            "CREATE FUNCTION corrupt_fixture() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW.roster='[]'::jsonb; RETURN NEW; END $$; CREATE TRIGGER corrupt_fixture BEFORE UPDATE ON attendance_sessions FOR EACH ROW EXECUTE FUNCTION corrupt_fixture();"
        };
        sqlx::raw_sql(trigger).execute(&f.pool).await.unwrap();
        let error = apply_migrations_through(&f.pool, 105)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(if corrupt_fact {
                "ATTENDANCE_FACT_PRESERVATION_FAILED"
            } else {
                "ATTENDANCE_ROSTER_RECONCILIATION_FAILED"
            }),
            "{error}"
        );
        assert_eq!(sqlx::query_as::<_,(String,String)>("SELECT s.kind,r.note FROM attendance_sessions s JOIN attendance_records r ON r.session_id=s.id WHERE s.id=$1").bind(session).fetch_one(&f.pool).await.unwrap(),("flag".into(),"preserved".into()));
        assert!(sqlx::query_scalar::<_, bool>(
            "SELECT to_regclass('attendance_calendar_snapshots') IS NOT NULL"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap());
    }
}

#[tokio::test]
async fn attendance_expand_refuses_oversized_legacy_roster_without_partial_schema() {
    let f = fixture_at("attendance_oversized_legacy_roster", 103).await;
    let session = Uuid::new_v4();
    sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,start_time,end_time) VALUES($1,$2,'2025-10-09','arrival','legacy','fixture',$3,'08:00','08:00')").bind(session).bind(TERM).bind(vec![TEACHER]).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO users(id,email,username,password_hash,first_name,last_name,user_type,status) SELECT uuid_generate_v5($1,'student-'||g),$1::text||'-'||g||'@example.invalid',$1::text||'-'||g,'fixture-not-a-login','fixture','student','student','active' FROM generate_series(1,2001) g")
        .bind(session).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO student_academic_years(id,student_id,academic_year_id,grade_level_id,study_program_id,status) SELECT uuid_generate_v5($1,'year-'||g),uuid_generate_v5($1,'student-'||g),y.academic_year_id,y.grade_level_id,y.study_program_id,'active' FROM student_academic_years y CROSS JOIN generate_series(1,2001) g WHERE y.id=$2")
        .bind(session).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result) SELECT $1,uuid_generate_v5($1,'student-'||g),uuid_generate_v5($1,'year-'||g),'unchecked' FROM generate_series(1,2001) g")
        .bind(session).execute(&f.pool).await.unwrap();
    let error = apply_migrations_through(&f.pool, 104)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("ATTENDANCE_ROSTER_TOO_LARGE"), "{error}");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        2001
    );
    assert!(
        sqlx::query_scalar::<_, bool>("SELECT to_regclass('attendance_module_state') IS NULL")
            .fetch_one(&f.pool)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn attendance_virtual_coverage_and_history_remain_read_only_and_archive_exactly() {
    let f = fixture("attendance_virtual_coverage").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let school = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_UPDATE_SCHOOL.into()],
    };
    let before = report(&f.pool, &school, report_query(Some(STUDENT), 1, 100))
        .await
        .unwrap();
    assert!(before
        .summaries
        .iter()
        .any(|r| r.category == "school" && r.unchecked > 0));
    assert!(before
        .summaries
        .iter()
        .all(|r| r.absent == 0 && r.present == 0 && r.expected == r.unchecked));
    let own = ActorContext {
        user_id: STUDENT,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    let history = history(
        &f.pool,
        &own,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: date,
            end: date,
        },
    )
    .await
    .unwrap();
    assert!(!history.is_empty());
    assert!(history
        .iter()
        .all(|r| r.result == AttendanceResult::Unchecked));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    let workspace = workspace(
        &f.pool,
        &school,
        AttendanceQuery {
            academic_term_id: TERM,
            date,
        },
    )
    .await
    .unwrap();
    let round = workspace
        .sessions
        .iter()
        .find(|r| r.kind == AttendanceKind::Arrival)
        .unwrap();
    let preview = open(&f.pool, &school, session_context(round))
        .await
        .unwrap();
    let checked = preview.students.first().unwrap().student_id;
    let saved = save(
        &f.pool,
        &school,
        preview.session.id,
        save_payload(&preview, checked, AttendanceResult::Present),
    )
    .await
    .unwrap();
    assert!(saved
        .students
        .iter()
        .any(|r| r.result == AttendanceResult::Present));
    let after = report(&f.pool, &school, report_query(Some(STUDENT), 1, 100))
        .await
        .unwrap();
    assert_eq!(
        before.summaries.iter().map(|r| r.expected).sum::<i64>(),
        after.summaries.iter().map(|r| r.expected).sum::<i64>()
    );
    // Moving the pupil after today's first check cannot count another school day.
    let new_room = Uuid::new_v4();
    sqlx::query("INSERT INTO homerooms(id,code,name,academic_year_id,grade_level_id,room_number,study_program_id,capacity,is_active) SELECT $1,'ATT-NEW','ห้องใหม่',academic_year_id,grade_level_id,'ATT-NEW',study_program_id,40,true FROM homerooms WHERE id=$2")
        .bind(new_room).bind(saved.session.homeroom_id.unwrap()).execute(&f.pool).await.unwrap();
    sqlx::query("UPDATE homeroom_placements SET status='ended',end_date=$1 WHERE student_academic_year_id=$2 AND status='current'")
        .bind(date).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO homeroom_placements(id,student_academic_year_id,academic_year_id,homeroom_id,start_date,status,enrollment_type,class_number) SELECT gen_random_uuid(),id,academic_year_id,$1,$2,'current','regular',11 FROM student_academic_years WHERE id=$3")
        .bind(new_room).bind(date).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    let moved = report(&f.pool, &school, report_query(Some(STUDENT), 1, 100))
        .await
        .unwrap();
    assert_eq!(
        after
            .summaries
            .iter()
            .filter(|r| r.category == "school")
            .map(|r| r.expected)
            .sum::<i64>(),
        moved
            .summaries
            .iter()
            .filter(|r| r.category == "school")
            .map(|r| r.expected)
            .sum::<i64>()
    );
    let epoch = sessions::module_generation(&f.pool).await.unwrap();
    let mut tx = school_tenancy::TenantPool::begin_observed(&f.pool, "test.attendance_digest")
        .await
        .unwrap();
    school_attendance::services::lock_term(&mut tx, TERM, false, true)
        .await
        .unwrap();
    let expected = projection::expected(&mut *tx, TERM, Some((date, date)))
        .await
        .unwrap();
    notifications::queue_digest_in_transaction(
        tx,
        TERM,
        date,
        NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
        epoch,
        &expected,
    )
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_sessions")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    for n in school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap()
    {
        school_notifications::dispatch::consume(
            &f.pool,
            &n,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
    }
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    let before_archive = report(&f.pool, &school, report_query(Some(STUDENT), 1, 100))
        .await
        .unwrap();
    let impact = reports::impact(&f.pool, TERM).await.unwrap();
    drain_score_changes(&f.pool).await;
    purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: impact.records,
            reason: "archive coverage".into(),
        },
    )
    .await
    .unwrap();
    let archived = report(&f.pool, &school, report_query(Some(STUDENT), 1, 100))
        .await
        .unwrap();
    assert!(archived.archived);
    assert_eq!(before_archive.summaries, archived.summaries);
}

#[tokio::test]
async fn attendance_guarded_reads_digest_and_archive_work_with_one_connection() {
    let f = fixture("attendance_one_connection").await;
    sqlx::query("UPDATE academic_terms SET school_days='MON,TUE,WED,THU,FRI,SAT' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_settings WHERE academic_term_id=$1"
        )
        .bind(TERM)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        0
    );
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let options = (*f.pool.connect_options())
        .clone()
        .options([("search_path", format!("{schema},public"))]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_with(options)
        .await
        .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    // More callers than pool slots must queue without pinning another connection.
    let reads = (0..8).map(|_| report(&pool, &actor, report_query(Some(STUDENT), 1, 100)));
    for result in tokio::time::timeout(
        std::time::Duration::from_secs(15),
        futures::future::join_all(reads),
    )
    .await
    .unwrap()
    {
        assert!(!result.unwrap().summaries.is_empty());
    }
    let own = ActorContext {
        user_id: STUDENT,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    assert!(!history(
        &pool,
        &own,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: date,
            end: date
        }
    )
    .await
    .unwrap()
    .is_empty());
    let mut tx = school_tenancy::TenantPool::begin_observed(&pool, "test.attendance_digest")
        .await
        .unwrap();
    school_attendance::services::lock_term(&mut tx, TERM, false, true)
        .await
        .unwrap();
    let epoch = sessions::module_generation_in_tx(&mut tx).await.unwrap();
    let expected = projection::expected(&mut *tx, TERM, Some((date, date)))
        .await
        .unwrap();
    notifications::queue_digest_in_transaction(
        tx,
        TERM,
        date,
        NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
        epoch,
        &expected,
    )
    .await
    .unwrap();
    for notice in school_notifications::dispatch::pending(&pool)
        .await
        .unwrap()
    {
        school_notifications::dispatch::consume(
            &pool,
            &notice,
            &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY,
        )
        .await
        .unwrap();
    }
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&pool)
        .await
        .unwrap();
    let result = purge(
        &pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: 0,
            reason: "archive fixture".into(),
        },
    )
    .await
    .unwrap();
    assert!(result.archived);
    let snapshot: sqlx::types::Json<AttendanceConfiguration> = sqlx::query_scalar(
        "SELECT settings_snapshot FROM attendance_term_archives WHERE academic_term_id=$1",
    )
    .bind(TERM)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(snapshot.0.weekdays, vec![1, 2, 3, 4, 5, 6]);
    // Replaying the accepted archive keeps the original configuration snapshot.
    purge(
        &pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: 0,
            reason: "archive replay fixture".into(),
        },
    )
    .await
    .unwrap();
    let replay: sqlx::types::Json<AttendanceConfiguration> = sqlx::query_scalar(
        "SELECT settings_snapshot FROM attendance_term_archives WHERE academic_term_id=$1",
    )
    .bind(TERM)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        serde_json::to_value(replay).unwrap(),
        serde_json::to_value(snapshot).unwrap()
    );
    assert!(
        report(&pool, &actor, report_query(Some(STUDENT), 1, 100))
            .await
            .unwrap()
            .archived
    );
}

#[tokio::test]
async fn attendance_migration_refuses_unchecked_capture_and_rolls_back_before_cleanup() {
    let f = fixture_at("attendance_unmappable_capture", 103).await;
    let session = Uuid::new_v4();
    sqlx::query("INSERT INTO attendance_sessions(id,academic_term_id,date,kind,source_key,title,teacher_ids,start_time,end_time) VALUES($1,$2,'2025-10-09','flag','legacy','ceremony',$3,'08:00','08:15')").bind(session).bind(TERM).bind(vec![TEACHER]).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result) VALUES($1,$2,$3,'unchecked')").bind(session).bind(STUDENT).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    let file = evidence_file(&f.pool, STUDENT).await;
    let device = specials::save_device(
        &f.pool,
        TEACHER,
        Uuid::new_v4(),
        SaveAttendanceDevice {
            name: "fixture".into(),
            enabled: true,
            operator_id: TEACHER,
        },
    )
    .await
    .unwrap();
    sqlx::query("INSERT INTO attendance_scan_events(id,session_id,student_id,device_id,evidence_file_id,captured_at) VALUES(gen_random_uuid(),$1,$2,$3,$4,now())").bind(session).bind(STUDENT).bind(device.id).bind(file).execute(&f.pool).await.unwrap();
    let failure = apply_migrations_through(&f.pool, 105)
        .await
        .unwrap_err()
        .to_string();
    assert!(failure.contains("ATTENDANCE_UNCHECKED_CAPTURE_UNMAPPABLE"));
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT kind FROM attendance_sessions WHERE id=$1")
            .bind(session)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "flag"
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_records WHERE result='unchecked'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_scan_events")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT to_regclass('attendance_calendar_snapshots') IS NOT NULL"
    )
    .fetch_one(&f.pool)
    .await
    .unwrap());
}

#[tokio::test]
async fn attendance_migration_refuses_unresolved_special_participants() {
    let f = fixture_at("attendance_unmappable_special", 103).await;
    let template = Uuid::new_v4();
    sqlx::query("INSERT INTO attendance_special_templates(id,academic_term_id,definition,created_by) VALUES($1,$2,'{}'::jsonb,$3)").bind(template).bind(TERM).bind(TEACHER).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_special_rounds(template_id,date) VALUES($1,'2025-10-09')")
        .bind(template)
        .execute(&f.pool)
        .await
        .unwrap();
    let failure = apply_migrations_through(&f.pool, 105)
        .await
        .unwrap_err()
        .to_string();
    assert!(failure.contains("ATTENDANCE_SPECIAL_PARTICIPANTS_UNMAPPABLE"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_special_rounds")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        1
    );
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT to_regclass('attendance_calendar_snapshots') IS NOT NULL"
    )
    .fetch_one(&f.pool)
    .await
    .unwrap());
}

#[tokio::test]
async fn attendance_migration_refuses_ambiguous_archived_ceremony_scopes() {
    let f = fixture_at("attendance_unmappable_archive", 103).await;
    for scope in ["one", "two"] {
        sqlx::query("INSERT INTO attendance_term_summaries(academic_term_id,student_id,category,scope_key,scope_label,present,late,absent,leave,activity,unchecked,expected) VALUES($1,$2,'flag',$3,'legacy',1,0,0,0,0,0,1)").bind(TERM).bind(STUDENT).bind(scope).execute(&f.pool).await.unwrap();
    }
    let failure = apply_migrations_through(&f.pool, 105)
        .await
        .unwrap_err()
        .to_string();
    assert!(failure.contains("ATTENDANCE_ARCHIVED_CEREMONY_SCOPE_UNMAPPABLE"));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_term_summaries WHERE category='flag'"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        2
    );
}

#[tokio::test]
async fn attendance_midnight_finalizer_preserves_checked_results_and_skips_excluded_rounds() {
    use chrono::TimeZone;
    use school_attendance::services::finalization as closing;
    let f = fixture("attendance_midnight_finalization").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET auto_finalize_from=$1,coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let arrival = seed(&f, AttendanceKind::Arrival, date);
    let arrival_session = sessions::ensure(&f.pool, &f.actor, arrival.clone())
        .await
        .unwrap();
    let arrival_detail = sessions::detail(&f.pool, &f.actor, arrival_session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        arrival_session.id,
        save_payload(&arrival_detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let lesson = seed(&f, AttendanceKind::Lesson, date);
    let mut excluded = seed(&f, AttendanceKind::Lesson, date);
    excluded.session.id = Uuid::now_v7();
    excluded.session.source_key = "excluded".into();
    excluded.session.count_override = Some(false);
    let mut cancelled = seed(&f, AttendanceKind::Lesson, date);
    cancelled.session.id = Uuid::now_v7();
    cancelled.session.source_key = "cancelled".into();
    accepted_historical_lesson(&f, lesson.clone()).await;
    accepted_historical_lesson(&f, excluded.clone()).await;
    let saved = accepted_historical_lesson(&f, cancelled.clone()).await;
    let detail = sessions::detail(&f.pool, &f.actor, saved.id).await.unwrap();
    sessions::cancel(
        &f.pool,
        &f.actor,
        saved.id,
        AttendanceCancellation {
            session: session_context(&detail.session),
            roster_token: detail.session.roster_token.clone(),
            row_version: detail.session.row_version,
            cancelled: true,
            reason: "round cancelled".into(),
        },
    )
    .await
    .unwrap();
    let seeds = vec![arrival, lesson, excluded, cancelled];
    let generation = sessions::module_generation(&f.pool).await.unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(closing::finalize_date_in_transaction(
        &mut tx,
        TERM,
        date,
        generation,
        &seeds,
        Utc.with_ymd_and_hms(2025, 10, 9, 16, 59, 59).unwrap()
    )
    .await
    .is_err());
    tx.rollback().await.unwrap();
    let now = Utc.with_ymd_and_hms(2025, 10, 9, 17, 0, 0).unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    let result =
        closing::finalize_date_in_transaction(&mut tx, TERM, date, generation, &seeds, now)
            .await
            .unwrap();
    assert_eq!(result.inserted_results, 3);
    tx.commit().await.unwrap();
    let facts: Vec<(String, String, Option<chrono::DateTime<Utc>>)> =
        sqlx::query_as("SELECT result,origin,processed_at FROM attendance_records ORDER BY result")
            .fetch_all(&f.pool)
            .await
            .unwrap();
    assert_eq!(facts.len(), 4);
    assert_eq!(
        facts
            .iter()
            .filter(|r| r.0 == "present" && r.1 == "teacher" && r.2.is_none())
            .count(),
        1
    );
    assert_eq!(
        facts
            .iter()
            .filter(|r| r.0 == "absent" && r.1 == "automatic" && r.2 == Some(now))
            .count(),
        3
    );
    let queued = school_attendance::services::score_changes::pending_on_connection(
        &mut *f.pool.acquire().await.unwrap(),
        100,
    )
    .await
    .unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(
        closing::finalize_date_in_transaction(
            &mut tx,
            TERM,
            date,
            generation,
            &seeds,
            now + chrono::Duration::days(2)
        )
        .await
        .unwrap()
        .already_completed
    );
    tx.commit().await.unwrap();
    let after = school_attendance::services::score_changes::pending_on_connection(
        &mut *f.pool.acquire().await.unwrap(),
        100,
    )
    .await
    .unwrap();
    assert_eq!(queued[0].row_version, after[0].row_version);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        4
    );
}

#[tokio::test]
async fn attendance_score_queue_revisions_survive_acknowledgement_and_corrections() {
    use school_attendance::services::score_changes as changes;
    let f = fixture("attendance_score_queue_revisions").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let saved = sessions::ensure(&f.pool, &f.actor, source).await.unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, saved.id).await.unwrap();
    let detail = sessions::save(
        &f.pool,
        &f.actor,
        saved.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let first = changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
        .await
        .unwrap()
        .remove(0);
    let mut tx = f.pool.begin().await.unwrap();
    assert!(changes::acknowledge(&mut tx, &first).await.unwrap());
    tx.commit().await.unwrap();
    let detail = sessions::save(
        &f.pool,
        &f.actor,
        saved.id,
        save_payload(&detail, STUDENT, AttendanceResult::SickLeave),
    )
    .await
    .unwrap();
    let second = changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
        .await
        .unwrap()
        .remove(0);
    assert!(second.row_version > first.row_version);
    let facts = changes::day_facts_on_connection(&mut *f.pool.acquire().await.unwrap(), TERM, date)
        .await
        .unwrap();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].result, AttendanceResult::SickLeave);
    assert_eq!(facts[0].source_key, "arrival");
    sessions::save(
        &f.pool,
        &f.actor,
        saved.id,
        save_payload(&detail, STUDENT, AttendanceResult::PersonalLeave),
    )
    .await
    .unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(!changes::acknowledge(&mut tx, &second).await.unwrap());
    tx.commit().await.unwrap();
    let third = changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
        .await
        .unwrap()
        .remove(0);
    assert!(third.row_version > second.row_version);
    let facts = changes::day_facts_on_connection(&mut *f.pool.acquire().await.unwrap(), TERM, date)
        .await
        .unwrap();
    assert_eq!(facts[0].result, AttendanceResult::PersonalLeave);
}

#[tokio::test]
async fn attendance_status_migration_refuses_unclassified_leave_without_modifying_facts() {
    let f = fixture_at("attendance_status_migration_guard", 107).await;
    let source = seed(
        &f,
        AttendanceKind::Arrival,
        NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
    );
    let saved = historical_session(&f, source).await;
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result,origin) VALUES($1,$2,$3,'leave','teacher')")
        .bind(saved.id).bind(STUDENT).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    let failure = apply_migrations_through(&f.pool, 108)
        .await
        .unwrap_err()
        .to_string();
    assert!(failure.contains("ATTENDANCE_UNCLASSIFIED_LEAVE"));
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT result FROM attendance_records")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        "leave"
    );
    sqlx::query("DELETE FROM attendance_records")
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO attendance_term_summaries(academic_term_id,student_id,category,scope_key,scope_label,present,late,absent,leave,activity,unchecked,expected) VALUES($1,$2,'school','','school',0,0,0,1,0,0,1)")
        .bind(TERM).bind(STUDENT).execute(&f.pool).await.unwrap();
    assert!(apply_migrations_through(&f.pool, 108)
        .await
        .unwrap_err()
        .to_string()
        .contains("ATTENDANCE_UNCLASSIFIED_LEAVE"));
    sqlx::query("DELETE FROM attendance_term_summaries")
        .execute(&f.pool)
        .await
        .unwrap();
    apply_migrations_through(&f.pool, 108).await.unwrap();
    assert!(!sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM information_schema.columns WHERE table_schema=current_schema() AND table_name='attendance_term_summaries' AND column_name='leave')")
        .fetch_one(&f.pool).await.unwrap());
}

#[tokio::test]
async fn attendance_prefetched_score_change_reloads_reset_before_new_generation_facts() {
    use school_attendance::services::score_changes as changes;
    let f = fixture("attendance_prefetched_reset_change").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let old_session = sessions::ensure(&f.pool, &f.actor, source.clone())
        .await
        .unwrap();
    let old_detail = sessions::detail(&f.pool, &f.actor, old_session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        old_session.id,
        save_payload(&old_detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let prefetched = changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
        .await
        .unwrap()
        .remove(0);
    assert!(!prefetched.reset);
    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    super::reset(
        &f.pool,
        TEACHER,
        ResetAttendanceModule {
            generation: impact.generation,
            token: impact.token,
            reason: "reset between queue prefetch and locking".into(),
        },
    )
    .await
    .unwrap();
    assert!(settings::days(&f.pool, TERM, date, date)
        .await
        .unwrap()
        .is_empty());
    settings::save_days(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceDays {
            row_version: 0,
            days: vec![AttendanceDay {
                date,
                counted: true,
                note: String::new(),
            }],
        },
    )
    .await
    .unwrap();
    let new_session = sessions::ensure(&f.pool, &f.actor, source).await.unwrap();
    assert_eq!(old_session.id, new_session.id);
    let new_detail = sessions::detail(&f.pool, &f.actor, new_session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        new_session.id,
        save_payload(&new_detail, STUDENT, AttendanceResult::Late),
    )
    .await
    .unwrap();
    let generation = sessions::module_generation(&f.pool).await.unwrap();
    assert_ne!(generation, prefetched.generation);
    let mut tx = f.pool.begin().await.unwrap();
    school_attendance::services::lock_term(&mut tx, TERM, false, false)
        .await
        .unwrap();
    let current = changes::current_on_connection(&mut tx, &prefetched)
        .await
        .unwrap()
        .unwrap();
    assert!(current.reset);
    assert_eq!(current.generation, prefetched.generation);
    assert!(current.row_version > prefetched.row_version);
    // A fresh source snapshot belongs only to the new generation. The old queue
    // record's reset flag instructs the adapter to deliver an empty old day.
    let new_facts = changes::day_facts_on_connection(&mut tx, TERM, date)
        .await
        .unwrap();
    assert_eq!(new_facts.len(), 1);
    assert_eq!(new_facts[0].result, AttendanceResult::Late);
    let queued = changes::pending_on_connection(&mut tx, 100).await.unwrap();
    assert_eq!(queued.len(), 2);
    let next = queued.iter().find(|c| c.generation == generation).unwrap();
    assert!(!next.reset);
    assert!(next.row_version > current.row_version);
    assert!(changes::acknowledge(&mut tx, &current).await.unwrap());
    assert!(changes::current_on_connection(&mut tx, &prefetched)
        .await
        .unwrap()
        .is_none());
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn attendance_score_queue_rejects_non_reset_stale_generation_without_reading_new_facts() {
    use school_attendance::services::score_changes as changes;
    let f = fixture("attendance_stale_generation_queue").await;
    let mut tx = f.pool.begin().await.unwrap();
    school_attendance::services::lock_term(&mut tx, TERM, false, false)
        .await
        .unwrap();
    let generation = Uuid::new_v4();
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    changes::enqueue_with_generation(&mut tx, generation, TERM, date, false)
        .await
        .unwrap();
    let prefetched = changes::pending_on_connection(&mut tx, 100)
        .await
        .unwrap()
        .remove(0);
    assert!(matches!(
        changes::current_on_connection(&mut tx, &prefetched).await,
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        changes::pending_on_connection(&mut tx, 100)
            .await
            .unwrap()
            .len(),
        1
    );
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn attendance_behavior_adapter_reconciles_corrections_and_recreated_generation_once() {
    let f = fixture("attendance_behavior_adapter").await;
    let date = Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true) ON CONFLICT(academic_term_id,date) DO UPDATE SET counted=EXCLUDED.counted")
        .bind(TERM).bind(date).execute(&f.pool).await.unwrap();
    sqlx::query("UPDATE behavior_settings SET enabled=true")
        .execute(&f.pool)
        .await
        .unwrap();
    for (status, action, points) in [("present", "merit", 3), ("skipped", "deduction", 2)] {
        sqlx::query("INSERT INTO behavior_attendance_rules(kind,status,effective_from,action,points,created_by)VALUES('arrival',$1,$2,$3,$4,$5)").bind(status).bind(date).bind(action).bind(points).bind(TEACHER).execute(&f.pool).await.unwrap();
    }
    let mut source = seed(&f, AttendanceKind::Arrival, date);
    source.session.count_override = Some(true);
    let session = sessions::ensure(&f.pool, &f.actor, source.clone())
        .await
        .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    let saved = sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    let totals: (i64,i64)=sqlx::query_as("SELECT COALESCE(sum(points)FILTER(WHERE side='merit'),0)::bigint,COALESCE(sum(points)FILTER(WHERE side='deduction'),0)::bigint FROM behavior_daily_totals WHERE student_id=$1").bind(STUDENT).fetch_one(&f.pool).await.unwrap();
    assert_eq!(totals, (3, 0));
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&saved, STUDENT, AttendanceResult::Skipped),
    )
    .await
    .unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    let totals: (i64,i64)=sqlx::query_as("SELECT COALESCE(sum(points)FILTER(WHERE side='merit'),0)::bigint,COALESCE(sum(points)FILTER(WHERE side='deduction'),0)::bigint FROM behavior_daily_totals WHERE student_id=$1").bind(STUDENT).fetch_one(&f.pool).await.unwrap();
    assert_eq!(totals, (0, 2));
    // Existing deployments may retain dispatch jobs with the old business key.
    sqlx::query("UPDATE notification_receipts job SET idempotency_key=ledger.dedup_key FROM attendance_notifications ledger WHERE job.source_kind='attendance' AND job.source_id=ledger.id")
        .execute(&f.pool).await.unwrap();
    let old_jobs: Vec<(Uuid, sqlx::types::Json<serde_json::Value>)> = sqlx::query_as("SELECT id,to_jsonb(job) FROM notification_receipts job WHERE source_kind='attendance' ORDER BY id")
        .fetch_all(&f.pool).await.unwrap();
    assert_eq!(old_jobs.len(), 2);
    let old_ids: Vec<Uuid> = old_jobs.iter().map(|(id, _)| *id).collect();
    // Replaying an already-ledgered intent must not resend or rewrite old jobs.
    let mut duplicate = f.pool.begin().await.unwrap();
    notifications::queue_result(
        &mut duplicate,
        &saved.session,
        STUDENT,
        AttendanceResult::Present,
        saved.session.row_version,
        false,
    )
    .await
    .unwrap();
    duplicate.commit().await.unwrap();
    let after_duplicate: Vec<(Uuid, sqlx::types::Json<serde_json::Value>)> = sqlx::query_as("SELECT id,to_jsonb(job) FROM notification_receipts job WHERE source_kind='attendance' ORDER BY id")
        .fetch_all(&f.pool).await.unwrap();
    assert_eq!(after_duplicate, old_jobs);

    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let tx =
        school_tenancy::TenantPool::begin_observed(&f.pool, "test.attendance_owned_transaction")
            .await
            .unwrap();
    school_attendance::services::reset::reset_in_transaction(
        &f.pool,
        tx,
        TEACHER,
        ResetAttendanceModule {
            generation: impact.generation,
            token: impact.token,
            reason: "synthetic generation reset".into(),
        },
    )
    .await
    .unwrap();
    let session = sessions::ensure(&f.pool, &f.actor, source).await.unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    let totals: (i64,i64)=sqlx::query_as("SELECT COALESCE(sum(points)FILTER(WHERE side='merit'),0)::bigint,COALESCE(sum(points)FILTER(WHERE side='deduction'),0)::bigint FROM behavior_daily_totals WHERE student_id=$1").bind(STUDENT).fetch_one(&f.pool).await.unwrap();
    assert_eq!(totals, (3, 0));
    let retained_jobs: Vec<(Uuid, sqlx::types::Json<serde_json::Value>)> = sqlx::query_as(
        "SELECT id,to_jsonb(job) FROM notification_receipts job WHERE id=ANY($1) ORDER BY id",
    )
    .bind(&old_ids)
    .fetch_all(&f.pool)
    .await
    .unwrap();
    assert_eq!(retained_jobs, old_jobs);
    let identity: (Uuid, Uuid, Uuid, Uuid, Uuid, String, String) = sqlx::query_as("SELECT ledger.id,ledger.notification_id,job.id,job.notification_id,job.source_id,job.idempotency_key,ledger.dedup_key FROM attendance_notifications ledger JOIN notification_receipts job ON job.id=ledger.id WHERE ledger.recipient_id=$1 AND ledger.student_id=$1 AND ledger.dedup_key LIKE 'arrival:%'")
        .bind(STUDENT).fetch_one(&f.pool).await.unwrap();
    assert_eq!((identity.0, identity.1), (identity.2, identity.3));
    assert_eq!(identity.4, identity.0);
    assert_eq!(identity.5, format!("attendance-ledger:{}", identity.0));
    assert_eq!(identity.6, format!("arrival:{TERM}:{date}:{STUDENT}"));
    assert!(!old_ids.contains(&identity.0));

    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM behavior_entries e JOIN behavior_daily_totals t ON t.id=e.total_id WHERE t.student_id=$1 AND e.cancelled_at IS NULL").bind(STUDENT).fetch_one(&f.pool).await.unwrap(),1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_score_changes")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_settings_preserve_unchanged_past_activation_and_reject_past_changes() {
    let f = fixture("attendance_settings_activation_noop").await;
    let today = Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    let yesterday = today.pred_opt().unwrap();
    sqlx::query("UPDATE attendance_module_state SET auto_finalize_from=$1 WHERE singleton")
        .bind(yesterday)
        .execute(&f.pool)
        .await
        .unwrap();
    let before = settings::get(&f.pool, TERM).await.unwrap();
    let mut configuration = before.configuration;
    configuration.weekdays = vec![1, 3, 5];
    let saved = settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            configuration: configuration.clone(),
            row_version: before.row_version,
            auto_finalize_from: Some(yesterday),
        },
    )
    .await
    .unwrap();
    assert_eq!(saved.auto_finalize_from, yesterday);
    assert_eq!(saved.configuration.weekdays, vec![1, 3, 5]);
    assert_eq!(saved.row_version, 1);
    let two_days_ago = yesterday.pred_opt().unwrap();
    assert!(matches!(
        settings::save(
            &f.pool,
            TEACHER,
            TERM,
            SaveAttendanceSettings {
                configuration: configuration.clone(),
                row_version: saved.row_version,
                auto_finalize_from: Some(two_days_ago),
            }
        )
        .await,
        Err(AppError::ValidationError(_))
    ));
    assert_eq!(
        settings::get(&f.pool, TERM)
            .await
            .unwrap()
            .auto_finalize_from,
        yesterday
    );
    // Even a forward move must not enable historical backfill: the unchanged
    // value is the only accepted activation date before today's boundary.
    sqlx::query("UPDATE attendance_module_state SET auto_finalize_from=$1 WHERE singleton")
        .bind(two_days_ago)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(matches!(
        settings::save(
            &f.pool,
            TEACHER,
            TERM,
            SaveAttendanceSettings {
                configuration: configuration.clone(),
                row_version: saved.row_version,
                auto_finalize_from: Some(yesterday),
            }
        )
        .await,
        Err(AppError::ValidationError(_))
    ));
    let next = settings::save(
        &f.pool,
        TEACHER,
        TERM,
        SaveAttendanceSettings {
            configuration,
            row_version: saved.row_version,
            auto_finalize_from: Some(today),
        },
    )
    .await
    .unwrap();
    assert_eq!(next.auto_finalize_from, today);
    assert_eq!(next.row_version, 2);
}

#[tokio::test]
async fn attendance_lifecycle_delivery_gate_waits_for_finalization_scores_and_cleanup() {
    use chrono::TimeZone;
    use school_academic_lifecycle::ports::ExternalLifecyclePort;
    use school_behavior::models::{BehaviorCleanupScope, BehaviorSide, BehaviorSource};
    let f = fixture("attendance_lifecycle_delivery_gate").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    // This gate scenario owns one counted day, rather than the migrated fixture's full calendar.
    sqlx::query("DELETE FROM attendance_days WHERE academic_term_id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true)")
        .bind(TERM)
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1,auto_finalize_from=$1 WHERE singleton").bind(date).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_settings(academic_term_id,configuration,updated_by)VALUES($1,$2,$3)")
        .bind(TERM)
        .bind(sqlx::types::Json(AttendanceConfiguration::default()))
        .bind(TEACHER)
        .execute(&f.pool)
        .await
        .unwrap();
    let provider = crate::integration_tests::academic::lifecycle::services::providers();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(matches!(
        provider
            .require_attendance_delivery_complete(&mut tx, TERM, date)
            .await,
        Err(AppError::Conflict(_))
    ));
    tx.rollback().await.unwrap();
    let generation = school_attendance::services::sessions::module_generation(&f.pool)
        .await
        .unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let mut tx = f.pool.begin().await.unwrap();
    school_attendance::services::finalization::finalize_date_in_transaction(
        &mut tx,
        TERM,
        date,
        generation,
        &[source],
        Utc.with_ymd_and_hms(2025, 10, 9, 17, 0, 0).unwrap(),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(matches!(
        provider
            .require_attendance_delivery_complete(&mut tx, TERM, date)
            .await,
        Err(AppError::Conflict(_))
    ));
    tx.rollback().await.unwrap();
    crate::adapters::behavior::run(&f.pool).await.unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    provider
        .require_attendance_delivery_complete(&mut tx, TERM, date)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let scope = BehaviorCleanupScope {
        academic_year_id: None,
        academic_term_id: Some(TERM),
        start: Some(date),
        end: Some(date),
        sides: vec![BehaviorSide::Merit, BehaviorSide::Deduction],
        sources: vec![BehaviorSource::Manual],
    };
    sqlx::query("INSERT INTO behavior_cleanup_jobs(scope,mode,reset,reason,students,entries_expected,merit,deduction)VALUES($1,'details_only',false,'synthetic pending cleanup',0,0,0,0)").bind(sqlx::types::Json(scope)).execute(&f.pool).await.unwrap();
    let mut tx = f.pool.begin().await.unwrap();
    assert!(matches!(
        provider
            .require_attendance_delivery_complete(&mut tx, TERM, date)
            .await,
        Err(AppError::Conflict(_))
    ));
    tx.rollback().await.unwrap();
    assert!(
        !school_behavior::services::cleanup::run_cleanup_jobs(&f.pool, 1)
            .await
            .unwrap()
    );
    let mut tx = f.pool.begin().await.unwrap();
    provider
        .require_attendance_delivery_complete(&mut tx, TERM, date)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn attendance_report_snapshot_allows_reports_and_first_save_without_mixed_coverage() {
    let f = fixture("attendance_report_save_overlap").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let mut preview_session = source.session.clone();
    preview_session.roster = source.students.clone();
    let preview = sessions::detail_unchecked(
        &f.pool,
        sessions::with_token(&f.pool, preview_session)
            .await
            .unwrap(),
    )
    .await
    .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    let query = report_query(Some(STUDENT), 1, 100);
    let before = report(&f.pool, &actor, query.clone()).await.unwrap();
    let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
        .await
        .unwrap();
    let mode: (String, String) = sqlx::query_as(
        "SELECT current_setting('transaction_isolation'),current_setting('transaction_read_only')",
    )
    .fetch_one(&mut **snapshot)
    .await
    .unwrap();
    assert_eq!(mode, ("repeatable read".into(), "on".into()));
    let expected = projection::expected(&mut snapshot, TERM, None)
        .await
        .unwrap();
    let concurrent = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        report(&f.pool, &actor, query.clone()),
    )
    .await
    .expect("reports must share the term guard")
    .unwrap();
    assert_eq!(concurrent.summaries, before.summaries);
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        sessions::save_with_seed(
            &f.pool,
            &f.actor,
            source.session.id,
            save_payload(&preview, STUDENT, AttendanceResult::Present),
            Some(source),
        ),
    )
    .await
    .expect("first save must commit while a report snapshot is open")
    .unwrap();
    let frozen = reports::page_with_expected_on_connection(&mut snapshot, &query, None, &expected)
        .await
        .unwrap();
    assert_eq!(
        frozen.summaries, before.summaries,
        "virtual coverage and saved facts must use one snapshot"
    );
    snapshot.rollback().await.unwrap();
    let after = report(&f.pool, &actor, query).await.unwrap();
    let present =
        |report: &AttendanceReport| report.summaries.iter().map(|row| row.present).sum::<i64>();
    assert_eq!(present(&after), present(&before) + 1);
    assert_eq!(
        after.summaries.iter().map(|row| row.expected).sum::<i64>(),
        before.summaries.iter().map(|row| row.expected).sum::<i64>()
    );
}

async fn attendance_wait_for_blocker(pool: &PgPool, blocker: i32) {
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE $1=ANY(pg_blocking_pids(pid)))",
            )
            .bind(blocker)
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("destructive operation must wait on report guard");
}

#[tokio::test]
async fn attendance_report_snapshot_blocks_reset_purge_and_lifecycle_until_release() {
    let f = fixture("attendance_report_destructive_guards").await;
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    let reset_impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
        .await
        .unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **snapshot)
        .await
        .unwrap();
    let pool = f.pool.clone();
    let lifecycle = tokio::spawn(async move {
        let mut tx = pool.begin().await.unwrap();
        school_academic_core::services::lifecycle_guard::lock_transition(&mut tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();
    });
    attendance_wait_for_blocker(&f.pool, pid).await;
    snapshot.rollback().await.unwrap();
    lifecycle.await.unwrap();

    let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
        .await
        .unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **snapshot)
        .await
        .unwrap();
    let pool = f.pool.clone();
    let purge_worker = tokio::spawn(async move {
        purge(
            &pool,
            TEACHER,
            TERM,
            PurgeAttendanceTerm {
                expected_records: 0,
                reason: "concurrent archive".into(),
            },
        )
        .await
    });
    attendance_wait_for_blocker(&f.pool, pid).await;
    assert!(
        !settings::get_on_connection(&mut snapshot, TERM)
            .await
            .unwrap()
            .archived
    );
    snapshot.rollback().await.unwrap();
    assert!(purge_worker.await.unwrap().unwrap().archived);
    let archived = report(&f.pool, &f.actor, report_query(None, 1, 100))
        .await
        .unwrap();
    assert!(archived.archived);

    // Purge changed the reset preview: its stale token must still be rejected.
    assert!(matches!(
        super::reset(
            &f.pool,
            TEACHER,
            ResetAttendanceModule {
                generation: reset_impact.generation,
                token: reset_impact.token,
                reason: "stale report reset".into(),
            }
        )
        .await,
        Err(AppError::Conflict(_))
    ));
    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let mut snapshot = school_attendance::services::begin_report_snapshot(&f.pool, TERM)
        .await
        .unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **snapshot)
        .await
        .unwrap();
    let pool = f.pool.clone();
    let reset_worker = tokio::spawn(async move {
        super::reset(
            &pool,
            TEACHER,
            ResetAttendanceModule {
                generation: impact.generation,
                token: impact.token,
                reason: "concurrent reset".into(),
            },
        )
        .await
    });
    attendance_wait_for_blocker(&f.pool, pid).await;
    assert!(
        settings::get_on_connection(&mut snapshot, TERM)
            .await
            .unwrap()
            .archived
    );
    snapshot.rollback().await.unwrap();
    reset_worker.await.unwrap().unwrap();
    let after = report(&f.pool, &f.actor, report_query(None, 1, 100))
        .await
        .unwrap();
    assert!(!after.archived);
    assert_eq!(after.total, 0);
}

#[tokio::test]
async fn attendance_report_snapshot_queued_behind_reset_keeps_transaction_start_state() {
    let f = fixture("attendance_report_queued_reset").await;
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    purge(
        &f.pool,
        TEACHER,
        TERM,
        PurgeAttendanceTerm {
            expected_records: 0,
            reason: "archive before reset".into(),
        },
    )
    .await
    .unwrap();
    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let mut reset_tx =
        school_tenancy::TenantPool::begin_observed(&f.pool, "test.attendance_owned_transaction")
            .await
            .unwrap();
    school_attendance::services::lock_module_exclusive(&mut reset_tx)
        .await
        .unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **reset_tx)
        .await
        .unwrap();
    let pool = f.pool.clone();
    let reader = tokio::spawn(async move {
        report(
            &pool,
            &ActorContext {
                user_id: TEACHER,
                permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
            },
            report_query(None, 1, 100),
        )
        .await
    });
    attendance_wait_for_blocker(&f.pool, pid).await;
    school_attendance::services::reset::reset_in_transaction(
        &f.pool,
        reset_tx,
        TEACHER,
        ResetAttendanceModule {
            generation: impact.generation,
            token: impact.token,
            reason: "reset queued report".into(),
        },
    )
    .await
    .unwrap();
    let before_reset = reader.await.unwrap().unwrap();
    assert!(
        before_reset.archived,
        "a waiting report must retain the snapshot established before its module-lock wait"
    );
    let after_reset = report(&f.pool, &f.actor, report_query(None, 1, 100))
        .await
        .unwrap();
    assert!(!after_reset.archived);
    assert_eq!(after_reset.total, 0);
}

#[tokio::test]
async fn attendance_history_snapshot_allows_parallel_readers_and_first_save_without_mixed_facts() {
    let mut f = fixture("attendance_history_save_overlap").await;
    // Keep a blocker, two readers and an independent observer/save connection.
    let schema: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let options = (*f.pool.connect_options())
        .clone()
        .options([("search_path", format!("{schema},public"))]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(6)
        .connect_with(options)
        .await
        .unwrap();
    f.pool.close().await;
    f.pool = pool;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    sqlx::query("UPDATE attendance_module_state SET coverage_start=$1")
        .bind(date)
        .execute(&f.pool)
        .await
        .unwrap();
    let room = core::students(&f.pool, TERM, date)
        .await
        .unwrap()
        .into_iter()
        .find(|student| student.student_id == STUDENT)
        .unwrap()
        .homeroom_id
        .unwrap();
    sqlx::query("INSERT INTO homeroom_advisors(homeroom_id,user_id,role) VALUES($1,$2,'primary') ON CONFLICT(homeroom_id,user_id) DO NOTHING")
        .bind(room).bind(TEACHER).execute(&f.pool).await.unwrap();
    let context = OpenAttendanceSession {
        academic_term_id: TERM,
        date,
        kind: AttendanceKind::Arrival,
        source_key: room.to_string(),
    };
    let preview = open(&f.pool, &f.actor, context.clone()).await.unwrap();
    let mut blocker = f.pool.begin().await.unwrap();
    // Arrival saves do not read lesson group memberships. Pause history at that
    // provider, after it has read the existing rounds, so a first save can commit
    // between its queries. (The current timetable board is read only when the range
    // includes today, and arrival saves also read dated teaching grants and reference
    // special rounds, so none of those can be the pause point.)
    sqlx::query("LOCK TABLE learning_group_students IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let blocker_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    let mut readers = Vec::new();
    for _ in 0..2 {
        let pool = f.pool.clone();
        let actor = f.actor.clone();
        readers.push(tokio::spawn(async move {
            history(
                &pool,
                &actor,
                AttendanceHistoryQuery {
                    academic_term_id: TERM,
                    student_id: STUDENT,
                    start: date,
                    end: date,
                },
            )
            .await
        }));
    }
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE $1=ANY(pg_blocking_pids(pid))",
            )
            .bind(blocker_pid)
            .fetch_one(&f.pool)
            .await
            .unwrap();
            if waiting == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("both history readers must reach the provider concurrently");
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        save(
            &f.pool,
            &f.actor,
            preview.session.id,
            save_payload(&preview, STUDENT, AttendanceResult::Present),
        ),
    )
    .await
    .expect("first arrival save must not wait for history readers")
    .unwrap();
    blocker.rollback().await.unwrap();
    for reader in readers {
        let rows = reader.await.unwrap().unwrap();
        let selected: Vec<_> = rows
            .iter()
            .filter(|row| row.session_id == preview.session.id)
            .collect();
        assert_eq!(
            selected.len(),
            1,
            "one snapshot must not mix virtual and saved copies"
        );
        assert_eq!(selected[0].result, AttendanceResult::Unchecked);
    }
    let current = history(
        &f.pool,
        &f.actor,
        AttendanceHistoryQuery {
            academic_term_id: TERM,
            student_id: STUDENT,
            start: date,
            end: date,
        },
    )
    .await
    .unwrap();
    let selected: Vec<_> = current
        .iter()
        .filter(|row| row.session_id == preview.session.id)
        .collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].result, AttendanceResult::Present);
}

#[tokio::test]
async fn attendance_history_snapshot_queued_behind_reset_keeps_transaction_start_facts() {
    let f = fixture("attendance_history_queued_reset").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let source = seed(&f, AttendanceKind::Arrival, date);
    let session = sessions::ensure(&f.pool, &f.actor, source).await.unwrap();
    let preview = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&preview, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let impact = school_attendance::services::reset::impact(&f.pool)
        .await
        .unwrap();
    let mut reset_tx =
        school_tenancy::TenantPool::begin_observed(&f.pool, "test.attendance_owned_transaction")
            .await
            .unwrap();
    school_attendance::services::lock_module_exclusive(&mut reset_tx)
        .await
        .unwrap();
    let blocker: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **reset_tx)
        .await
        .unwrap();
    let pool = f.pool.clone();
    let actor = f.actor.clone();
    let reader = tokio::spawn(async move {
        history(
            &pool,
            &actor,
            AttendanceHistoryQuery {
                academic_term_id: TERM,
                student_id: STUDENT,
                start: date,
                end: date,
            },
        )
        .await
    });
    attendance_wait_for_blocker(&f.pool, blocker).await;
    school_attendance::services::reset::reset_in_transaction(
        &f.pool,
        reset_tx,
        TEACHER,
        ResetAttendanceModule {
            generation: impact.generation,
            token: impact.token,
            reason: "reset waiting history".into(),
        },
    )
    .await
    .unwrap();
    let before = reader.await.unwrap().unwrap();
    assert!(before
        .iter()
        .any(|row| row.session_id == session.id && row.result == AttendanceResult::Present));
    let query = AttendanceHistoryQuery {
        academic_term_id: TERM,
        student_id: STUDENT,
        start: date,
        end: date,
    };
    assert!(matches!(
        history(&f.pool, &f.actor, query.clone()).await,
        Err(AppError::Forbidden(_))
    ));
    let student = ActorContext {
        user_id: STUDENT,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    assert!(history(&f.pool, &student, query).await.unwrap().is_empty());
}

#[tokio::test]
async fn attendance_notification_first_arrival_keeps_original_payload_across_rounds() {
    let f = fixture("attendance_first_notice_wins").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let mut first = seed(&f, AttendanceKind::Arrival, date);
    first.session.start_time = NaiveTime::from_hms_opt(8, 0, 0).unwrap();
    first.session.end_time = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
    let first_session = sessions::ensure(&f.pool, &f.actor, first).await.unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, first_session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        first_session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let original: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT r.id,r.notification_id,n.message FROM notification_receipts r JOIN notifications n ON n.id=r.notification_id ORDER BY r.id",
    )
    .fetch_all(&f.pool)
    .await
    .unwrap();
    assert!(!original.is_empty());
    assert!(original.iter().all(|row| row.2.contains("08:00")));
    let mut later = seed(&f, AttendanceKind::Arrival, date);
    later.session.id = Uuid::new_v4();
    later.session.source_key = "later-fixture-room".into();
    later.session.start_time = NaiveTime::from_hms_opt(10, 0, 0).unwrap();
    later.session.end_time = NaiveTime::from_hms_opt(11, 0, 0).unwrap();
    let later_session = sessions::ensure(&f.pool, &f.actor, later).await.unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, later_session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        later_session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let after: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT r.id,r.notification_id,n.message FROM notification_receipts r JOIN notifications n ON n.id=r.notification_id ORDER BY r.id",
    )
    .fetch_all(&f.pool)
    .await
    .unwrap();
    assert_eq!(
        original, after,
        "a later arrival changes neither first notification identity nor time text"
    );
}

async fn snapshot_parent(f: &Fixture, active: bool, linked: bool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users(id,password_hash,first_name,last_name,user_type,status) VALUES($1,'not-a-login','Snapshot','Parent','parent',$2)")
        .bind(id).bind(if active {"active"} else {"inactive"}).execute(&f.pool).await.unwrap();
    if linked {
        sqlx::query("INSERT INTO student_parents(student_user_id,parent_user_id,relationship) VALUES($1,$2,'parent')").bind(STUDENT).bind(id).execute(&f.pool).await.unwrap();
    }
    id
}

#[tokio::test]
async fn attendance_notification_recipient_snapshot_ignores_later_activity_and_guardian_changes() {
    use school_notifications::dispatch;
    let f = fixture("attendance_recipient_snapshot").await;
    let original = snapshot_parent(&f, true, true).await;
    let inactive = snapshot_parent(&f, false, true).await;
    let unlinked = snapshot_parent(&f, true, false).await;
    let session = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(
            &f,
            AttendanceKind::Arrival,
            NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
        ),
    )
    .await
    .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let recipients: std::collections::HashSet<Uuid> =
        sqlx::query_scalar("SELECT recipient_id FROM notification_receipts")
            .fetch_all(&f.pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(
        recipients,
        std::collections::HashSet::from([STUDENT, original])
    );
    sqlx::query("UPDATE users SET status='inactive' WHERE id=ANY($1)")
        .bind(vec![STUDENT, original])
        .execute(&f.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM student_parents WHERE student_user_id=$1 AND parent_user_id=$2")
        .bind(STUDENT)
        .bind(original)
        .execute(&f.pool)
        .await
        .unwrap();
    let later = snapshot_parent(&f, true, true).await;
    let claimed = dispatch::pending(&f.pool).await.unwrap();
    assert_eq!(claimed.len(), 2);
    sqlx::query("UPDATE notifications SET read_at=now() WHERE user_id=$1")
        .bind(original)
        .execute(&f.pool)
        .await
        .unwrap();
    let before: Vec<(
        Uuid,
        Uuid,
        Option<chrono::DateTime<Utc>>,
        chrono::DateTime<Utc>,
    )> = sqlx::query_as("SELECT id,user_id,read_at,created_at FROM notifications ORDER BY id")
        .fetch_all(&f.pool)
        .await
        .unwrap();
    // Present the accepted snapshot once, without recomputing any recipients.

    let (channel, mut events) = tokio::sync::broadcast::channel(8);
    crate::integration_tests::notification_dispatch::drain(
        &f.pool,
        "attendance-snapshot",
        &channel,
    )
    .await;
    let mut delivered = std::collections::HashSet::new();
    while let Ok(event) = events.try_recv() {
        assert!(delivered.insert(event.user_id));
    }
    assert_eq!(delivered, recipients);
    let after: Vec<(
        Uuid,
        Uuid,
        Option<chrono::DateTime<Utc>>,
        chrono::DateTime<Utc>,
    )> = sqlx::query_as("SELECT id,user_id,read_at,created_at FROM notifications ORDER BY id")
        .fetch_all(&f.pool)
        .await
        .unwrap();
    assert_eq!(before, after);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM notification_receipts WHERE presentation_consumed_at IS NOT NULL"
        )
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM notification_receipts WHERE recipient_id=ANY($1)"
        )
        .bind(vec![inactive, unlinked, later])
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_notification_inactive_student_excludes_self_and_guardians_at_save() {
    let f = fixture("attendance_inactive_save_snapshot").await;
    let _parent = snapshot_parent(&f, true, true).await;
    let session = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(
            &f,
            AttendanceKind::Arrival,
            NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
        ),
    )
    .await
    .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET status='inactive' WHERE id=$1")
        .bind(STUDENT)
        .execute(&f.pool)
        .await
        .unwrap();
    let saved = sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    assert!(saved
        .students
        .iter()
        .any(|row| row.student_id == STUDENT && row.result == AttendanceResult::Present));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM attendance_notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM notification_receipts")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn attendance_notification_purge_uses_atomic_inbox_acceptance_and_keeps_pending_sources_after_archive(
) {
    use school_notifications::dispatch;
    let f = fixture("attendance_purge_dispatch_progress").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let session = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE academic_terms SET status='closed' WHERE id=$1")
        .bind(TERM)
        .execute(&f.pool)
        .await
        .unwrap();
    drain_score_changes(&f.pool).await;
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT status='closed' FROM academic_terms WHERE id=$1"
    )
    .bind(TERM)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_score_changes WHERE academic_term_id=$1"
        )
        .bind(TERM)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        0
    );
    let impact = reports::impact(&f.pool, TERM).await.unwrap();
    let request = || PurgeAttendanceTerm {
        expected_records: impact.records,
        reason: "Preserve pending dispatch".into(),
    };
    let claims = dispatch::pending(&f.pool).await.unwrap();
    assert!(!claims.is_empty());
    let id = claims[0].notification_id;
    sqlx::query("UPDATE notifications SET read_at=now() WHERE id=$1")
        .bind(id)
        .execute(&f.pool)
        .await
        .unwrap();
    let inbox_before: (Option<chrono::DateTime<Utc>>, chrono::DateTime<Utc>) =
        sqlx::query_as("SELECT read_at,created_at FROM notifications WHERE id=$1")
            .bind(id)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert!(inbox_before.0.is_some());
    assert!(sqlx::query_scalar::<_,bool>("SELECT bool_and(inbox_accepted_at IS NOT NULL AND presentation_consumed_at IS NULL) FROM notification_receipts").fetch_one(&f.pool).await.unwrap());
    reports::purge(&f.pool, TEACHER, TERM, request())
        .await
        .unwrap();
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM attendance_term_archives WHERE academic_term_id=$1)"
    )
    .bind(TERM)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    assert_eq!(reports::impact(&f.pool, TERM).await.unwrap().records, 0);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_sessions WHERE academic_term_id=$1"
        )
        .bind(TERM)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        0
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM attendance_notifications WHERE academic_term_id=$1"
        )
        .bind(TERM)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        claims.len() as i64
    );
    // Presentation after archive keeps its source identity and existing read inbox.

    let (channel, mut events) = tokio::sync::broadcast::channel(16);
    crate::integration_tests::notification_dispatch::drain(
        &f.pool,
        "purged-attendance-fixture",
        &channel,
    )
    .await;
    let inbox_after: (Option<chrono::DateTime<Utc>>, chrono::DateTime<Utc>) =
        sqlx::query_as("SELECT read_at,created_at FROM notifications WHERE id=$1")
            .bind(id)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(inbox_before, inbox_after);
    let mut delivered_ids = std::collections::HashSet::new();
    while let Ok(event) = events.try_recv() {
        assert!(delivered_ids.insert(event.notification.id));
    }
    assert_eq!(
        delivered_ids,
        claims.iter().map(|claim| claim.notification_id).collect()
    );
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT bool_and(presentation_consumed_at IS NOT NULL) FROM notification_receipts"
    )
    .fetch_one(&f.pool)
    .await
    .unwrap());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM notifications")
            .fetch_one(&f.pool)
            .await
            .unwrap(),
        claims.len() as i64
    );
}

#[tokio::test]
async fn attendance_notification_enqueue_failure_rolls_back_real_save_and_replay_commits_once() {
    let f = fixture("attendance_enqueue_rollback").await;
    let session = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(
            &f,
            AttendanceKind::Arrival,
            NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
        ),
    )
    .await
    .unwrap();
    let before = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    let payload = save_payload(&before, STUDENT, AttendanceResult::Present);
    let counts_sql="SELECT (SELECT count(*) FROM attendance_records),(SELECT count(*) FROM attendance_notifications),(SELECT count(*) FROM notification_receipts),(SELECT count(*) FROM attendance_score_changes),(SELECT count(*) FROM audit_logs WHERE entity_type='attendance')";
    let counts_before: (i64, i64, i64, i64, i64) =
        sqlx::query_as(counts_sql).fetch_one(&f.pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION reject_attendance_dispatch() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.source_kind='attendance' THEN RAISE EXCEPTION 'synthetic_enqueue_failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER reject_attendance_dispatch BEFORE INSERT ON notification_receipts FOR EACH ROW EXECUTE FUNCTION reject_attendance_dispatch();")
        .execute(&f.pool).await.unwrap();
    assert!(matches!(
        sessions::save(&f.pool, &f.actor, session.id, payload.clone()).await,
        Err(AppError::DbError(_))
    ));
    let after = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    assert_eq!(before.session.row_version, after.session.row_version);
    assert_eq!(before.session.saved_at, after.session.saved_at);
    assert_eq!(
        serde_json::to_value(&before.students).unwrap(),
        serde_json::to_value(&after.students).unwrap()
    );
    let counts_after: (i64, i64, i64, i64, i64) =
        sqlx::query_as(counts_sql).fetch_one(&f.pool).await.unwrap();
    assert_eq!(counts_before, counts_after);
    sqlx::raw_sql("DROP TRIGGER reject_attendance_dispatch ON notification_receipts; DROP FUNCTION reject_attendance_dispatch();").execute(&f.pool).await.unwrap();
    let saved = sessions::save(&f.pool, &f.actor, session.id, payload)
        .await
        .unwrap();
    assert_eq!(saved.session.row_version, before.session.row_version + 1);
    assert!(saved.session.saved_at.is_some());
    assert_eq!(
        saved
            .students
            .iter()
            .filter(|row| row.result == AttendanceResult::Present)
            .count(),
        1
    );
    let committed: (i64, i64, i64, i64, i64) =
        sqlx::query_as(counts_sql).fetch_one(&f.pool).await.unwrap();
    assert_eq!(
        committed,
        (
            counts_before.0 + 1,
            counts_before.1 + 1,
            counts_before.2 + 1,
            counts_before.3 + 1,
            counts_before.4 + 1
        )
    );
}

#[tokio::test]
async fn attendance_evidence_delete_and_arrival_preview_use_one_connection() {
    use school_file_contracts::access::FilePolicyAction;
    use school_file_platform::repository::{FileRepository, SqlFileRepository};
    let f = fixture("attendance_evidence_one_connection").await;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
    let device = specials::save_device(
        &f.pool,
        TEACHER,
        Uuid::new_v4(),
        SaveAttendanceDevice {
            name: "one connection".into(),
            enabled: true,
            operator_id: TEACHER,
        },
    )
    .await
    .unwrap();
    let orphan_id = evidence_file(&f.pool, STUDENT).await;
    let linked_id = evidence_file(&f.pool, STUDENT).await;
    let session = sessions::ensure(&f.pool, &f.actor, seed(&f, AttendanceKind::Arrival, date))
        .await
        .unwrap();
    sqlx::query("INSERT INTO attendance_records(session_id,student_id,student_academic_year_id,result,origin) VALUES($1,$2,$3,'present','scan')")
        .bind(session.id).bind(STUDENT).bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO attendance_scan_events(id,session_id,student_id,device_id,evidence_file_id,captured_at) VALUES(gen_random_uuid(),$1,$2,$3,$4,now())")
        .bind(session.id).bind(STUDENT).bind(device.id).bind(linked_id).execute(&f.pool).await.unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let options = (*f.pool.connect_options())
        .clone()
        .options([("search_path", format!("{schema},public"))]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(1))
        .connect_with(options)
        .await
        .unwrap();
    let repository = SqlFileRepository::new(pool.clone());
    let orphan = repository
        .load_delivery(orphan_id)
        .await
        .unwrap()
        .unwrap()
        .file;
    let linked = repository
        .load_delivery(linked_id)
        .await
        .unwrap()
        .unwrap()
        .file;
    let mut guard = evidence_delete_guard(&pool, &f.actor, &orphan, Some(STUDENT))
        .await
        .unwrap();
    repository
        .request_delete_in_transaction(&mut guard, orphan_id)
        .await
        .unwrap();
    guard.commit().await.unwrap();
    assert_eq!(
        repository
            .load_delivery(orphan_id)
            .await
            .unwrap()
            .unwrap()
            .file
            .lifecycle_status,
        school_file_contracts::platform_types::FileLifecycleStatus::DeleteRequested
    );
    assert!(matches!(
        evidence_delete_guard(&pool, &f.actor, &linked, Some(STUDENT)).await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        evidence_delete_guard(&pool, &f.actor, &linked, Some(Uuid::new_v4())).await,
        Err(AppError::Forbidden(_))
    ));
    require_evidence_file(
        &pool,
        &f.actor,
        &linked,
        FilePolicyAction::Read,
        Some(STUDENT),
    )
    .await
    .unwrap();
    let own = ActorContext {
        user_id: STUDENT,
        permissions: vec![codes::ATTENDANCE_READ_OWN.into()],
    };
    require_evidence_file(&pool, &own, &linked, FilePolicyAction::Read, Some(STUDENT))
        .await
        .unwrap();
    let room: Uuid = sqlx::query_scalar("SELECT homeroom_id FROM homeroom_placements WHERE student_academic_year_id=$1 AND status IN ('current','ended') AND start_date<=$2 AND (end_date IS NULL OR end_date>=$2) ORDER BY start_date DESC,id LIMIT 1")
        .bind(f.students[0].student_academic_year_id).bind(date).fetch_one(&pool).await.unwrap();
    let school = ActorContext {
        user_id: TEACHER,
        permissions: vec![codes::ATTENDANCE_READ_SCHOOL.into()],
    };
    let preview = open(
        &pool,
        &school,
        OpenAttendanceSession {
            academic_term_id: TERM,
            date,
            kind: AttendanceKind::Arrival,
            source_key: room.to_string(),
        },
    )
    .await
    .unwrap();
    assert!(preview
        .students
        .iter()
        .any(|student| student.student_id == STUDENT));
    assert_eq!(preview.session.row_version, 0);
    assert!(!preview.session.roster_token.is_empty());
    // The context query preserves absent-settings defaults and lifecycle state.
    assert_eq!(settings::get(&pool, TERM).await.unwrap().row_version, 0);
    assert!(preview.writable);
}

#[tokio::test]
async fn attendance_options_assigned_enrollment_and_kiosk_finish_with_one_connection() {
    let f = fixture("attendance_options_enrollment_kiosk_connection").await;
    let today = Utc::now()
        .with_timezone(&chrono_tz::Asia::Bangkok)
        .date_naive();
    sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,true) ON CONFLICT(academic_term_id,date) DO UPDATE SET counted=EXCLUDED.counted")
        .bind(TERM).bind(today).execute(&f.pool).await.unwrap();
    sqlx::query("UPDATE homeroom_placements SET end_date=NULL WHERE student_academic_year_id=$1 AND status='current'")
        .bind(f.students[0].student_academic_year_id).execute(&f.pool).await.unwrap();
    sqlx::query("INSERT INTO homeroom_advisors(homeroom_id,user_id,role) SELECT homeroom_id,$2,'primary' FROM homeroom_placements WHERE student_academic_year_id=$1 AND status='current' ON CONFLICT(homeroom_id,user_id) DO NOTHING")
        .bind(f.students[0].student_academic_year_id).bind(TEACHER).execute(&f.pool).await.unwrap();
    let device = specials::save_device(
        &f.pool,
        TEACHER,
        Uuid::new_v4(),
        SaveAttendanceDevice {
            name: "single connection kiosk".into(),
            enabled: true,
            operator_id: TEACHER,
        },
    )
    .await
    .unwrap();
    faces::enroll(
        &f.pool,
        TEACHER,
        STUDENT,
        EnrollAttendanceFace {
            model: FACE_MODEL.into(),
            descriptors: vec![
                FaceDescriptor {
                    values: vec![0.01; 128]
                };
                3
            ],
            consent_confirmed: true,
        },
    )
    .await
    .unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    let connect = (*f.pool.connect_options())
        .clone()
        .options([("search_path", format!("{schema},public"))]);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_secs(1))
        .connect_with(connect)
        .await
        .unwrap();
    let actor = ActorContext {
        user_id: TEACHER,
        permissions: vec![
            codes::ATTENDANCE_MANAGE_SCHOOL.into(),
            codes::ATTENDANCE_ENROLL_ASSIGNED.into(),
            codes::ATTENDANCE_VERIFY_ASSIGNED.into(),
        ],
    };
    let opts = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        options(&pool, &actor, TERM),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(opts.students.iter().any(|s| s.id == STUDENT));
    assert!(opts.devices.iter().any(|d| d.id == device.id));
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        require_enrollment(&pool, &actor, STUDENT),
    )
    .await
    .unwrap()
    .unwrap();
    let outsider = ActorContext {
        user_id: Uuid::new_v4(),
        permissions: vec![codes::ATTENDANCE_ENROLL_ASSIGNED.into()],
    };
    assert!(matches!(
        require_enrollment(&pool, &outsider, STUDENT).await,
        Err(AppError::Forbidden(_))
    ));
    let kiosk = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        prepare_kiosk(
            &pool,
            &actor,
            OpenAttendanceKiosk {
                academic_term_id: TERM,
                date: today,
                device_id: device.id,
            },
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(kiosk
        .sessions
        .iter()
        .any(|s| s.kind == AttendanceKind::Arrival));
    assert!(kiosk.students.iter().any(|s| s.id == STUDENT));
    assert_eq!(kiosk.faces.len(), 1);
    assert_eq!(kiosk.faces[0].student_id, STUDENT);
    assert_eq!(kiosk.faces[0].descriptors[0].values, vec![0.01; 128]);
}

#[tokio::test]
async fn attendance_notification_source_identity_drift_refuses_presentation_until_repaired() {
    let f = fixture("attendance_notification_identity_drift").await;
    let session = sessions::ensure(
        &f.pool,
        &f.actor,
        seed(
            &f,
            AttendanceKind::Arrival,
            NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(),
        ),
    )
    .await
    .unwrap();
    let detail = sessions::detail(&f.pool, &f.actor, session.id)
        .await
        .unwrap();
    sessions::save(
        &f.pool,
        &f.actor,
        session.id,
        save_payload(&detail, STUDENT, AttendanceResult::Present),
    )
    .await
    .unwrap();
    let pending = school_notifications::dispatch::pending(&f.pool)
        .await
        .unwrap()
        .remove(0);
    let school_notifications::dispatch::NotificationSource::Attendance { source_id } =
        pending.source
    else {
        panic!("attendance source required")
    };
    sqlx::query("UPDATE attendance_notifications SET notification_id=$2 WHERE id=$1")
        .bind(source_id)
        .bind(Uuid::new_v4())
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(
        matches!(school_notifications::dispatch::consume(&f.pool,&pending,&crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY).await,Err(AppError::Conflict(code)) if code=="notification_ledger_identity_conflict")
    );
    assert!(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM notification_presentations WHERE receipt_id=$1)"
    )
    .bind(pending.id)
    .fetch_one(&f.pool)
    .await
    .unwrap());
    sqlx::query("UPDATE attendance_notifications SET notification_id=$2 WHERE id=$1")
        .bind(source_id)
        .bind(pending.notification_id)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(school_notifications::dispatch::consume(
        &f.pool,
        &pending,
        &crate::adapters::notification_delivery::APPLICATION_NOTIFICATION_ELIGIBILITY
    )
    .await
    .unwrap()
    .is_some());
}

#[tokio::test]
async fn attendance_explicit_calendar_keeps_reports_digests_and_score_facts_consistent() {
    use school_attendance::services::score_changes as changes;
    let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap(); // Thursday: both the old default and preset include it.
    for (name, configured, day, override_count, counted) in [
        ("missing_default", false, None, None, false),
        ("missing_preset", true, None, None, false),
        ("counted_day", true, Some(true), None, true),
        ("uncounted_day", true, Some(false), None, false),
        ("override_missing", true, None, Some(true), true),
        ("override_includes", true, Some(false), Some(true), true),
        ("override_excludes", true, Some(true), Some(false), false),
    ] {
        let f = fixture(&format!("attendance_counting_{name}")).await;
        sqlx::query("DELETE FROM attendance_days WHERE academic_term_id=$1")
            .bind(TERM)
            .execute(&f.pool)
            .await
            .unwrap();
        if configured {
            let configuration = AttendanceConfiguration {
                enabled: true,
                weekdays: vec![4],
                ..Default::default()
            };
            sqlx::query("INSERT INTO attendance_settings(academic_term_id,configuration,updated_by) VALUES($1,$2,$3)")
                .bind(TERM).bind(sqlx::types::Json(configuration)).bind(TEACHER).execute(&f.pool).await.unwrap();
        }
        if let Some(day) = day {
            sqlx::query(
                "INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,$3)",
            )
            .bind(TERM)
            .bind(date)
            .bind(day)
            .execute(&f.pool)
            .await
            .unwrap();
        }
        let mut source = seed(&f, AttendanceKind::Arrival, date);
        source.session.count_override = override_count;
        let session = sessions::ensure(&f.pool, &f.actor, source).await.unwrap();
        let detail = sessions::detail(&f.pool, &f.actor, session.id)
            .await
            .unwrap();
        let captured = sessions::save(
            &f.pool,
            &f.actor,
            session.id,
            save_payload(&detail, STUDENT, AttendanceResult::Present),
        )
        .await
        .unwrap();
        assert_eq!(captured.counted, counted, "session detail: {name}");
        let summary = reports::summaries(&f.pool, TERM, Some(STUDENT), Some(TEACHER))
            .await
            .unwrap();
        notifications::queue_digest(
            &f.pool,
            TERM,
            date,
            NaiveTime::from_hms_opt(16, 0, 0).unwrap(),
        )
        .await
        .unwrap();
        let messages:Vec<String>=sqlx::query_scalar("SELECT notice.message FROM attendance_notifications ledger JOIN notifications notice ON notice.id=ledger.notification_id WHERE ledger.recipient_id=$1 AND ledger.dedup_key LIKE 'digest:%'")
            .bind(TEACHER).fetch_all(&f.pool).await.unwrap();
        let facts =
            changes::day_facts_on_connection(&mut *f.pool.acquire().await.unwrap(), TERM, date)
                .await
                .unwrap();
        let expected = usize::from(counted);
        assert_eq!((summary.summaries.len(),messages.len(),facts.len()),(expected,expected,expected),"all counted consumers must agree with the explicit calendar and session override: {name}");
        if counted {
            assert_eq!(summary.summaries[0].present, 1);
            assert_eq!(summary.summaries[0].expected, 1);
            assert!(messages[0].contains("มา 1"));
            assert!(messages[0].contains("ยังไม่เช็ค 1"));
            assert_eq!(facts[0].student_id, STUDENT);
            assert_eq!(facts[0].result, AttendanceResult::Present);
            assert!(facts[0].counted);
        }
        // A capture remains a real fact even when excluded from counting. The
        // dirty-day queue must still reconcile any previous score contribution.
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM attendance_records WHERE session_id=$1"
            )
            .bind(session.id)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
            1
        );
        let pending = changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
            .await
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].date, date);
        assert_eq!(pending[0].academic_term_id, TERM);
    }
}

async fn explicit_special(f: &Fixture, date: NaiveDate) {
    let mut source = seed(f, AttendanceKind::Special, date);
    source.session.count_override = Some(true);
    let definition = SpecialAttendanceDefinition {
        scoring: None,
        title: "รอบนับเฉพาะวันที่".into(),
        dates: vec![date],
        start_time: NaiveTime::MIN,
        end_time: NaiveTime::from_hms_opt(1, 0, 0).unwrap(),
        counted: true,
        notify: true,
        groups: vec![SpecialAttendanceGroup {
            name: "กลุ่ม".into(),
            teacher_ids: vec![TEACHER],
            homeroom_ids: vec![],
            audience_group_ids: vec![],
            student_ids: f.students.iter().map(|s| s.student_id).collect(),
            use_homeroom_advisors: false,
        }],
    };
    specials::create_template(&f.pool, TEACHER, TERM, definition, vec![vec![source]])
        .await
        .unwrap();
}

async fn attendance_closure_complete(pool: &PgPool, date: NaiveDate) -> Result<(), AppError> {
    use school_academic_lifecycle::ports::ExternalLifecyclePort;
    let mut tx = pool.begin().await.unwrap();
    school_attendance::services::lock_term(&mut tx, TERM, true, true).await?;
    let result = crate::integration_tests::academic::lifecycle::services::providers()
        .require_attendance_delivery_complete(&mut tx, TERM, date)
        .await;
    tx.rollback().await.unwrap();
    result
}

#[tokio::test]
async fn attendance_finalization_counted_overrides_drive_scheduling_without_calendar_defaults() {
    use chrono::TimeZone;
    use school_attendance::services::{finalization as progress, score_changes};
    for explicit_false in [false, true] {
        let f = fixture(&format!("attendance_override_work_{explicit_false}")).await;
        let date = NaiveDate::from_ymd_opt(2025, 10, 9).unwrap();
        let special_date = date.succ_opt().unwrap();
        let excluded_date = special_date.succ_opt().unwrap();
        let midnight = Utc.with_ymd_and_hms(2025, 10, 9, 17, 0, 0).unwrap();
        sqlx::query("UPDATE attendance_module_state SET auto_finalize_from=$1,coverage_start=$1")
            .bind(date)
            .execute(&f.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM attendance_days WHERE academic_term_id=$1")
            .bind(TERM)
            .execute(&f.pool)
            .await
            .unwrap();
        let time = NaiveTime::from_hms_opt(16, 0, 0).unwrap();
        let config = AttendanceConfiguration {
            enabled: true,
            digest_times: vec![time],
            ..Default::default()
        };
        sqlx::query("INSERT INTO attendance_settings(academic_term_id,configuration,updated_by) VALUES($1,$2,$3)")
            .bind(TERM).bind(sqlx::types::Json(config)).bind(TEACHER).execute(&f.pool).await.unwrap();
        if explicit_false {
            sqlx::query("INSERT INTO attendance_days(academic_term_id,date,counted) VALUES($1,$2,false),($1,$3,false)")
                .bind(TERM).bind(date).bind(special_date).execute(&f.pool).await.unwrap();
        }
        let mut saved = seed(&f, AttendanceKind::Arrival, date);
        saved.session.count_override = Some(true);
        let saved = sessions::ensure(&f.pool, &f.actor, saved).await.unwrap();
        explicit_special(&f, special_date).await;
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM attendance_sessions WHERE kind='special'"
            )
            .fetch_one(&f.pool)
            .await
            .unwrap(),
            0,
            "special participants exist before any capture"
        );
        // None/false/cancelled rounds on another missing date do not become work.
        sessions::ensure(
            &f.pool,
            &f.actor,
            seed(&f, AttendanceKind::Arrival, excluded_date),
        )
        .await
        .unwrap();
        explicit_special(&f, excluded_date).await;
        let mut suppressed = specials::seeds(&f.pool, TERM, excluded_date)
            .await
            .unwrap()
            .remove(0);
        suppressed.session.count_override = Some(false);
        let suppressed = sessions::ensure(&f.pool, &f.actor, suppressed)
            .await
            .unwrap();
        explicit_special(&f, excluded_date).await;
        let cancelled = specials::seeds(&f.pool, TERM, excluded_date)
            .await
            .unwrap()
            .into_iter()
            .find(|s| s.session.id != suppressed.id)
            .unwrap();
        let cancelled = sessions::ensure(&f.pool, &f.actor, cancelled)
            .await
            .unwrap();
        sessions::cancel(
            &f.pool,
            &f.actor,
            cancelled.id,
            AttendanceCancellation {
                session: session_context(&cancelled),
                roster_token: cancelled.roster_token.clone(),
                row_version: cancelled.row_version,
                cancelled: true,
                reason: "งดรอบทดสอบ".into(),
            },
        )
        .await
        .unwrap();
        assert!(
            matches!(
                attendance_closure_complete(&f.pool, date.pred_opt().unwrap()).await,
                Err(AppError::Conflict(_))
            ),
            "future counted overrides block closure"
        );
        assert!(
            matches!(
                attendance_closure_complete(&f.pool, special_date).await,
                Err(AppError::Conflict(_))
            ),
            "counted overrides block closure before finalization"
        );
        assert_eq!(
            progress::ready_through_on_connection(
                &mut *f.pool.acquire().await.unwrap(),
                special_date.succ_opt().unwrap()
            )
            .await
            .unwrap(),
            date.pred_opt().unwrap()
        );
        let generation = sessions::module_generation(&f.pool).await.unwrap();
        for day in [date, special_date] {
            assert!(school_attendance::runtime::queue_scheduled_digest(
                &f.pool, TERM, day, time, generation
            )
            .await
            .unwrap());
            assert!(school_attendance::runtime::queue_scheduled_digest(
                &f.pool, TERM, day, time, generation
            )
            .await
            .unwrap());
        }
        assert!(!school_attendance::runtime::queue_scheduled_digest(
            &f.pool,
            TERM,
            excluded_date,
            time,
            generation
        )
        .await
        .unwrap());
        let messages:Vec<String>=sqlx::query_scalar("SELECT notice.message FROM attendance_notifications ledger JOIN notifications notice ON notice.id=ledger.notification_id WHERE ledger.recipient_id=$1 AND ledger.dedup_key LIKE 'digest:%' ORDER BY ledger.dedup_key")
            .bind(TEACHER).fetch_all(&f.pool).await.unwrap();
        assert_eq!(
            messages.len(),
            2,
            "one idempotent digest per actual counted date"
        );
        assert!(messages.iter().all(|m| m.contains("ยังไม่เช็ค 2")),"saved and uncaptured special rosters are scheduled without ordinary virtual coverage: {messages:?}");
        assert_eq!(
            school_attendance::application::finalization::catch_up(
                &f.pool,
                midnight - chrono::Duration::seconds(1),
                4
            )
            .await
            .unwrap(),
            0
        );
        assert_eq!(
            school_attendance::application::finalization::catch_up(&f.pool, midnight, 4)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            progress::ready_through_on_connection(
                &mut *f.pool.acquire().await.unwrap(),
                excluded_date
            )
            .await
            .unwrap(),
            date
        );
        assert!(attendance_closure_complete(&f.pool, special_date)
            .await
            .is_err());
        assert_eq!(
            school_attendance::application::finalization::catch_up(
                &f.pool,
                midnight + chrono::Duration::days(1),
                4
            )
            .await
            .unwrap(),
            1
        );
        let rows:Vec<(Uuid,Uuid,String,String)>=sqlx::query_as("SELECT r.session_id,r.student_id,r.result,r.origin FROM attendance_records r JOIN attendance_sessions s ON s.id=r.session_id WHERE s.academic_term_id=$1 ORDER BY r.session_id,r.student_id")
            .bind(TERM).fetch_all(&f.pool).await.unwrap();
        assert_eq!(
            rows.len(),
            4,
            "only saved counted and explicit special rounds become absences"
        );
        assert!(rows.iter().all(|r| r.2 == "absent" && r.3 == "automatic"));
        assert_eq!(rows.iter().filter(|r| r.0 == saved.id).count(), 2);
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM attendance_sessions WHERE academic_term_id=$1"
            )
            .bind(TERM)
            .fetch_one(&f.pool)
            .await
            .unwrap(),
            5,
            "no ordinary virtual rounds are persisted on missing/false days"
        );
        assert_eq!(
            school_attendance::application::finalization::catch_up(
                &f.pool,
                midnight + chrono::Duration::days(3),
                4
            )
            .await
            .unwrap(),
            0
        );
        progress::require_finalized_through(
            &mut *f.pool.acquire().await.unwrap(),
            TERM,
            special_date,
        )
        .await
        .unwrap();
        assert_eq!(
            progress::ready_through_on_connection(
                &mut *f.pool.acquire().await.unwrap(),
                excluded_date
            )
            .await
            .unwrap(),
            special_date
        );
        assert!(
            score_changes::require_drained(&mut *f.pool.acquire().await.unwrap(), TERM)
                .await
                .is_err()
        );
        assert!(
            attendance_closure_complete(&f.pool, special_date)
                .await
                .is_err(),
            "closure waits for score delivery after finalization"
        );
        crate::adapters::behavior::run(&f.pool).await.unwrap();
        assert!(
            score_changes::pending_on_connection(&mut *f.pool.acquire().await.unwrap(), 100)
                .await
                .unwrap()
                .is_empty(),
            "actual source delivery acknowledges its accepted revisions"
        );
        attendance_closure_complete(&f.pool, special_date)
            .await
            .unwrap();
    }
}
