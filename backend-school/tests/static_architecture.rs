use regex::Regex;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// Inspect the authoritative connection body when a work-entry facade delegates.
// This keeps SQL predicates/query-count checks attached to executed code.
fn extract_source_block(source: &str, marker: &str, hash_line_comments: bool) -> String {
    let lexical = lexical_mask(source, hash_line_comments);
    let start = lexical
        .structural
        .find(marker)
        .unwrap_or_else(|| panic!("missing source block: {marker}"));
    let opening = start + lexical.structural[start..].find('{').unwrap();
    let closing = balanced_delimiter_end(&lexical.structural, opening, b'{', b'}').unwrap();
    source[start..=closing].to_string()
}

fn connection_work_body(source: &str, function: &str) -> String {
    let connection = format!("fn {function}_on_connection(");
    if source.contains(&connection) {
        let facade = extract_source_block(source, &format!("fn {function}("), false);
        assert!(
            facade.contains(&format!("{function}_on_connection(")),
            "facade must delegate to its checked connection body"
        );
        extract_source_block(source, &connection, false)
    } else {
        extract_source_block(source, &format!("fn {function}("), false)
    }
}

#[test]
fn tenancy_normal_dependency_closure_excludes_embedded_migrations() {
    let mut pending = vec!["school-tenancy".to_string()];
    let mut visited = BTreeSet::new();
    while let Some(package) = pending.pop() {
        assert_ne!(
            package, "school-migrations",
            "tenancy must not embed migration SQL through its production dependencies"
        );
        if visited.insert(package.clone()) {
            let manifest = read_source(workspace_crate_dir(&package).join("Cargo.toml"));
            pending.extend(school_dependencies_in_section(&manifest, "dependencies"));
        }
    }
}

#[test]
fn workflow_business_consumers_do_not_inherit_file_platform_implementation() {
    for consumer in ["school-workflow", "school-staff-leave", "school-budget"] {
        let mut pending = vec![consumer.to_string()];
        let mut visited = BTreeSet::new();
        while let Some(package) = pending.pop() {
            assert!(
                !["school-file-platform", "school-workflow-http"].contains(&package.as_str()),
                "{consumer} must not inherit {package} through production dependencies"
            );
            if visited.insert(package.clone()) {
                let manifest = read_source(workspace_crate_dir(&package).join("Cargo.toml"));
                pending.extend(school_dependencies_in_section(&manifest, "dependencies"));
            }
        }
    }
}

#[test]
fn attendance_reads_and_digest_must_not_restore_placeholder_backfill() {
    let runtime = read_source(manifest_dir().join("crates/school-attendance/src/runtime.rs"));
    let adapter = read_source(manifest_dir().join("crates/school-attendance/src/application.rs"));
    let handlers =
        read_source(manifest_dir().join("crates/school-attendance-http/src/handlers.rs"));
    for forbidden in [
        "snapshot_day",
        "attendance_calendar_snapshots",
        "insert_seed",
        "sessions::ensure",
    ] {
        assert!(
            !runtime.contains(forbidden),
            "background runtime must not create attendance placeholders: {forbidden}"
        );
    }
    assert!(!adapter.contains("sessions::ensure"));
    assert!(handlers.contains("/api/attendance/preview"));
    assert!(!handlers.contains("/api/attendance/sessions/open"));
}

fn repo_root() -> PathBuf {
    manifest_dir()
        .parent()
        .expect("backend-school should live under the repository root")
        .to_path_buf()
}

fn workspace_crate_dir(name: &str) -> PathBuf {
    manifest_dir().join("crates").join(name)
}

// Keep contract inventories tied to runtime registrations after their domain move.
// Application composition owns /api; the feature factories own relative paths.
fn route_factory_source<'a>(source: &'a str, factory: &str) -> &'a str {
    let marker = format!("pub fn {factory}()");
    let block = extract_braced_block(source, &marker, false);
    let start = lexical_mask(source, false)
        .structural
        .find(&marker)
        .unwrap();
    // The lexical mask preserves byte positions but hides string literals. Inventory
    // guards need the original URLs and use the mask only to find the closing brace.
    &source[start..start + block.len()]
}

fn academic_transport_routes_source() -> String {
    [
        "core",
        "delivery",
        "assessment",
        "timetable",
        "results",
        "lifecycle",
    ]
    .into_iter()
    .map(|owner| {
        read_source(
            workspace_crate_dir(&format!("school-academic-{owner}-http")).join("src/routes.rs"),
        )
    })
    .collect::<Vec<_>>()
    .join("\n")
}

fn application_route_source() -> String {
    let app = read_source(manifest_dir().join("src/app.rs"));
    let route_path = Regex::new(r#"(\.route\(\s*")(/[^"]*)(")"#).unwrap();
    let mut sources = vec![app.clone()];
    for (mount, file, factory, prefix, owner) in [
        (
            "school_students_http::routes::protected_routes",
            "crates/school-students-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_students_http::",
        ),
        (
            "school_staff_http::http::routes::protected_routes",
            "crates/school-staff-http/src/http/routes.rs",
            "protected_routes",
            "/api",
            "school_staff_http::http::",
        ),
        (
            "school_fonts_http::routes::protected_routes",
            "crates/school-fonts-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_fonts_http::",
        ),
        (
            "school_navigation_http::routes::protected_routes",
            "crates/school-navigation-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_navigation_http::",
        ),
        (
            "school_navigation_http::routes::public_system_routes",
            "crates/school-navigation-http/src/routes.rs",
            "public_system_routes",
            "/api",
            "school_navigation_http::",
        ),
        (
            "school_navigation_http::routes::protected_system_routes",
            "crates/school-navigation-http/src/routes.rs",
            "protected_system_routes",
            "/api",
            "school_navigation_http::",
        ),
        (
            "school_notifications_http::routes::protected_routes",
            "crates/school-notifications-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_notifications_http::",
        ),
        (
            "school_files_http::http::routes::public_routes",
            "crates/school-files-http/src/http/routes.rs",
            "public_routes",
            "/api",
            "school_files_http::http::",
        ),
        (
            "school_files_http::http::routes::protected_routes",
            "crates/school-files-http/src/http/routes.rs",
            "protected_routes",
            "/api",
            "school_files_http::http::",
        ),
        (
            "school_auth_http::http::routes::public_routes",
            "crates/school-auth-http/src/http/routes.rs",
            "public_routes",
            "/api",
            "school_auth_http::http::",
        ),
        (
            "school_auth_http::http::routes::protected_routes",
            "crates/school-auth-http/src/http/routes.rs",
            "protected_routes",
            "/api",
            "school_auth_http::http::",
        ),
        (
            "school_calendar_http::routes::public_routes",
            "crates/school-calendar-http/src/routes.rs",
            "public_routes",
            "/api",
            "school_calendar_http::",
        ),
        (
            "school_calendar_http::routes::protected_routes",
            "crates/school-calendar-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_calendar_http::",
        ),
        (
            "school_calendar_http::routes::management_routes",
            "crates/school-calendar-http/src/routes.rs",
            "management_routes",
            "/api/calendar",
            "school_calendar_http::",
        ),
        (
            "school_certificates_http::routes::public_routes",
            "crates/school-certificates-http/src/routes.rs",
            "public_routes",
            "/api",
            "school_certificates_http::",
        ),
        (
            "school_certificates_http::routes::protected_routes",
            "crates/school-certificates-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_certificates_http::",
        ),
        (
            "school_academic_core_http::routes::academic_routes",
            "crates/school-academic-core-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_core_http::",
        ),
        (
            "school_academic_core_http::routes::academic_routes",
            "crates/school-academic-core-http/src/core.rs",
            "routes",
            "/api/academic",
            "school_academic_core_http::core::",
        ),
        (
            "school_academic_core_http::routes::public_routes",
            "crates/school-academic-core-http/src/routes.rs",
            "public_routes",
            "/api",
            "school_academic_core_http::",
        ),
        (
            "school_academic_core_http::routes::personal_routes",
            "crates/school-academic-core-http/src/routes.rs",
            "personal_routes",
            "/api",
            "school_academic_core_http::",
        ),
        (
            "school_academic_delivery_http::routes::academic_routes",
            "crates/school-academic-delivery-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_delivery_http::",
        ),
        (
            "school_academic_delivery_http::routes::academic_routes",
            "crates/school-academic-delivery-http/src/delivery.rs",
            "routes",
            "/api/academic",
            "school_academic_delivery_http::delivery::",
        ),
        (
            "school_academic_delivery_http::routes::personal_routes",
            "crates/school-academic-delivery-http/src/routes.rs",
            "personal_routes",
            "/api",
            "school_academic_delivery_http::",
        ),
        (
            "school_academic_assessment_http::routes::academic_routes",
            "crates/school-academic-assessment-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_assessment_http::",
        ),
        (
            "school_academic_assessment_http::routes::academic_routes",
            "crates/school-academic-assessment-http/src/gradebook.rs",
            "routes",
            "/api/academic",
            "school_academic_assessment_http::gradebook::",
        ),
        (
            "school_academic_assessment_http::routes::academic_routes",
            "crates/school-academic-assessment-http/src/learner_evaluation.rs",
            "routes",
            "/api/academic",
            "school_academic_assessment_http::learner_evaluation::",
        ),
        (
            "school_academic_assessment_http::routes::personal_routes",
            "crates/school-academic-assessment-http/src/routes.rs",
            "personal_routes",
            "/api",
            "school_academic_assessment_http::",
        ),
        (
            "school_academic_timetable_http::routes::academic_routes",
            "crates/school-academic-timetable-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_timetable_http::",
        ),
        (
            "school_academic_timetable_http::routes::personal_routes",
            "crates/school-academic-timetable-http/src/routes.rs",
            "personal_routes",
            "/api",
            "school_academic_timetable_http::",
        ),
        (
            "school_academic_timetable_http::routes::websocket_routes",
            "crates/school-academic-timetable-http/src/routes.rs",
            "websocket_routes",
            "/ws",
            "school_academic_timetable_http::",
        ),
        (
            "school_academic_results_http::routes::academic_routes",
            "crates/school-academic-results-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_results_http::",
        ),
        (
            "school_academic_results_http::routes::academic_routes",
            "crates/school-academic-results-http/src/results.rs",
            "routes",
            "/api/academic",
            "school_academic_results_http::results::",
        ),
        (
            "school_academic_lifecycle_http::routes::academic_routes",
            "crates/school-academic-lifecycle-http/src/routes.rs",
            "academic_routes",
            "/api/academic",
            "school_academic_lifecycle_http::",
        ),
        (
            "school_academic_lifecycle_http::routes::academic_routes",
            "crates/school-academic-lifecycle-http/src/lifecycle.rs",
            "routes",
            "/api/academic",
            "school_academic_lifecycle_http::lifecycle::",
        ),
        (
            "school_administration_http::routes::settings::public_routes",
            "crates/school-administration-http/src/routes/settings.rs",
            "public_routes",
            "/api",
            "school_administration_http::",
        ),
        (
            "school_administration_http::routes::settings::protected_routes",
            "crates/school-administration-http/src/routes/settings.rs",
            "protected_routes",
            "/api",
            "school_administration_http::",
        ),
        (
            "school_administration_http::routes::lookup::protected_routes",
            "crates/school-administration-http/src/routes/lookup.rs",
            "protected_routes",
            "/api",
            "school_administration_http::",
        ),
        (
            "school_administration_http::routes::facility::facility_routes",
            "crates/school-administration-http/src/routes/facility.rs",
            "facility_routes",
            "/api/facilities",
            "school_administration_http::",
        ),
        (
            "school_administration_http::routes::supply_catalog::supply_catalog_routes",
            "crates/school-administration-http/src/routes/supply_catalog.rs",
            "supply_catalog_routes",
            "/api/supply-catalog",
            "school_administration_http::",
        ),
        (
            "school_auth_http::http::consent::routes::public_routes",
            "crates/school-auth-http/src/http/consent/routes.rs",
            "public_routes",
            "/api",
            "school_auth_http::http::consent::",
        ),
        (
            "school_auth_http::http::consent::routes::protected_routes",
            "crates/school-auth-http/src/http/consent/routes.rs",
            "protected_routes",
            "/api",
            "school_auth_http::http::consent::",
        ),
        (
            "school_students_http::routes::parents::protected_routes",
            "crates/school-students-http/src/routes/parents.rs",
            "protected_routes",
            "/api",
            "school_students_http::",
        ),
        (
            "school_admission_http::routes::admission_public_routes",
            "crates/school-admission-http/src/routes.rs",
            "admission_public_routes",
            "/api/admission",
            "school_admission_http::",
        ),
        (
            "school_admission_http::routes::admission_staff_routes",
            "crates/school-admission-http/src/routes.rs",
            "admission_staff_routes",
            "/api/admission",
            "school_admission_http::",
        ),
        (
            "school_question_bank_http::routes::question_bank_routes",
            "crates/school-question-bank-http/src/routes.rs",
            "question_bank_routes",
            "/api/academic/question-bank",
            "school_question_bank_http::",
        ),
        (
            "school_attendance_http::routes::protected_routes",
            "crates/school-attendance-http/src/routes.rs",
            "protected_routes",
            "",
            "school_attendance_http::",
        ),
        (
            "school_student_care_http::routes::protected_routes",
            "crates/school-student-care-http/src/routes.rs",
            "protected_routes",
            "",
            "school_student_care_http::",
        ),
        (
            "school_behavior_http::routes::protected_routes",
            "crates/school-behavior-http/src/routes.rs",
            "protected_routes",
            "",
            "school_behavior_http::",
        ),
        (
            "school_budget_http::routes::protected_routes",
            "crates/school-budget-http/src/routes.rs",
            "protected_routes",
            "/api",
            "school_budget_http::",
        ),
        (
            "school_supervision_http::routes::protected_routes",
            "crates/school-supervision-http/src/routes.rs",
            "protected_routes",
            "/api/supervision",
            "school_supervision_http::",
        ),
        (
            "school_workflow_http::http::routes::work_routes",
            "crates/school-workflow-http/src/http/work_handlers.rs",
            "routes",
            "/api",
            "school_workflow_http::http::",
        ),
        (
            "school_workflow_http::http::routes::workflow_routes",
            "crates/school-workflow-http/src/http/handlers.rs",
            "routes",
            "/api",
            "school_workflow_http::http::",
        ),
    ] {
        assert!(
            app.contains(&format!("{mount}()")),
            "unmounted route owner: {mount}"
        );
        let source = read_source(manifest_dir().join(file));
        let source = route_factory_source(&source, factory);
        let source = source.replace("crate::", owner);
        let handler = Regex::new(r"\b(handlers(?:_parents)?|session_handlers|request_handlers|work_handlers|websockets|feature_toggles|register_routes)::").unwrap();
        let source = handler.replace_all(&source, |captures: &regex::Captures<'_>| {
            if captures
                .get(0)
                .is_some_and(|m| source[..m.start()].ends_with("::"))
            {
                return captures[0].to_string();
            }
            format!("{owner}{}::", &captures[1])
        });
        sources.push(
            route_path
                .replace_all(&source, |captures: &regex::Captures<'_>| {
                    format!("{}{}{}{}", &captures[1], prefix, &captures[2], &captures[3])
                })
                .into_owned(),
        );
    }
    sources.join("\n")
}

fn school_dependencies_in_section(manifest: &str, section: &str) -> BTreeSet<String> {
    let header = format!("[{section}]");
    let body = manifest
        .split(&header)
        .nth(1)
        .unwrap_or_else(|| panic!("manifest must contain {header}"))
        .split("\n[")
        .next()
        .unwrap_or_default();

    body.lines()
        .filter_map(|line| {
            let name = line.split('#').next()?.split('=').next()?.trim();
            name.starts_with("school-").then(|| name.to_string())
        })
        .collect()
}

#[test]
fn timetable_mutation_handlers_preserve_service_identity_argument_order() {
    let handlers = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable-http/src/handlers/timetable_blocks.rs"),
    ));
    let service = strip_comments(&read_source(
        workspace_crate_dir("school-academic-timetable")
            .join("src/services/timetable_block_service.rs"),
    ));

    // UUID arguments compile even when actor, block, series and current timetable IDs are swapped.
    // Check the HTTP boundary against the service's named parameters, not only its types.
    for operation in [
        "create_ordinary_block",
        "create_synchronized_block",
        "create_structural_blocks",
        "update_block",
        "remove_target",
        "retry_sync",
        "restore_group",
        "deactivate_block",
        "deactivate_series",
        "swap_blocks",
    ] {
        let signature = Regex::new(&format!(r"pub async fn {operation}\s*\(([^)]*)\)")).unwrap();
        let parameters = signature.captures(&service).unwrap();
        let expected: Vec<&str> = parameters[1]
            .split(',')
            .filter_map(|parameter| parameter.split_once(':'))
            .map(|(name, _)| match name.trim() {
                "pool" => "&context.tenant.pool",
                "context" => "&mutation",
                "request" => "payload",
                "block_id" => "block_id",
                "series_id" => "series_id",
                "timetable_id" => "query.timetable_id",
                "row_version" => "query.row_version",
                unexpected => panic!("unmapped {operation} parameter: {unexpected}"),
            })
            .collect();
        let invocation = Regex::new(&format!(
            r"timetable_block_service::{operation}\s*\(([^)]*)\)"
        ))
        .unwrap();
        let arguments = invocation.captures(&handlers).unwrap();
        let actual: Vec<&str> = arguments[1]
            .split(',')
            .map(str::trim)
            .filter(|argument| !argument.is_empty())
            .collect();
        assert_eq!(actual, expected, "{operation} must preserve identity roles");
    }
}

#[test]
fn timetable_isolated_test_context_cannot_enter_production_dependency_or_call_paths() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let production = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("[dev-dependencies]")
        .next()
        .unwrap();
    assert!(!production.lines().any(
        |line| line.starts_with("school-academic-timetable =") && line.contains("test-support")
    ));
    let domain = read_source(workspace_crate_dir("school-academic-timetable").join("Cargo.toml"));
    assert!(domain.contains("test-support = []"));
    assert!(!domain
        .lines()
        .any(|line| line.trim_start().starts_with("default =") && line.contains("test-support")));
    let context = read_source(
        workspace_crate_dir("school-academic-timetable").join("src/collaboration/mutation.rs"),
    );
    assert!(
        context.contains("#[cfg(any(test, feature = \"test-support\"))]\n    pub fn for_tests(")
    );
    for source in list_files(manifest_dir().join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        if source
            .components()
            .any(|part| part.as_os_str() == "integration_tests")
        {
            continue;
        }
        assert!(
            !read_source(&source).contains("TimetableMutationContext::for_tests"),
            "production cannot create isolated collaboration authority: {}",
            source.display()
        );
    }
}

#[test]
fn permission_registry_has_one_workspace_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let crate_root = workspace_crate_dir("school-permissions");
    let wrapper = read_source(crate_root.join("src/registry.rs"));

    assert!(manifest.contains("\"crates/school-permissions\""));
    assert!(manifest.contains("school-permissions = { path = \"crates/school-permissions\" }"));
    assert!(wrapper.contains("include!(\"registry_generated.rs\")"));
    assert!(!manifest_dir().join("src/permissions.rs").exists());
    assert!(!manifest_dir().join("src/permissions").exists());
}

#[test]
fn rust_data_transport_document_dependencies_follow_the_reviewed_policy() {
    let school_manifest = read_source(manifest_dir().join("Cargo.toml"));
    assert!(school_manifest.contains(
        "sqlx = { version = \"0.9.0\", default-features = false, features = [\"runtime-tokio\", \"postgres\", \"macros\", \"migrate\", \"chrono\", \"uuid\", \"bigdecimal\", \"json\", \"tls-native-tls\"] }"
    ));
    let admin_manifest = read_source(repo_root().join("backend-admin/Cargo.toml"));
    assert!(admin_manifest.contains(
        "sqlx = { version = \"0.9.0\", default-features = false, features = [\"runtime-tokio\", \"postgres\", \"macros\", \"migrate\", \"chrono\", \"uuid\", \"json\", \"tls-native-tls\"] }"
    ));
    assert!(school_manifest.contains(
        "reqwest = { version = \"0.13.5\", default-features = false, features = [\"json\", \"native-tls\", \"charset\", \"http2\", \"system-proxy\"] }"
    ));
    assert!(admin_manifest.contains(
        "reqwest = { version = \"0.13.5\", default-features = false, features = [\"json\", \"query\", \"native-tls\", \"charset\", \"http2\", \"system-proxy\"] }"
    ));
    assert!(school_manifest.contains(
        "base64 = { version = \"0.23.1\", default-features = false, features = [\"std\"] }"
    ));
    assert!(school_manifest.contains("lopdf = { version = \"0.46.0\", default-features = false }"));
}

#[test]
fn admin_auth_dependencies_follow_the_reviewed_policy() {
    let admin_manifest = read_source(repo_root().join("backend-admin/Cargo.toml"));
    assert!(!admin_manifest.contains("jsonwebtoken"));
    assert!(admin_manifest.contains(
        "bcrypt = { version = \"0.19.3\", default-features = false, features = [\"std\", \"zeroize\"] }"
    ));
    assert!(!repo_root().join("backend-admin/src/auth/jwt.rs").exists());
    let auth = read_source(repo_root().join("backend-admin/src/portal/auth.rs"));
    let function_source = |marker: &str| {
        let structural = extract_braced_block(&auth, marker, false);
        let start = lexical_mask(&auth, false)
            .structural
            .find(marker)
            .expect("Admin authentication function must exist");
        &auth[start..start + structural.len()]
    };
    let token = function_source("pub fn random_token(");
    assert!(token.contains("[0u8; 32]") && token.contains(".try_fill_bytes("));
    assert!(token.contains("Ok(hex::encode(bytes))"));
    let token_validation = function_source("pub fn valid_token(");
    assert!(token_validation.contains("token.len() == 64"));
    assert!(token_validation.contains("b.is_ascii_hexdigit()"));
    let login_entry = function_source("pub async fn login(");
    assert!(login_entry.contains("login_with_verifier(pool, input,"));
    assert!(login_entry.contains("crate::auth::password_work::verify(password, stored)"));
    let login = function_source("async fn login_with_verifier<");
    assert!(login.contains("INSERT INTO platform_sessions(token_hash,account_id,expires_at)"));
    assert!(login.contains(".bind(digest(&token))"));
    let verification = login
        .find("verifier(input.password, stored).await?")
        .expect("login must verify the owned credential snapshot");
    let before_verification = &login[..verification];
    assert!(before_verification.contains(".fetch_optional(pool)"));
    assert!(!before_verification.contains(".acquire("));
    assert!(!before_verification.contains(".begin("));
    assert!(!before_verification.contains("FOR UPDATE"));
    let transaction = login
        .find("let mut tx = pool.begin().await?")
        .expect("session issuance must use a transaction");
    let revalidation = login
        .find("SELECT id FROM platform_accounts WHERE id=$1 AND email=$2 AND password_hash=$3 AND verified_at IS NOT NULL FOR UPDATE")
        .expect("session issuance must lock and revalidate the exact verified account");
    assert!(login.contains(".bind(snapshot.id).bind(&email).bind(&snapshot.password_hash)"));
    let insertion = login
        .find("INSERT INTO platform_sessions(token_hash,account_id,expires_at)")
        .expect("session insertion must remain owned by the guarded login helper");
    let commit = login.find("tx.commit().await?").expect("login must commit");
    assert!(verification < transaction && transaction < revalidation);
    assert!(revalidation < insertion && insertion < commit);
    assert!(login[revalidation..insertion].contains(".fetch_optional(&mut *tx)"));
    assert!(login[insertion..commit].contains(".execute(&mut *tx)"));
    let authenticate = function_source("pub async fn authenticate(");
    assert!(authenticate.contains("if !valid_token(token)"));
    assert!(authenticate.contains("return Err(PortalError::unauthorized())"));
    assert!(authenticate.contains("JOIN platform_sessions s ON s.account_id=a.id"));
    assert!(authenticate.contains("s.token_hash=$1 AND s.expires_at>now()"));
    assert!(authenticate.contains("a.verified_at IS NOT NULL"));
    assert!(authenticate.contains(".bind(digest(token))"));
    assert!(authenticate.contains(".ok_or_else(PortalError::unauthorized)"));
    let logout = function_source("pub async fn logout(");
    assert!(logout.contains("DELETE FROM platform_sessions WHERE token_hash=$1"));
    assert!(logout.contains(".bind(digest(token))"));
    assert!(!auth.contains("insecure_decode"));
    assert!(!read_source(manifest_dir().join("Cargo.toml")).contains("jsonwebtoken"));
}

#[test]
fn school_auth_crypto_dependencies_follow_the_reviewed_policy() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    assert!(manifest.contains(
        "aes-gcm = { version = \"0.11.1\", default-features = false, features = [\"aes\", \"alloc\", \"zeroize\"] }"
    ));
    assert!(manifest.contains(
        "bcrypt = { version = \"0.19.3\", default-features = false, features = [\"std\", \"zeroize\"] }"
    ));
    assert!(manifest.contains(
        "hmac = { version = \"0.13.0\", default-features = false, features = [\"zeroize\"] }"
    ));
    assert!(manifest.contains(
        "rand = { version = \"0.10.3\", default-features = false, features = [\"sys_rng\"] }"
    ));
    assert!(manifest.contains(
        "sha2 = { version = \"0.11.1\", default-features = false, features = [\"zeroize\"] }"
    ));
    assert!(!manifest
        .lines()
        .any(|line| { line.trim_start().starts_with("sha256 =") }));

    let rand_consumers = backend_rs_files()
        .into_iter()
        .filter(|file| read_source(file).contains("rand::"))
        .map(|file| repo_relative(&file))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        rand_consumers,
        BTreeSet::from([
            "backend-school/crates/school-auth/src/session_crypto.rs".to_string(),
            "backend-school/crates/school-certificates/src/services/proof.rs".to_string(),
            "backend-school/crates/school-crypto/src/lib.rs".to_string(),
        ])
    );

    for relative_path in [
        "crates/school-auth/src/session_crypto.rs",
        "crates/school-certificates/src/services/proof.rs",
        "crates/school-crypto/src/lib.rs",
    ] {
        let source = read_source(manifest_dir().join(relative_path));
        assert!(source.contains("rand::rngs::SysRng"));
        assert!(source.contains(".try_fill_bytes("));
        assert!(!source.contains("rand::rng()"));
        assert!(!source.contains("rand::rngs::OsRng"));
    }
    assert!(
        read_source(manifest_dir().join("crates/school-auth/src/session_crypto.rs"))
            .contains("ServiceUnavailable(\"session_rng\".to_string())")
    );
    assert!(
        read_source(manifest_dir().join("crates/school-crypto/src/lib.rs"))
            .contains("Random number generation failed")
    );
    assert!(
        read_source(manifest_dir().join("crates/school-certificates/src/services/proof.rs"))
            .contains(
                "proof_crypto_error(\"certificate proof randomness unavailable\".to_string())"
            )
    );
}

#[test]
fn workspace_crates_follow_the_approved_dependency_graph() {
    let root = read_source(manifest_dir().join("Cargo.toml"));
    let approved_graph: &[(&str, &[&str])] = &[
        ("school-database", &[]),
        (
            "school-budget",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
                "school-workflow",
            ],
        ),
        (
            "school-budget-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-budget",
                "school-http",
                "school-notifications",
            ],
        ),
        (
            "school-student-care",
            &[
                "school-academic-core",
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-notifications",
                "school-students",
                "school-tenancy",
            ],
        ),
        (
            "school-student-care-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-http",
                "school-notifications",
                "school-student-care",
            ],
        ),
        (
            "school-academic-assessment",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-core",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-delivery",
            &[
                "school-academic-core",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-core-http",
            &[
                "school-academic-core",
                "school-academic-realtime",
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-http",
            ],
        ),
        (
            "school-academic-delivery-http",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-academic-realtime",
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-errors",
                "school-http",
            ],
        ),
        (
            "school-academic-assessment-http",
            &[
                "school-academic-assessment",
                "school-academic-realtime",
                "school-auth",
                "school-auth-context",
                "school-http",
            ],
        ),
        (
            "school-academic-timetable-http",
            &[
                "school-academic-delivery",
                "school-academic-realtime",
                "school-academic-timetable",
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-errors",
                "school-http",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-results-http",
            &[
                "school-academic-realtime",
                "school-academic-results",
                "school-auth",
                "school-auth-context",
                "school-http",
            ],
        ),
        (
            "school-academic-lifecycle-http",
            &[
                "school-academic-lifecycle",
                "school-academic-realtime",
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-errors",
                "school-http",
            ],
        ),
        ("school-academic-realtime", &["school-errors"]),
        (
            "school-academic-lifecycle",
            &[
                "school-academic-assessment",
                "school-academic-core",
                "school-academic-delivery",
                "school-academic-results",
                "school-academic-timetable",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-results",
            &[
                "school-academic-assessment",
                "school-academic-core",
                "school-academic-delivery",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-academic-timetable",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-administration",
            &[
                "school-academic-core",
                "school-auth",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-tenancy",
            ],
        ),
        (
            "school-administration-http",
            &[
                "school-academic-core",
                "school-administration",
                "school-auth",
                "school-auth-context",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-http",
            ],
        ),
        (
            "school-admission",
            &[
                "school-academic-core",
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
            ],
        ),
        (
            "school-admission-http",
            &[
                "school-academic-core",
                "school-admission",
                "school-auth",
                "school-auth-context",
                "school-file-contracts",
                "school-file-platform",
                "school-http",
            ],
        ),
        (
            "school-attendance",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-academic-timetable",
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-notifications",
                "school-tenancy",
            ],
        ),
        (
            "school-attendance-http",
            &[
                "school-attendance",
                "school-auth",
                "school-auth-context",
                "school-file-platform",
                "school-http",
                "school-notifications",
            ],
        ),
        (
            "school-auth",
            &[
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-auth-context",
            &[
                "school-auth",
                "school-authorization",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-auth-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-errors",
                "school-http",
                "school-tenancy",
            ],
        ),
        (
            "school-authorization",
            &["school-database", "school-errors", "school-tenancy"],
        ),
        (
            "school-behavior",
            &[
                "school-academic-core",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-behavior-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-behavior",
                "school-errors",
                "school-http",
                "school-notifications",
            ],
        ),
        (
            "school-calendar",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-notifications",
                "school-tenancy",
            ],
        ),
        (
            "school-calendar-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-calendar",
                "school-http",
                "school-notifications",
            ],
        ),
        (
            "school-certificates",
            &[
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-fonts",
                "school-tenancy",
            ],
        ),
        (
            "school-certificates-http",
            &[
                "school-administration",
                "school-auth",
                "school-auth-context",
                "school-certificates",
                "school-errors",
                "school-file-platform",
                "school-fonts",
                "school-http",
            ],
        ),
        ("school-crypto", &[]),
        ("school-errors", &[]),
        (
            "school-file-platform",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
            ],
        ),
        (
            "school-files-http",
            &[
                "school-administration",
                "school-attendance",
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-budget",
                "school-certificates",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-fonts",
                "school-http",
                "school-question-bank",
                "school-staff",
                "school-staff-leave",
                "school-students",
                "school-tenancy",
                "school-workflow",
            ],
        ),
        (
            "school-fonts",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
            ],
        ),
        (
            "school-fonts-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-file-platform",
                "school-fonts",
                "school-http",
            ],
        ),
        ("school-http", &["school-errors"]),
        (
            "school-migrations",
            &["school-database", "school-permissions"],
        ),
        (
            "school-navigation",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-navigation-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-http",
                "school-navigation",
            ],
        ),
        (
            "school-notifications",
            &["school-database", "school-errors", "school-tenancy"],
        ),
        (
            "school-notifications-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-http",
                "school-notifications",
            ],
        ),
        ("school-permissions", &[]),
        (
            "school-question-bank",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
            ],
        ),
        (
            "school-question-bank-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-file-contracts",
                "school-file-platform",
                "school-http",
                "school-question-bank",
            ],
        ),
        (
            "school-staff",
            &[
                "school-auth",
                "school-authorization",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-tenancy",
            ],
        ),
        (
            "school-students",
            &[
                "school-academic-assessment",
                "school-academic-core",
                "school-academic-timetable",
                "school-auth",
                "school-authorization",
                "school-calendar",
                "school-crypto",
                "school-database",
                "school-errors",
                "school-tenancy",
            ],
        ),
        (
            "school-students-http",
            &[
                "school-academic-assessment",
                "school-academic-core",
                "school-academic-timetable",
                "school-auth",
                "school-auth-context",
                "school-calendar",
                "school-http",
                "school-students",
            ],
        ),
        (
            "school-supervision",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-academic-timetable",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-notifications",
                "school-tenancy",
            ],
        ),
        (
            "school-supervision-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-http",
                "school-notifications",
                "school-supervision",
            ],
        ),
        ("school-tenancy", &[]),
        ("school-test-db", &["school-migrations"]),
        (
            "school-workflow",
            &[
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-notifications",
                "school-tenancy",
            ],
        ),
        (
            "school-workflow-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-file-platform",
                "school-http",
                "school-notifications",
                "school-tenancy",
                "school-workflow",
            ],
        ),
        (
            "school-file-contracts",
            &["school-authorization", "school-errors"],
        ),
        (
            "school-staff-http",
            &[
                "school-auth",
                "school-auth-context",
                "school-authorization",
                "school-errors",
                "school-file-platform",
                "school-http",
                "school-notifications",
                "school-staff",
                "school-staff-file-transfer",
                "school-staff-leave",
                "school-tenancy",
            ],
        ),
        (
            "school-staff-leave",
            &[
                "school-academic-core",
                "school-academic-delivery",
                "school-academic-timetable",
                "school-authorization",
                "school-database",
                "school-errors",
                "school-file-contracts",
                "school-staff",
                "school-tenancy",
                "school-workflow",
            ],
        ),
        ("school-staff-file-transfer", &["school-errors"]),
    ];
    let approved_members: BTreeSet<_> = approved_graph
        .iter()
        .map(|(package, _)| package.to_string())
        .collect();

    for &(package, expected_dependencies) in approved_graph {
        assert!(root.contains(&format!("\"crates/{package}\"")));
        assert!(root.contains(&format!("{package} = {{ path = \"crates/{package}\" }}")));
        let manifest = read_source(workspace_crate_dir(package).join("Cargo.toml"));
        assert!(manifest.contains("[lints]\nworkspace = true"));
        assert!(!manifest.contains("backend-school"));
        assert!(!manifest.contains("path ="));

        let actual = school_dependencies_in_section(&manifest, "dependencies");
        assert!(
            !actual.contains("school-auth-http"),
            "{package} must use school-auth-context for shared request adapters"
        );
        let expected: BTreeSet<_> = expected_dependencies
            .iter()
            .map(|dependency| dependency.to_string())
            .collect();
        assert_eq!(
            actual, expected,
            "unexpected production edges for {package}"
        );
    }

    let declared_members: BTreeSet<_> = root
        .split("[workspace]")
        .nth(1)
        .and_then(|body| body.split("resolver =").next())
        .expect("workspace member list must precede resolver")
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("\"crates/")
                .and_then(|value| value.strip_suffix("\","))
                .map(str::to_string)
        })
        .collect();
    assert_eq!(declared_members, approved_members);
    assert!(!school_dependencies_in_section(&root, "dependencies").contains("school-test-db"));
    assert!(school_dependencies_in_section(&root, "dev-dependencies").contains("school-test-db"));

    let permissions = read_source(workspace_crate_dir("school-permissions").join("Cargo.toml"));
    let migrations = read_source(workspace_crate_dir("school-migrations").join("Cargo.toml"));
    let errors = read_source(workspace_crate_dir("school-errors").join("Cargo.toml"));
    let http = read_source(workspace_crate_dir("school-http").join("Cargo.toml"));
    let authorization = read_source(workspace_crate_dir("school-authorization").join("Cargo.toml"));
    let auth = read_source(workspace_crate_dir("school-auth").join("Cargo.toml"));
    let academic_core = read_source(workspace_crate_dir("school-academic-core").join("Cargo.toml"));
    let tenancy = read_source(workspace_crate_dir("school-tenancy").join("Cargo.toml"));
    let file_platform = read_source(workspace_crate_dir("school-file-platform").join("Cargo.toml"));
    let crypto = read_source(workspace_crate_dir("school-crypto").join("Cargo.toml"));
    let fonts = read_source(workspace_crate_dir("school-fonts").join("Cargo.toml"));
    let fonts_http = read_source(workspace_crate_dir("school-fonts-http").join("Cargo.toml"));
    let certificates = read_source(workspace_crate_dir("school-certificates").join("Cargo.toml"));
    let test_db = read_source(workspace_crate_dir("school-test-db").join("Cargo.toml"));
    let authorization_source = list_files(
        workspace_crate_dir("school-authorization").join("src"),
        |path| path.extension().is_some_and(|extension| extension == "rs"),
    )
    .into_iter()
    .map(read_source)
    .collect::<String>();
    let root_package_dependency = Regex::new(r"(?m)^\s*backend-school\s*=")
        .expect("root package dependency regex should compile");

    assert!(root.contains("members = ["));
    assert!(root.contains("\"crates/school-permissions\""));
    assert!(root.contains("\"crates/school-migrations\""));
    assert!(root.contains("\"crates/school-errors\""));
    assert!(root.contains("\"crates/school-http\""));
    assert!(root.contains("\"crates/school-authorization\""));
    assert!(root.contains("\"crates/school-auth\""));
    assert!(root.contains("\"crates/school-academic-core\""));
    assert!(root.contains("\"crates/school-tenancy\""));
    assert!(root.contains("\"crates/school-file-platform\""));
    assert!(root.contains("\"crates/school-crypto\""));
    assert!(root.contains("\"crates/school-fonts\""));
    assert!(root.contains("\"crates/school-certificates\""));
    assert!(root.contains("\"crates/school-test-db\""));
    assert!(root.contains("school-permissions = { path = \"crates/school-permissions\" }"));
    assert!(root.contains("school-migrations = { path = \"crates/school-migrations\" }"));

    for manifest in [
        &permissions,
        &migrations,
        &errors,
        &http,
        &authorization,
        &auth,
        &academic_core,
        &tenancy,
        &file_platform,
        &crypto,
        &fonts,
        &certificates,
        &test_db,
    ] {
        assert!(manifest.contains("[lints]\nworkspace = true"));
        assert!(!root_package_dependency.is_match(manifest));
        assert!(!manifest.contains("path ="));
    }

    assert!(!permissions.contains("school-migrations"));
    assert!(migrations.contains("school-permissions = { workspace = true }"));
    assert!(!errors.contains("axum"));
    assert!(http.contains("school-errors = { workspace = true }"));
    assert!(authorization.contains("school-errors = { workspace = true }"));
    assert!(!authorization.contains("school-http"));
    assert!(!authorization_source.contains("SessionCache"));
    assert!(!authorization_source.contains("modules::auth"));
    let auth_dependencies = auth
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[dev-dependencies]").next())
        .expect("auth manifest must keep dependency sections");
    let auth_dev_dependencies = auth
        .split("[dev-dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[lints]").next())
        .expect("auth manifest must keep dev dependencies");
    for required in [
        "school-authorization",
        "school-crypto",
        "school-errors",
        "school-tenancy",
    ] {
        assert!(auth_dependencies.contains(required));
    }
    for forbidden in [
        "axum",
        "school-file-platform",
        "school-http",
        "school-test-db",
    ] {
        assert!(!auth_dependencies.contains(forbidden));
    }
    assert!(auth_dev_dependencies.contains("school-test-db = { workspace = true }"));
    let academic_core_dependencies = academic_core
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[dev-dependencies]").next())
        .expect("Academic Core manifest must keep dependency sections");
    let academic_core_dev_dependencies = academic_core
        .split("[dev-dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[lints]").next())
        .expect("Academic Core manifest must keep dev dependencies");
    for required in ["school-authorization", "school-errors"] {
        assert!(academic_core_dependencies.contains(required));
    }
    for forbidden in [
        "axum",
        "school-auth =",
        "school-certificates",
        "school-file-platform",
        "school-fonts",
        "school-http",
        "school-test-db",
    ] {
        assert!(!academic_core_dependencies.contains(forbidden));
    }
    assert!(academic_core_dev_dependencies.contains("school-test-db = { workspace = true }"));
    assert!(test_db.contains("school-migrations = { workspace = true }"));
    assert!(!tenancy.contains("school-migrations"));
    assert!(!tenancy.contains("school-authorization"));
    assert!(!tenancy.contains("school-http"));
    let file_platform_dependencies = file_platform
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[dev-dependencies]").next())
        .expect("File Platform manifest must keep dependency sections");
    let file_platform_dev_dependencies = file_platform
        .split("[dev-dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[lints]").next())
        .expect("File Platform manifest must keep dev dependencies");
    for forbidden in [
        "axum",
        "school-auth",
        "school-certificates",
        "school-fonts",
        "school-test-db",
    ] {
        assert!(!file_platform_dependencies
            .lines()
            .any(|line| line.trim_start().starts_with(&format!("{forbidden} ="))));
    }
    assert!(file_platform_dev_dependencies.contains("school-test-db = { workspace = true }"));
    let crypto_dependencies = crypto
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[lints]").next())
        .expect("crypto manifest must keep dependency sections");
    assert!(!crypto_dependencies.contains("school-"));
    assert!(crypto.contains("test-support = []"));
    let font_dependencies = school_dependencies_in_section(&fonts, "dependencies");
    for required in [
        "school-authorization",
        "school-errors",
        "school-file-contracts",
    ] {
        assert!(font_dependencies.contains(required));
    }
    assert!(!font_dependencies.contains("school-certificates"));
    assert!(!font_dependencies.contains("school-file-platform"));
    let font_http_dependencies = school_dependencies_in_section(&fonts_http, "dependencies");
    assert!(font_http_dependencies.contains("school-fonts"));
    assert!(font_http_dependencies.contains("school-file-platform"));
    let certificate_dependencies = certificates
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[dev-dependencies]").next())
        .expect("certificate manifest must keep dependency sections");
    for required in [
        "school-authorization",
        "school-crypto",
        "school-errors",
        "school-file-platform",
        "school-fonts",
    ] {
        assert!(certificate_dependencies.contains(required));
    }
    assert!(!certificate_dependencies.contains("school-test-db"));
    for runtime_manifest in [&permissions, &errors, &http] {
        assert!(!runtime_manifest.contains("school-test-db"));
    }
    assert!(!school_dependencies_in_section(&migrations, "dependencies").contains("school-test-db"));
    assert_eq!(
        school_dependencies_in_section(&migrations, "dev-dependencies"),
        BTreeSet::from(["school-behavior".to_string(), "school-test-db".to_string()]),
        "Migration preservation fixtures may use the owned database and Behavior providers only as dev dependencies"
    );
    assert!(
        !school_dependencies_in_section(&authorization, "dependencies").contains("school-test-db")
    );
    assert_eq!(
        school_dependencies_in_section(&authorization, "dev-dependencies"),
        BTreeSet::from(["school-test-db".to_string()]),
        "Authorization may use its owned database fixture only as a dev dependency"
    );
    assert!(!manifest_dir().join("src/db/permission_cache.rs").exists());
    assert!(!manifest_dir().join("src/middleware/permission.rs").exists());

    for file in list_files(manifest_dir().join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = read_source(&file);
        let legacy_cache = ["crate::db", "::permission_cache"].concat();
        let legacy_permission = ["crate::middleware", "::permission"].concat();
        assert!(!source.contains(&legacy_cache));
        assert!(!source.contains(&legacy_permission));
    }
}

#[test]
fn shared_errors_and_final_domain_facades_keep_narrow_boundaries() {
    let root_manifest = read_source(manifest_dir().join("Cargo.toml"));
    let error_manifest = read_source(workspace_crate_dir("school-errors").join("Cargo.toml"));
    let errors = read_source(workspace_crate_dir("school-errors").join("src/lib.rs"));
    let certificate_request = read_source(
        workspace_crate_dir("school-certificates").join("src/services/request_service.rs"),
    );
    let admission = read_source(workspace_crate_dir("school-admission").join("src/lib.rs"));
    let admission_services =
        read_source(workspace_crate_dir("school-admission").join("src/services.rs"));
    let assessment_adapter =
        read_source(manifest_dir().join("src/integration_tests/academic/assessment_adapter.rs"));
    let gradebook_adapter =
        read_source(manifest_dir().join("src/integration_tests/academic/gradebook/services.rs"));

    assert!(!error_manifest.contains("http ="));
    assert!(!errors.contains("StatusCode"));
    assert!(!errors.contains("ResourceLocked"));
    assert!(!errors.contains("fn status_code"));
    assert!(!errors.contains("fn public_message"));
    assert!(certificate_request.contains("CertificateServiceError"));
    assert!(certificate_request.contains("ResourceLocked"));

    assert!(!admission.contains("pub mod models"));
    assert!(!admission.contains("pub mod services"));
    assert!(admission_services.contains("mod pii;"));
    assert!(!admission_services.contains("pub mod pii;"));
    for adapter in [assessment_adapter, gradebook_adapter] {
        assert!(!adapter.contains("pub use"));
    }

    let application_dependencies = root_manifest
        .rsplit_once("[package]")
        .expect("workspace root must retain an application package")
        .1
        .split("[dependencies]")
        .nth(1)
        .expect("application package must declare dependencies")
        .split("\n[")
        .next()
        .unwrap_or_default();
    for moved_dependency in [
        "aws-config",
        "aws-credential-types",
        "aws-sdk-s3",
        "image",
        "lopdf",
        "mime_guess",
        "sha256",
        "tokio-stream",
        "ttf-parser",
        "zeroize",
    ] {
        assert!(
            !application_dependencies.lines().any(|line| line
                .trim_start()
                .starts_with(&format!("{moved_dependency} ="))),
            "application dependency `{moved_dependency}` belongs to an extracted owner"
        );
    }
}

#[test]
fn school_academic_core_is_the_single_core_domain_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let crate_root = workspace_crate_dir("school-academic-core");

    assert!(manifest.contains("\"crates/school-academic-core\""));
    assert!(manifest.contains("school-academic-core = { path = \"crates/school-academic-core\" }"));
    for owner in ["models.rs", "services.rs"] {
        assert!(!manifest_dir()
            .join("src/modules/academic/core")
            .join(owner)
            .exists());
        assert!(crate_root.join("src").join(owner).exists());
    }
    for adapter in ["schema_tests.rs", "services_tests.rs"] {
        assert!(manifest_dir()
            .join("src/integration_tests/academic/core")
            .join(adapter)
            .exists());
    }

    let mut boundary_violations = Vec::new();
    for file in list_files(crate_root.join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
        for forbidden in [
            "crate::AppState",
            "backend_school::",
            "modules::academic",
            "school_academic_lifecycle",
        ] {
            if source.contains(forbidden) {
                boundary_violations.push(format!("{}: {forbidden}", relative(&file)));
            }
        }
    }
    assert!(
        boundary_violations.is_empty(),
        "Academic Core must not depend on the application or upper academic domains:\n{}",
        boundary_violations.join("\n")
    );

    let lower_domain_roots = [
        "crates/school-academic-delivery/src",
        "crates/school-academic-assessment/src",
        "crates/school-academic-results/src",
        "crates/school-academic-timetable/src",
    ];
    let mut lifecycle_violations = Vec::new();
    for root in lower_domain_roots {
        for file in list_files(manifest_dir().join(root), |path| {
            path.extension().is_some_and(|extension| extension == "rs")
                && !path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem.ends_with("_tests"))
        }) {
            let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
            for forbidden in ["academic::lifecycle", "super::super::lifecycle"] {
                if source.contains(forbidden) {
                    lifecycle_violations.push(format!("{}: {forbidden}", relative(&file)));
                }
            }
        }
    }
    assert!(
        lifecycle_violations.is_empty(),
        "lower academic domains must communicate through Core-owned contracts, not Lifecycle:\n{}",
        lifecycle_violations.join("\n")
    );
}

#[test]
fn academic_delivery_and_timetable_have_acyclic_workspace_owners() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let delivery_root = workspace_crate_dir("school-academic-delivery");
    let timetable_root = workspace_crate_dir("school-academic-timetable");

    for crate_name in ["school-academic-delivery", "school-academic-timetable"] {
        assert!(manifest.contains(&format!("\"crates/{crate_name}\"")));
        assert!(manifest.contains(&format!(
            "{crate_name} = {{ path = \"crates/{crate_name}\" }}"
        )));
    }

    let delivery_manifest = read_source(delivery_root.join("Cargo.toml"));
    let timetable_manifest = read_source(timetable_root.join("Cargo.toml"));
    assert!(delivery_manifest.contains("school-academic-core = { workspace = true }"));
    assert!(!delivery_manifest.contains("school-academic-timetable"));
    assert!(timetable_manifest.contains("school-academic-core = { workspace = true }"));
    assert!(timetable_manifest.contains("school-academic-delivery = { workspace = true }"));
    for crate_manifest in [&delivery_manifest, &timetable_manifest] {
        assert!(crate_manifest.contains("[lints]\nworkspace = true"));
        assert!(!crate_manifest.contains("backend-school"));
    }

    for (crate_root, forbidden) in [
        (
            &delivery_root,
            [
                "crate::AppState",
                "backend_school::",
                "modules::academic",
                "school_academic_timetable",
            ],
        ),
        (
            &timetable_root,
            [
                "crate::AppState",
                "backend_school::",
                "modules::academic",
                "school_academic_lifecycle",
            ],
        ),
    ] {
        let mut violations = Vec::new();
        for file in list_files(crate_root.join("src"), |path| {
            path.extension().is_some_and(|extension| extension == "rs")
        }) {
            let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
            for token in forbidden {
                if source.contains(token) {
                    violations.push(format!("{}: {token}", relative(&file)));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "academic crate boundary violations:\n{}",
            violations.join("\n")
        );
    }

    for old_delivery_owner in [
        "src/modules/academic/delivery/models.rs",
        "src/modules/academic/delivery/services/activities.rs",
        "src/modules/academic/delivery/services/change_sets.rs",
        "src/modules/academic/delivery/services/groups.rs",
        "src/modules/academic/delivery/services/offerings.rs",
        "src/modules/academic/delivery/services/opening.rs",
        "src/modules/academic/delivery/services/roster_memberships.rs",
        "src/modules/academic/delivery/services/teacher_handoff.rs",
        "src/modules/academic/delivery/services/workspaces.rs",
        "src/modules/academic/services/effective_teacher_service.rs",
    ] {
        assert!(!manifest_dir().join(old_delivery_owner).exists());
    }
    for old_timetable_owner in [
        "src/modules/academic/models/timetable.rs",
        "src/modules/academic/models/timetable_block.rs",
        "src/modules/academic/models/timetable_version.rs",
        "src/modules/academic/services/timetable_block_conflicts.rs",
        "src/modules/academic/services/timetable_block_queries.rs",
        "src/modules/academic/services/timetable_block_service.rs",
        "src/modules/academic/services/timetable_block_sync.rs",
        "src/modules/academic/services/timetable_realtime_service.rs",
        "src/modules/academic/services/timetable_template_service.rs",
        "src/modules/academic/services/timetable_version_service.rs",
    ] {
        assert!(!manifest_dir().join(old_timetable_owner).exists());
    }
}

#[test]
fn academic_assessment_and_results_have_acyclic_workspace_owners() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let assessment_root = workspace_crate_dir("school-academic-assessment");
    let results_root = workspace_crate_dir("school-academic-results");
    let delivery_root = workspace_crate_dir("school-academic-delivery");

    for crate_name in ["school-academic-assessment", "school-academic-results"] {
        assert!(manifest.contains(&format!("\"crates/{crate_name}\"")));
        assert!(manifest.contains(&format!(
            "{crate_name} = {{ path = \"crates/{crate_name}\" }}"
        )));
    }

    let assessment_manifest = read_source(assessment_root.join("Cargo.toml"));
    let results_manifest = read_source(results_root.join("Cargo.toml"));
    let delivery_manifest = read_source(delivery_root.join("Cargo.toml"));
    assert!(assessment_manifest.contains("school-academic-core = { workspace = true }"));
    assert!(!assessment_manifest.contains("school-academic-results"));
    assert!(results_manifest.contains("school-academic-core = { workspace = true }"));
    assert!(results_manifest.contains("school-academic-assessment = { workspace = true }"));
    // Results composes public Delivery evidence; the provider must not depend back
    // on Results or import Assessment implementation details to perform that work.
    assert!(results_manifest.contains("school-academic-delivery = { workspace = true }"));
    assert!(results_manifest.contains("\"school-academic-delivery/api-docs\""));
    assert!(!delivery_manifest.contains("school-academic-results"));
    assert!(!delivery_manifest.contains("school-academic-assessment"));
    for crate_manifest in [&assessment_manifest, &results_manifest] {
        assert!(crate_manifest.contains("[lints]\nworkspace = true"));
        assert!(!crate_manifest.contains("backend-school"));
    }

    let boundaries: [(&PathBuf, &[&str]); 3] = [
        (
            &assessment_root,
            &[
                "crate::AppState",
                "backend_school::",
                "modules::academic",
                "school_academic_results",
                "school_academic_timetable",
                "school_academic_lifecycle",
            ],
        ),
        (
            &results_root,
            &[
                "crate::AppState",
                "backend_school::",
                "modules::academic",
                "school_academic_timetable",
                "school_academic_lifecycle",
            ],
        ),
        (
            &delivery_root,
            &["school_academic_results", "school_academic_assessment"],
        ),
    ];
    for (crate_root, forbidden) in boundaries {
        let mut violations = Vec::new();
        for file in list_files(crate_root.join("src"), |path| {
            path.extension().is_some_and(|extension| extension == "rs")
        }) {
            let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
            for &token in forbidden {
                if source.contains(token) {
                    violations.push(format!("{}: {token}", relative(&file)));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "academic Assessment/Results crate boundary violations:\n{}",
            violations.join("\n")
        );
    }

    for old_assessment_owner in [
        "src/modules/academic/models/assessment.rs",
        "src/modules/academic/services/assessment_service.rs",
        "src/modules/academic/gradebook/models.rs",
        "src/modules/academic/gradebook/services/confirmations.rs",
        "src/modules/academic/gradebook/services/controls.rs",
        "src/modules/academic/gradebook/services/items.rs",
        "src/modules/academic/gradebook/services/scores.rs",
        "src/modules/academic/gradebook/services/workspace.rs",
        "src/modules/academic/learner_evaluation/models.rs",
        "src/modules/academic/learner_evaluation/services.rs",
        "src/policies/assessment_access_policy.rs",
        "src/policies/gradebook_access_policy.rs",
        "src/policies/learner_evaluation_access_policy.rs",
    ] {
        assert!(!manifest_dir().join(old_assessment_owner).exists());
    }
    for old_results_owner in [
        "src/modules/academic/results/models.rs",
        "src/modules/academic/results/services.rs",
        "src/policies/academic_result_access_policy.rs",
        "src/policies/academic_aggregate_access_policy.rs",
    ] {
        assert!(!manifest_dir().join(old_results_owner).exists());
    }
}

#[test]
fn academic_teacher_responsibility_consumes_delivery_ids_without_episode_or_snapshot_fallback() {
    for relative in [
        "crates/school-academic-assessment/src/assessment/services.rs",
        "crates/school-academic-assessment/src/policy/assessment.rs",
        "crates/school-academic-assessment/src/policy/learner_evaluation.rs",
        "crates/school-academic-assessment/src/gradebook/services.rs",
        "crates/school-academic-assessment/src/gradebook/services/workspace.rs",
        "crates/school-academic-assessment/src/learner_evaluation/services.rs",
        "crates/school-academic-assessment/src/learner_evaluation/services/entry.rs",
        "crates/school-academic-assessment/src/learner_evaluation/services/confirmation.rs",
        "crates/school-academic-assessment/src/learner_evaluation/services/locking.rs",
        "crates/school-academic-results/src/services/course_preparation.rs",
        "crates/school-academic-results/src/services/activities.rs",
        "crates/school-academic-results/src/services/readiness.rs",
        "crates/school-academic-results/src/services/locking.rs",
        "crates/school-academic-results/src/services/effective_results.rs",
    ] {
        let source = read_source(manifest_dir().join(relative));
        for forbidden in [
            "learning_group_teachers",
            "academic_delivery_versions",
            "snapshot->'offerings'",
        ] {
            assert!(
                !source.contains(forbidden),
                "{relative} must consume Delivery's typed assignment provider: {forbidden}"
            );
        }
    }
}

#[test]
fn homeroom_delivery_workspace_keeps_database_reads_bounded_and_set_based() {
    let source = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/workspaces.rs"),
    ));
    let workspace = extract_braced_block(
        &source,
        "pub async fn homeroom_delivery_workspace_with_timing",
        false,
    );

    assert!(workspace.contains("join_context_and_homeroom_reads"));
    assert!(!workspace.contains("else if let Some(draft)"));

    assert!(workspace.contains("finish_homeroom_delivery_workspace("));
    let finish = extract_braced_block(
        &source,
        "async fn finish_homeroom_delivery_workspace",
        false,
    );
    assert!(finish.contains("current::visible_workspace_on_connection"));
    assert!(finish.contains("source.offerings"));
    assert!(!finish.contains("versions::"));
    assert!(!source.contains("academic_delivery_versions"));
    assert!(!workspace.contains("academic_timetable_blocks"));
    assert!(!workspace.contains("learning_group_teachers"));
    assert!(!finish.contains("academic_timetable_blocks"));
    assert!(!finish.contains("learning_group_teachers"));
    assert!(!source.contains("(SELECT count(*)::bigint"));
}

#[test]
fn academic_lifecycle_has_one_top_level_workspace_owner_and_typed_external_ports() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let lifecycle_root = workspace_crate_dir("school-academic-lifecycle");

    assert!(manifest.contains("\"crates/school-academic-lifecycle\""));
    assert!(manifest
        .contains("school-academic-lifecycle = { path = \"crates/school-academic-lifecycle\" }"));

    let lifecycle_manifest = read_source(lifecycle_root.join("Cargo.toml"));
    for dependency in [
        "school-academic-core",
        "school-academic-delivery",
        "school-academic-timetable",
        "school-academic-assessment",
        "school-academic-results",
    ] {
        assert!(lifecycle_manifest.contains(&format!("{dependency} = {{ workspace = true }}")));
    }
    assert!(lifecycle_manifest.contains("[lints]\nworkspace = true"));
    assert!(!lifecycle_manifest.contains("backend-school"));

    let mut crate_violations = Vec::new();
    for file in list_files(lifecycle_root.join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
        for forbidden in [
            "crate::AppState",
            "backend_school::",
            "crate::modules",
            "modules::academic",
            "modules::supervision",
        ] {
            if source.contains(forbidden) {
                crate_violations.push(format!("{}: {forbidden}", relative(&file)));
            }
        }
    }
    assert!(
        crate_violations.is_empty(),
        "Lifecycle must depend on public crates and typed ports, not application modules:\n{}",
        crate_violations.join("\n")
    );

    for lower_crate in [
        "school-academic-core",
        "school-academic-delivery",
        "school-academic-timetable",
        "school-academic-assessment",
        "school-academic-results",
    ] {
        let lower_manifest = read_source(workspace_crate_dir(lower_crate).join("Cargo.toml"));
        assert!(!lower_manifest.contains("school-academic-lifecycle"));
    }

    assert!(!manifest_dir()
        .join("src/modules/academic/lifecycle/models.rs")
        .exists());
    assert!(!manifest_dir()
        .join("src/modules/academic/lifecycle/models")
        .exists());
    assert!(!manifest_dir()
        .join("src/modules/academic/lifecycle/services")
        .exists());

    let port = read_source(lifecycle_root.join("src/ports.rs"));
    assert!(port.contains("trait ExternalLifecyclePort"));
    assert!(port.contains("pending_exam_work"));
    assert!(port.contains("pending_supervision_work"));
    assert!(port.contains("apply_exam_preparation"));
    assert!(port.contains("apply_supervision_preparation"));

    let adapter = read_source(manifest_dir().join("src/adapters/academic_lifecycle.rs"));
    assert!(adapter.contains("impl ExternalLifecyclePort"));
    assert!(adapter.contains("school_academic_assessment::exam_schedule::services"));
    assert!(adapter.contains("school_supervision::services"));
}

#[test]
fn eligible_satellite_domains_have_singular_workspace_owners() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let admitted = [
        "school-admission",
        "school-supervision",
        "school-staff",
        "school-calendar",
        "school-behavior",
        "school-student-care",
        "school-question-bank",
        "school-workflow",
        "school-students",
    ];

    for package in admitted {
        assert!(
            manifest.contains(&format!("\"crates/{package}\"")),
            "missing admitted satellite workspace member {package}"
        );
        assert!(manifest.contains(&format!("{package} = {{ path = \"crates/{package}\" }}")));

        let crate_root = workspace_crate_dir(package);
        let crate_manifest = read_source(crate_root.join("Cargo.toml"));
        assert!(crate_manifest.contains("[lints]\nworkspace = true"));
        assert!(!crate_manifest.contains("backend-school"));

        let mut violations = Vec::new();
        for file in list_files(crate_root.join("src"), |path| {
            path.extension().is_some_and(|extension| extension == "rs")
        }) {
            let source = strip_comments(&strip_cfg_test_modules(&read_source(&file)));
            for forbidden in [
                "crate::AppState",
                "backend_school::",
                "crate::modules",
                "crate::policies",
                "crate::utils",
                "crate::scheduling",
            ] {
                if source.contains(forbidden) {
                    violations.push(format!("{}: {forbidden}", relative(&file)));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "satellite crate must use only public package contracts:\n{}",
            violations.join("\n")
        );
    }

    for removed_owner in [
        "src/modules/admission/models.rs",
        "src/modules/admission/models",
        "src/modules/admission/services.rs",
        "src/modules/admission/services",
        "src/modules/supervision/models.rs",
        "src/modules/supervision/services.rs",
        "src/modules/staff/models.rs",
        "src/modules/staff/services.rs",
        "src/modules/question_bank/models.rs",
        "src/modules/question_bank/services.rs",
        "src/modules/work/services.rs",
        "src/modules/workflow/models.rs",
        "src/modules/workflow/services.rs",
        "src/modules/students/models.rs",
        "src/modules/students/services.rs",
        "src/modules/calendar/models.rs",
    ] {
        assert!(
            !manifest_dir().join(removed_owner).exists(),
            "satellite production owner remains in application: {removed_owner}"
        );
    }

    let parents =
        read_source(manifest_dir().join("crates/school-students/src/parents/services.rs"));
    assert!(parents.contains("crate::models"));
    assert!(parents.contains("school_calendar"));
    assert!(parents.contains("exam_schedule_service"));
}

#[test]
fn school_test_db_is_a_dev_only_workspace_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let dependencies = manifest
        .split("[dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[dev-dependencies]").next())
        .expect("root manifest must keep dependency sections");
    let dev_dependencies = manifest
        .split("[dev-dependencies]")
        .nth(1)
        .and_then(|rest| rest.split("[lints]").next())
        .expect("root manifest must keep dev dependencies");

    assert!(manifest.contains("\"crates/school-test-db\""));
    assert!(!dependencies.contains("school-test-db"));
    assert!(dev_dependencies.contains("school-test-db = { workspace = true }"));
    assert!(!manifest_dir().join("src/test_helpers.rs").exists());
    for file in list_files(manifest_dir().join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let legacy_test_helper = ["crate::test", "_helpers"].concat();
        assert!(!read_source(&file).contains(&legacy_test_helper));
    }
}

#[test]
fn school_tenancy_is_the_single_tenant_runtime_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));

    assert!(manifest.contains("\"crates/school-tenancy\""));
    assert!(manifest.contains("school-tenancy = { path = \"crates/school-tenancy\" }"));
    assert!(!manifest_dir().join("src/db/admin_client.rs").exists());
    assert!(!manifest_dir().join("src/db/pool_manager.rs").exists());
    assert!(!manifest_dir().join("src/db/school_mapping.rs").exists());

    let request_adapter =
        read_source(manifest_dir().join("crates/school-auth-context/src/tenant.rs"));
    let pool_manager =
        read_source(workspace_crate_dir("school-tenancy").join("src/pool_manager.rs"));
    assert!(request_adapter.contains("HeaderMap"));
    assert!(request_adapter.contains("TenantOriginPolicy"));
    assert!(!request_adapter.contains("struct TenantContext"));
    let tenancy_api = read_source(workspace_crate_dir("school-tenancy").join("src/lib.rs"));
    let managed_pool =
        read_source(workspace_crate_dir("school-tenancy").join("src/tenant_pool.rs"));
    let startup = read_source(manifest_dir().join("src/main.rs"));
    assert!(pool_manager.contains("statement_cache_capacity(100)"));
    // Configuration and the physical budget belong to the provider. The application
    // validates environment allocations before constructing the one runtime manager.
    for required in [
        "pub struct PoolManagerConfig",
        "pub fn from_env() -> Result<Self, String>",
        "runtime_connections: setting(\"TENANT_RUNTIME_CONNECTIONS\", 40,",
        "per_tenant: setting(\"TENANT_POOL_MAX_CONNECTIONS\", 10,",
        "runtime_connections: 40",
        "per_tenant: 10",
        "config.runtime_connections + reserved > server",
        "config.per_tenant > config.runtime_connections",
        "budget: Arc::new(Semaphore::new(config.runtime_connections as usize))",
        "max_connections_per_school: config.per_tenant",
        ".max_connections(self.max_connections_per_school)",
        ".try_acquire_many_owned(self.max_connections_per_school)",
    ] {
        assert!(
            pool_manager.contains(required),
            "tenant budget owner is missing {required}"
        );
    }
    assert!(startup.contains("PoolManagerConfig::from_env()"));
    assert!(startup.contains("PoolManager::with_config("));
    assert!(startup.contains("pool_manager_config,"));
    assert!(startup.contains("adapters::tenant_schema::verify_tenant_schema"));
    assert!(tenancy_api.contains("pub use pool_manager::{"));
    assert!(tenancy_api.contains("PoolManagerConfig"));
    assert!(tenancy_api.contains("pub use tenant_pool::{"));
    for exported in [
        "TenantPool",
        "TenantPoolRetention",
        "ObservedConnection",
        "ObservedTransaction",
    ] {
        assert!(tenancy_api.contains(exported));
    }
    assert!(tenancy_api.contains("pub pool: TenantPool"));
    assert!(managed_pool.contains("pub struct TenantPool"));
    assert!(managed_pool.contains("lease: Option<Arc<Lease>>"));
    assert!(pool_manager.contains("e.lease.strong_count() == 0"));
    assert!(pool_manager.contains("pool_ttl: Duration::from_secs(1800)"));
}

#[test]
fn staff_capabilities_and_file_contracts_have_singular_provider_owners() {
    let staff_root = workspace_crate_dir("school-staff");
    let staff = read_source(staff_root.join("src/lib.rs"));
    for removed in ["http", "leave", "file_transfer"] {
        assert!(!staff.contains(&format!("pub mod {removed};")));
        assert!(!staff_root.join(format!("src/{removed}.rs")).exists());
        assert!(!staff_root.join(format!("src/{removed}")).exists());
    }
    let achievement = read_source(staff_root.join("src/achievement.rs"));
    assert!(achievement.contains("pub mod services;"));
    assert!(achievement.contains("pub mod access_policy;"));
    assert!(!achievement.contains("pub mod http;"));
    assert!(!staff_root.join("src/achievement/http.rs").exists());
    assert!(!staff_root.join("src/achievement/http").exists());

    let transport = workspace_crate_dir("school-staff-http");
    for (path, state) in [
        ("http/routes.rs", "StaffHttpState"),
        ("achievement/routes.rs", "StaffHttpState"),
        ("leave.rs", "LeaveHttpState"),
        ("file_transfer.rs", "FileTransferHttpState"),
    ] {
        let source = read_source(transport.join("src").join(path));
        assert!(source.contains(&format!("Router<{state}>")));
        assert!(!source.contains("AppState"));
    }
    let projections = read_source(manifest_dir().join("src/http_state.rs"));
    for state in [
        "school_staff_http::http::state::StaffHttpState",
        "school_staff_http::leave::LeaveHttpState",
        "school_staff_http::file_transfer::FileTransferHttpState",
    ] {
        assert!(projections.contains(&format!("impl FromRef<AppState> for {state}")));
    }
    let startup = read_source(manifest_dir().join("src/main.rs"));
    assert!(startup.contains("Arc<school_staff_file_transfer::runtime::FileTransferRuntime>"));
    assert_eq!(
        startup
            .matches("school_staff_file_transfer::runtime::FileTransferRuntime::default()")
            .count(),
        1
    );

    let identity = read_source(staff_root.join("src/services/staff_identity_query.rs"));
    let pool_facade_source =
        extract_source_block(&identity, "pub async fn active_staff_display_name(", false);
    let pool_facade = lexical_mask(&pool_facade_source, false).structural;
    let checkout_arguments = |source: &str| {
        let lexical = lexical_mask(source, false);
        let call = Regex::new(r"\bschool_tenancy::TenantPool::observed_checkout_pool\s*\(")
            .expect("valid observed checkout call regex");
        let opening = call.find(&lexical.structural)?.end() - 1;
        let closing = balanced_delimiter_end(&lexical.structural, opening, b'(', b')')?;
        Some(split_invocation_arguments(
            source,
            &lexical,
            opening + 1,
            closing,
        ))
    };
    let expected_checkout_arguments = vec![
        "pool".to_string(),
        "\"staff.file_transfer.staff_display_name\"".to_string(),
    ];
    assert!(pool_facade.contains("observed_checkout_pool"));
    assert_eq!(
        checkout_arguments(&pool_facade_source),
        Some(expected_checkout_arguments.clone())
    );
    // A comment, unrelated string or another function cannot supply the call's label.
    let misleading_label = r#"
        pub async fn active_staff_display_name(pool: &PgPool) {
            // school_tenancy::TenantPool::observed_checkout_pool(pool, "staff.file_transfer.staff_display_name");
            let hint = "staff.file_transfer.staff_display_name";
            school_tenancy::TenantPool::observed_checkout_pool(pool, "wrong.label").await;
        }
        fn other_scope() {
            school_tenancy::TenantPool::observed_checkout_pool(pool, "staff.file_transfer.staff_display_name");
        }
    "#;
    assert_ne!(
        checkout_arguments(&extract_source_block(
            misleading_label,
            "pub async fn active_staff_display_name(",
            false,
        )),
        Some(expected_checkout_arguments)
    );
    assert!(
        pool_facade.contains("active_staff_display_name_on_connection(&mut connection, user_id)")
    );
    assert!(!pool_facade.contains(".begin("));
    let file_transfer_http =
        strip_cfg_test_modules(&read_source(transport.join("src/file_transfer.rs")));
    assert!(!file_transfer_http.contains("observed_checkout_pool"));
    assert!(!file_transfer_http.contains("DbSession"));
    assert!(!file_transfer_http.contains("&sqlx::PgPool"));
    assert!(file_transfer_http.contains("school_staff::services::active_staff_display_name("));
    for operation in [
        "active_staff_display_name_on_connection",
        "effective_personnel_type_on_connection",
    ] {
        let provider = extract_braced_block(&identity, &format!("pub async fn {operation}"), false);
        for forbidden in [".acquire(", ".begin(", "Utc::now", "observed_checkout_pool"] {
            assert!(!provider.contains(forbidden));
        }
        assert!(provider.contains("DbSession::new(connection)"));
    }
    assert!(identity.contains("effective_date DESC NULLS LAST,created_at DESC,id DESC LIMIT 1"));
    let leave = workspace_crate_dir("school-staff-leave");
    let leave_repository = read_source(leave.join("src/repository.rs"));
    assert!(leave_repository.contains("active_staff_display_name_on_connection(&mut **tx, actor)"));
    assert!(
        leave_repository.contains("effective_personnel_type_on_connection(&mut **tx, actor, date)")
    );
    assert!(!leave_repository.contains("SELECT personnel_type FROM staff_career_history"));
    assert!(!leave_repository.contains("SELECT display_name FROM user_display_names"));
    assert!(leave.join("tests/leave.rs").exists());
    assert!(!staff_root.join("tests/leave.rs").exists());
    assert!(leave.join("src/pool_facade_tests.rs").exists());
    assert!(
        !read_source(staff_root.join("src/services/staff_directory_query.rs"))
            .contains("crate::leave")
    );

    let contracts = workspace_crate_dir("school-file-contracts");
    let platform = workspace_crate_dir("school-file-platform");
    for path in ["platform_types.rs", "access.rs"] {
        assert!(contracts.join("src").join(path).exists());
        assert!(!platform.join("src").join(path).exists());
    }
    let file_contract = read_source(contracts.join("src/file.rs"));
    assert!(file_contract.contains("pub struct PlatformFile"));
    assert!(!read_source(platform.join("src/repository.rs")).contains("pub struct PlatformFile"));
    let contract_sources = list_files(contracts.join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    })
    .into_iter()
    .map(read_source)
    .collect::<String>();
    for forbidden in [
        "SqlFileRepository",
        "struct ObjectKey",
        "struct StorageNamespace",
        "from_provider_locator",
        "aws_sdk_s3",
        "school_file_platform",
    ] {
        assert!(!contract_sources.contains(forbidden));
    }
}

#[test]
fn school_file_platform_is_the_single_file_runtime_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let crate_root = workspace_crate_dir("school-file-platform");

    assert!(manifest.contains("\"crates/school-file-platform\""));
    assert!(manifest.contains("school-file-platform = { path = \"crates/school-file-platform\" }"));
    for owner in [
        "file_inspector.rs",
        "malware_scanner.rs",
        "platform_service.rs",
        "purpose_registry.rs",
        "r2_storage_provider.rs",
        "reconciler.rs",
        "repository.rs",
        "runtime_config.rs",
        "storage_provider.rs",
        "schema_tests.rs",
    ] {
        assert!(!manifest_dir()
            .join("src/modules/files")
            .join(owner)
            .exists());
        assert!(crate_root.join("src").join(owner).exists());
    }
    assert!(!manifest_dir().join("src/utils/file_hash.rs").exists());
    assert!(!manifest_dir().join("src/utils/file_processor.rs").exists());

    assert!(crate_root.join("src/consumer_service.rs").exists());
    assert!(crate_root.join("src/http_models.rs").exists());
    assert!(workspace_crate_dir("school-files-http")
        .join("src/http/handlers.rs")
        .exists());
    assert!(manifest_dir()
        .join("crates/school-files-http/src/access_policy.rs")
        .exists());
}

#[test]
fn crypto_fonts_and_certificates_have_singular_workspace_owners() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    for package in ["school-crypto", "school-fonts", "school-certificates"] {
        assert!(manifest.contains(&format!("\"crates/{package}\"")));
        assert!(manifest.contains(&format!("{package} = {{ path = \"crates/{package}\" }}")));
        assert!(workspace_crate_dir(package).join("src/lib.rs").exists());
    }

    assert!(!manifest_dir()
        .join("src/utils/field_encryption.rs")
        .exists());
    assert!(workspace_crate_dir("school-crypto")
        .join("src/lib.rs")
        .exists());

    for owner in ["models.rs", "services.rs", "services_tests.rs"] {
        assert!(!manifest_dir()
            .join("src/modules/school_fonts")
            .join(owner)
            .exists());
        assert!(workspace_crate_dir("school-fonts")
            .join("src")
            .join(owner)
            .exists());
    }
    assert!(manifest_dir()
        .join("crates/school-fonts-http/src/handlers.rs")
        .exists());

    for owner in [
        "models.rs",
        "services.rs",
        "services_tests.rs",
        "verification_limiter.rs",
    ] {
        assert!(!manifest_dir()
            .join("src/modules/certificates")
            .join(owner)
            .exists());
        assert!(workspace_crate_dir("school-certificates")
            .join("src")
            .join(owner)
            .exists());
    }
    assert!(manifest_dir()
        .join("crates/school-certificates-http/src/handlers.rs")
        .exists());
    assert!(manifest_dir()
        .join("src/integration_tests/certificates/schema_tests.rs")
        .exists());
    assert!(!manifest_dir()
        .join("src/policies/certificate_access_policy.rs")
        .exists());
    assert!(workspace_crate_dir("school-certificates")
        .join("src/access_policy.rs")
        .exists());
}

#[test]
fn school_auth_is_the_single_session_runtime_owner() {
    let manifest = read_source(manifest_dir().join("Cargo.toml"));
    let crate_root = workspace_crate_dir("school-auth");
    let crate_manifest = read_source(crate_root.join("Cargo.toml"));

    assert!(manifest.contains("\"crates/school-auth\""));
    assert!(manifest.contains("school-auth = { path = \"crates/school-auth\" }"));
    assert!(crate_manifest.contains("school-authorization = { workspace = true }"));
    assert!(crate_manifest.contains("school-crypto = { workspace = true }"));
    assert!(crate_manifest.contains("school-errors = { workspace = true }"));
    assert!(crate_manifest.contains("school-tenancy = { workspace = true }"));

    for owner in [
        "audit.rs",
        "config.rs",
        "events.rs",
        "models.rs",
        "runtime.rs",
        "services.rs",
        "session_cache.rs",
        "session_crypto.rs",
        "session_policy.rs",
        "session_repository.rs",
        "session_service.rs",
        "throttle_repository.rs",
    ] {
        assert!(!manifest_dir().join("src/modules/auth").join(owner).exists());
        assert!(crate_root.join("src").join(owner).exists());
    }

    for adapter in [
        "handlers.rs",
        "routes.rs",
        "session_handlers.rs",
        "state.rs",
    ] {
        assert!(workspace_crate_dir("school-auth-http")
            .join("src/http")
            .join(adapter)
            .exists());
    }
    assert!(
        !read_source(manifest_dir().join("crates/school-notifications/src/events.rs"))
            .contains("pub struct PermissionChangeEvent")
    );

    let runtime = read_source(crate_root.join("src/runtime.rs"));
    let services = read_source(crate_root.join("src/services.rs"));
    assert!(runtime.contains("pub struct AuthRuntime"));
    assert!(runtime.contains("identity_cache: Arc<SessionCache>"));
    assert!(runtime.contains("permission_cache: Arc<PermissionCache>"));
    assert!(!runtime.contains("AppState"));
    assert!(!runtime.contains("FromRef"));
    for file_sql in [
        "FROM files",
        "UPDATE files",
        "purpose_code = 'profile_image'",
    ] {
        assert!(!strip_cfg_test_modules(&services).contains(file_sql));
    }
}

#[test]
fn school_auth_context_is_the_single_shared_request_adapter() {
    let context = workspace_crate_dir("school-auth-context").join("src");
    let endpoints = workspace_crate_dir("school-auth-http").join("src");
    let owners = [
        ("client_address", "client_address"),
        ("ActorTenantContext", "context"),
        ("CurrentUserTenantContext", "context"),
        ("actor_tenant_context_from_session", "context"),
        ("current_user_tenant_context_from_session", "context"),
        ("presented_session_token", "cookies"),
        ("validate_csrf", "cookies"),
        ("TenantOriginPolicy", "origin"),
        ("parse_realtime_tenant_hint", "origin"),
        ("extract_subdomain_from_request", "origin"),
        ("resolve_auth_tenant_context", "tenant"),
        ("revalidate_realtime_session", "tenant"),
    ];
    let declaration = Regex::new(&format!(
        r"\b(?:fn|struct)\s+(?P<name>{})\b",
        owners.map(|(name, _)| name).join("|")
    ))
    .unwrap();
    let mut declarations = BTreeSet::new();
    for file in backend_rs_files() {
        let source = read_source(&file);
        let source = lexical_mask(&source, false).structural;
        for item in declaration.captures_iter(&source) {
            let name = &item["name"];
            let (_, module) = owners.iter().find(|(symbol, _)| *symbol == name).unwrap();
            assert_eq!(
                file,
                context.join(format!("{module}.rs")),
                "{name} must live in the shared request adapter"
            );
            assert!(declarations.insert(name.to_string()), "duplicate {name}");
        }
    }
    assert_eq!(declarations.len(), owners.len());

    for module in ["client_address", "context", "cookies", "origin", "tenant"] {
        assert!(!endpoints.join(format!("{module}.rs")).exists());
    }
    let reexport = Regex::new(r"\bpub\s+use\s+(?:::)?school_auth_context\b").unwrap();
    for file in list_files(endpoints, |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = read_source(&file);
        assert!(
            !reexport.is_match(&lexical_mask(&source, false).structural),
            "shared adapters must be imported directly"
        );
    }
}

#[test]
fn workspace_crates_do_not_depend_on_application_state_or_source_paths() {
    let mut violations = Vec::new();

    for file in list_files(manifest_dir().join("crates"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = read_source(&file);
        for forbidden in application_source_dependency_violations(&source) {
            if forbidden == "#[path ="
                && owner_local_current_migration_fixture_modules(&file, &source)
            {
                continue;
            }
            violations.push(format!("{}: {forbidden}", relative(&file)));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

// Standalone migration tests may split their sanitized fixtures into their own
// test directory. This permits no production module or cross-owner source path.
fn owner_local_current_migration_fixture_modules(file: &Path, source: &str) -> bool {
    let owner =
        manifest_dir().join("crates/school-migrations/tests/current_academic_operations.rs");
    if file != owner {
        return false;
    }
    let Ok(root) = owner
        .parent()
        .unwrap()
        .join("current_academic_operations")
        .canonicalize()
    else {
        return false;
    };
    let paths = Regex::new(r#"#\[path\s*=\s*"([^"]+)"\]"#).unwrap();
    let modules = paths.captures_iter(source).collect::<Vec<_>>();
    !modules.is_empty()
        && modules.iter().all(|module| {
            let path = Path::new(&module[1]);
            path.components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
                && path.starts_with("current_academic_operations")
                && owner.parent().unwrap().join(path).is_file()
                && owner
                    .parent()
                    .unwrap()
                    .join(path)
                    .canonicalize()
                    .is_ok_and(|resolved| resolved.starts_with(&root))
        })
}

#[test]
fn migration_fixture_paths_cannot_admit_production_or_cross_owner_modules() {
    let owner =
        manifest_dir().join("crates/school-migrations/tests/current_academic_operations.rs");
    let local = "#[path = \"current_academic_operations/source_fences.rs\"]\nmod source_fences;";
    assert!(owner_local_current_migration_fixture_modules(&owner, local));
    for (file,source) in [
        (owner.with_file_name("another_test.rs"),local),
        (manifest_dir().join("crates/school-migrations/src/lib.rs"),local),
        (owner.clone(),"#[path = \"../src/lib.rs\"]\nmod source;"),
        (owner.clone(),"#[path = \"current_academic_operations/../../../school-academic-core/src/lib.rs\"]\nmod source;"),
        (owner.clone(),"#[path = \"/tmp/source.rs\"]\nmod source;"),
    ] {
        assert!(!owner_local_current_migration_fixture_modules(&file,source),"unexpected module exemption: {} {source}",file.display());
    }
    assert!(!application_source_dependency_violations("use crate::AppState;").is_empty());
}

fn application_source_dependency_violations(source: &str) -> Vec<&'static str> {
    let runtime = strip_comments(&strip_cfg_test_modules(source));
    ["crate::AppState", "backend_school::", "#[path ="]
        .into_iter()
        .filter(|forbidden| runtime.contains(*forbidden))
        .collect()
}

#[test]
fn application_source_guard_distinguishes_test_modules_from_runtime_dependencies() {
    for declaration in [
        "#[path = \"revision_tests.rs\"]\nmod revision_selection_tests;",
        "#[path = \"revision_tests.rs\"]\npub(crate) mod revision_selection_tests;",
        "mod revision_selection_tests { use crate::AppState; use backend_school::AppState; }",
        "mod tests { use crate::AppState; }",
    ] {
        assert!(
            !application_source_dependency_violations(declaration).is_empty(),
            "production declaration must still be rejected: {declaration}"
        );
        let (attributes, module) = declaration.split_once('\n').unwrap_or(("", declaration));
        for test_only in [
            format!("#[cfg(test)]\n{declaration}"),
            format!("{attributes}\n#[cfg(test)]\n{module}"),
            format!("#[cfg ( test )]\n{declaration}"),
        ] {
            let source = format!("fn before() {{}}\n{test_only}\nfn after() {{}}\n");
            let stripped = strip_cfg_test_modules(&source);
            assert!(application_source_dependency_violations(&source).is_empty());
            assert!(stripped.contains("fn before() {}"));
            assert!(stripped.contains("fn after() {}"));
            assert_eq!(stripped.len(), source.len());
            assert_eq!(stripped.lines().count(), source.lines().count());
            assert_eq!(
                application_source_dependency_violations(&format!(
                    "{source}\nuse crate::AppState;\nuse backend_school::AppState;\n#[path = \"runtime.rs\"]\nmod runtime;"
                )),
                vec!["crate::AppState", "backend_school::", "#[path ="]
            );
        }
    }

    let decoys = r##"
// #[cfg(test)] mod tests { }
const DECOY: &str = "#[cfg(test)] mod tests { }";
#[cfg(test)]
fn helper() {}
#[path = "runtime.rs"]
mod runtime { use crate::AppState; use backend_school::AppState; }
"##;
    assert_eq!(
        application_source_dependency_violations(decoys),
        vec!["crate::AppState", "backend_school::", "#[path ="]
    );
}

fn collect_files(
    dir: &Path,
    predicate: &dyn Fn(&Path) -> bool,
    files: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_dir() {
            collect_files(&path, predicate, files)?;
        } else if predicate(&path) {
            files.push(path);
        }
    }

    Ok(())
}

fn list_files(dir: impl AsRef<Path>, predicate: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_files(dir.as_ref(), &predicate, &mut files)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.as_ref().display()));
    files
}

fn relative(path: &Path) -> String {
    path.strip_prefix(manifest_dir())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn repo_relative(path: &Path) -> String {
    path.strip_prefix(repo_root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn read_source(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path.as_ref())
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.as_ref().display()))
}

#[test]
fn backend_source_does_not_suppress_dead_code_or_unused_imports() {
    let allow_attribute = Regex::new(r"(?s)#\s*!?\s*\[\s*allow\s*\(([^)]*)\)\s*\]")
        .expect("allow attribute regex should compile");
    let forbidden_lints = ["dead_code", "unused_imports"];
    let mut violations = Vec::new();

    for file in list_files(manifest_dir().join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    }) {
        let source = read_source(&file);
        for captures in allow_attribute.captures_iter(&source) {
            let Some(lints) = captures.get(1) else {
                continue;
            };
            for lint in lints.as_str().split(',').map(str::trim) {
                if forbidden_lints.contains(&lint) {
                    violations.push(format!("{}: allow({lint})", relative(&file)));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "backend source must fix dead code and unused imports instead of suppressing them:\n{}",
        violations.join("\n")
    );
}

fn assert_typed_session_handlers(paths: &[&str]) {
    for path in paths {
        let source = read_source(manifest_dir().join(path));
        assert!(
            source.contains("Extension(session): Extension<AuthenticatedSession>"),
            "{path} must extract the central authenticated session"
        );
        assert!(!source.contains("actor_tenant_context(&state.auth_runtime, &headers)"));
        assert!(!source.contains("current_user_tenant_context_from_headers"));
    }
}

#[test]
fn people_and_platform_handlers_use_typed_session_identity() {
    assert_typed_session_handlers(&[
        "crates/school-staff-http/src/achievement/handlers.rs",
        "crates/school-files-http/src/http/handlers.rs",
        "crates/school-navigation-http/src/handlers/admin.rs",
        "crates/school-navigation-http/src/handlers/public.rs",
        "crates/school-notifications-http/src/handlers.rs",
        "crates/school-students-http/src/handlers/parents.rs",
        "crates/school-administration-http/src/handlers/settings.rs",
        "crates/school-staff-http/src/http/handlers/organization_delegations.rs",
        "crates/school-staff-http/src/http/handlers/organization_members.rs",
        "crates/school-staff-http/src/http/handlers/organization_permissions.rs",
        "crates/school-staff-http/src/http/handlers/permissions.rs",
        "crates/school-staff-http/src/http/handlers/roles.rs",
        "crates/school-staff-http/src/http/handlers/staff.rs",
        "crates/school-staff-http/src/http/handlers/user_roles.rs",
        "crates/school-students-http/src/handlers.rs",
        "crates/school-students-http/src/handlers/relationships.rs",
        "crates/school-navigation-http/src/handlers/feature_toggles.rs",
    ]);
}

#[test]
fn academic_group_a_handlers_use_typed_session_identity() {
    assert_typed_session_handlers(&[
        "crates/school-academic-assessment-http/src/gradebook/handlers.rs",
        "crates/school-academic-results-http/src/results/handlers.rs",
        "crates/school-academic-core-http/src/core/handlers.rs",
        "crates/school-academic-assessment-http/src/handlers/assessment.rs",
    ]);
}

#[test]
fn gradebook_handlers_keep_database_and_authorization_in_services() {
    let handlers = read_source(
        manifest_dir().join("crates/school-academic-assessment-http/src/gradebook/handlers.rs"),
    );
    for forbidden in ["sqlx::query", ".fetch_", ".execute(", ".begin(", "PgPool"] {
        assert!(
            !handlers.contains(forbidden),
            "Gradebook handler contains {forbidden}"
        );
    }
    for name in [
        "list_subjects",
        "list_controls",
        "update_control",
        "get_group_phase_workspace",
        "create_item",
        "update_item",
        "remove_item",
        "save_scores_batch",
        "confirm_phase",
    ] {
        let body = extract_braced_block(&handlers, &format!("pub async fn {name}("), false);
        assert!(body.contains("actor_tenant_context_from_session"));
        assert!(
            body.contains("gradebook_service::") || body.contains("gradebook_adapter::"),
            "Gradebook handler {name} must delegate to its domain service or application adapter"
        );
        assert!(body.contains("ApiResponse::ok"));
    }
}

#[test]
fn academic_result_handlers_keep_database_and_authorization_in_services() {
    let handlers = read_source(
        manifest_dir().join("crates/school-academic-results-http/src/results/handlers.rs"),
    );
    for forbidden in ["sqlx::query", ".fetch_", ".execute(", ".begin(", "PgPool"] {
        assert!(
            !handlers.contains(forbidden),
            "Academic result handler contains {forbidden}"
        );
    }
    for name in [
        "list_policies",
        "create_policy",
        "activate_policy",
        "get_course_workspace",
        "save_selection",
        "confirm_group_results",
        "get_activity_workspace",
        "save_activity_outcomes",
        "confirm_activity",
        "readiness",
    ] {
        let body = extract_braced_block(&handlers, &format!("pub async fn {name}("), false);
        assert!(body.contains("actor_tenant_context_from_session"));
        assert!(body.contains("services::"));
        assert!(body.contains("ApiResponse::ok"));
    }
}

#[test]
fn academic_group_b_handlers_use_typed_session_identity() {
    assert_typed_session_handlers(&[
        "crates/school-academic-assessment-http/src/handlers/exam_schedule.rs",
        "crates/school-academic-timetable-http/src/handlers/timetable_blocks.rs",
        "crates/school-academic-timetable-http/src/handlers/timetable_templates.rs",
    ]);
}

#[test]
fn remaining_vertical_handlers_use_typed_session_identity() {
    assert_typed_session_handlers(&[
        "crates/school-admission-http/src/handlers/applications.rs",
        "crates/school-admission-http/src/handlers/exam_rooms.rs",
        "crates/school-admission-http/src/handlers/rounds.rs",
        "crates/school-admission-http/src/handlers/scores.rs",
        "crates/school-admission-http/src/handlers/selections.rs",
        "crates/school-calendar-http/src/handlers.rs",
        "crates/school-administration-http/src/handlers/facility.rs",
        "crates/school-question-bank-http/src/handlers.rs",
        "crates/school-supervision-http/src/handlers.rs",
        "crates/school-workflow-http/src/http/work_handlers.rs",
        "crates/school-workflow-http/src/http/handlers.rs",
        "crates/school-administration-http/src/handlers/lookup.rs",
    ]);
}

#[test]
fn only_auth_boundary_parses_browser_session_credentials() {
    let credential_boundaries = [
        "src/middleware/session.rs",
        "crates/school-auth-context/src/cookies.rs",
        "crates/school-auth-http/src/http/session_handlers.rs",
        "crates/school-academic-timetable-http/src/websockets.rs",
    ];
    let cookie_name_owners = [
        "src/middleware/session.rs",
        "crates/school-auth/src/config.rs",
        "crates/school-auth-context/src/cookies.rs",
        "crates/school-auth-http/src/http/session_handlers.rs",
        "crates/school-academic-timetable-http/src/websockets.rs",
    ];

    for file in backend_rs_files() {
        let relative = relative(&file);
        let source = read_source(&file);
        if !credential_boundaries.contains(&relative.as_str()) {
            assert!(
                !source.contains("presented_session_token("),
                "credential parse in {relative}"
            );
        }
        if !cookie_name_owners.contains(&relative.as_str()) {
            assert!(
                !source.contains("SESSION_COOKIE_NAME"),
                "cookie access in {relative}"
            );
        }
    }

    let context = read_source(manifest_dir().join("crates/school-auth-context/src/context.rs"));
    assert!(!context.contains("_from_headers"));
    assert!(!context.contains("HeaderMap"));
}

#[test]
fn notification_sse_binds_stream_lifetime_to_authoritative_session() {
    let source =
        read_source(manifest_dir().join("crates/school-notifications-http/src/handlers.rs"));
    let handler = extract_braced_block(&source, "pub async fn stream_notifications", false);

    let notification_subscribe = handler
        .find("notification_channel.subscribe()")
        .expect("SSE must subscribe to notifications before session revalidation");
    let permission_subscribe = handler
        .find("permission_events.subscribe()")
        .expect("SSE must subscribe to permission events before session revalidation");
    let work_subscribe = handler
        .find("work_event_channel.subscribe()")
        .expect("SSE must subscribe to work events before session revalidation");
    let session_subscribe = handler
        .find("session_events.subscribe()")
        .expect("SSE must subscribe to session events before session revalidation");
    let immediate_revalidation = handler
        .find("session_service::revalidate(&session, Utc::now())")
        .expect("SSE must immediately revalidate its authenticated session");
    assert!(notification_subscribe < immediate_revalidation);
    assert!(permission_subscribe < immediate_revalidation);
    assert!(work_subscribe < immediate_revalidation);
    assert!(session_subscribe < immediate_revalidation);

    assert!(source.contains("Instant::now() + SESSION_REVALIDATION_INTERVAL"));
    assert!(source.contains("MissedTickBehavior::Delay"));
    assert!(source.contains("event(\"session_invalid\").data(\"{}\")"));
    assert!(source.contains("event(\"session_unavailable\")"));
    assert!(source.contains("HeaderValue::from_static(\"no\")"));
    assert!(!source.contains("SessionUnavailable(error)"));
}

#[test]
fn exam_schedule_shared_module_is_private() {
    let facade_path =
        manifest_dir().join("crates/school-academic-assessment/src/exam_schedule/services.rs");
    let shared_path = manifest_dir()
        .join("crates/school-academic-assessment/src/exam_schedule/services/shared.rs");
    let source = read_source(facade_path);

    assert!(source.contains("mod shared;"));
    assert!(!source.contains("pub mod shared;"));
    assert!(shared_path.is_file());
}

#[test]
fn supervision_service_uses_private_child_modules() {
    let facade = read_source(manifest_dir().join("crates/school-supervision/src/services.rs"));
    let shared = manifest_dir().join("crates/school-supervision/src/services/shared.rs");

    assert!(facade.contains("mod shared;"));
    assert!(!facade.contains("pub mod shared;"));
    assert!(shared.is_file());
}

#[test]
fn supervision_service_facade_is_thin_and_preserves_public_surface() {
    let facade = read_source(manifest_dir().join("crates/school-supervision/src/services.rs"));
    let service_dir = manifest_dir().join("crates/school-supervision/src/services");

    for module in [
        "cycles",
        "evaluations",
        "observations",
        "reviews_and_reports",
        "shared",
        "templates",
    ] {
        assert!(facade.contains(&format!("mod {module};")));
        assert!(!facade.contains(&format!("pub mod {module};")));
        assert!(service_dir.join(format!("{module}.rs")).is_file());
        assert!(facade.contains(&format!("pub use {module}")));
    }

    for public_item in [
        "acknowledge_observation",
        "approve_observation_request",
        "cancel_observation",
        "cancel_requested_observation",
        "can_view_observation_results",
        "create_cycle",
        "create_template",
        "cycle_progress",
        "cycle_teacher_status",
        "evaluator_availability",
        "get_cycle",
        "get_observation",
        "get_observation_review",
        "get_template",
        "list_cycles",
        "list_observations",
        "list_templates",
        "observation_timetable_options",
        "replace_observation_evaluators",
        "request_observation",
        "return_observation_request",
        "submit_my_evaluation",
        "teacher_can_edit_requested_observation",
        "update_cycle",
        "update_observation",
        "update_requested_observation",
        "update_template",
    ] {
        assert!(
            facade.contains(public_item),
            "supervision facade must re-export `{public_item}`"
        );
    }

    for forbidden in ["sqlx::", ".fetch_", ".execute(", ".begin("] {
        assert!(
            !facade.contains(forbidden),
            "supervision facade must not contain `{forbidden}`"
        );
    }

    assert!(
        facade
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count()
            <= 80,
        "supervision facade must remain under 80 nonblank lines"
    );
}

#[test]
fn timetable_block_service_uses_only_canonical_delivery_identity() {
    let service = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_service.rs"),
    ));

    for required in [
        "academic_term_id",
        "academic_timetable_blocks",
        "academic_timetable_block_groups",
        "academic_timetable_block_group_instructors",
        "row_version",
        "current::complete_workspace_on_connection",
        "source_assignments",
    ] {
        assert!(
            service.contains(required),
            "canonical timetable service must contain `{required}`"
        );
    }

    for forbidden in [
        "academic_semesters",
        "classroom_courses",
        "activity_slots",
        "legacy_classroom_course_id",
        "legacy_activity_slot_id",
        "versions::published_source",
        "academic_delivery_versions",
    ] {
        assert!(
            !service.contains(forbidden),
            "canonical timetable service must not contain `{forbidden}`"
        );
    }
}

#[test]
fn timetable_blocks_hydrate_exact_block_group_instructors() {
    let service = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_queries.rs"),
    ));
    let relationship_loader = service
        .split("let instructor_rows: Vec<InstructorRow>")
        .nth(1)
        .and_then(|source| source.split("let homeroom_rows").next())
        .expect("timetable block query service must isolate its instructor loader");

    assert!(relationship_loader.contains("academic_timetable_block_group_instructors"));
    assert!(!relationship_loader.contains("learning_group_teachers"));
}

#[test]
fn timetable_exact_instructor_consumers_do_not_fallback_to_group_teachers() {
    let daily_teaching = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-timetable/src/services/daily_teaching.rs"),
    ));
    let supervision = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision/src/services/booking.rs"),
    ));
    let parents = strip_comments(&read_source(
        manifest_dir().join("crates/school-students/src/parents/services.rs"),
    ));

    let scheduled_entry_query = daily_teaching
        .split_once("let mut entries: Vec<EntrySeed>")
        .expect("daily teaching must isolate its exact scheduled-entry query")
        .1
        .split_once("Ok(build_overview")
        .expect("daily teaching exact scheduled-entry query must remain bounded")
        .0;
    assert!(scheduled_entry_query.contains("academic_timetable_block_group_instructors"));
    assert!(
        !scheduled_entry_query.contains("learning_group_teachers"),
        "daily teaching scheduled membership must derive only from exact entry children"
    );
    assert!(
        !daily_teaching.contains("effective_teacher"),
        "daily teaching must not reintroduce an ambiguous teacher-membership union"
    );
    assert!(supervision.contains("dated_teaching::snapshot_on_connection"));
    assert!(supervision.contains("current::assigned_group_ids_on_connection"));
    let supervision_tokens = supervision.split_whitespace().collect::<String>();
    assert!(supervision_tokens.contains("letSome(group)=lesson.learning_group_id"));
    assert!(supervision_tokens.contains("lesson.homeroom_ids.len()!=1"));
    for forbidden in [
        "academic_timetable_block_group_instructors",
        "learning_group_teachers",
        "FROM academic_timetable",
        "JOIN academic_timetable",
    ] {
        assert!(
            !supervision.contains(forbidden),
            "Supervision must compose provider-owned exact instructor authorization: {forbidden}"
        );
    }
    assert!(
        parents.contains("timetable_block_service::list_student_blocks"),
        "parent timetable must remain on the canonical exact-instructor timetable reader"
    );
}

#[test]
fn personal_staff_timetable_stays_exact_own_scope_without_academic_list_permission() {
    let handlers = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable-http/src/handlers/timetable_blocks.rs"),
    ));
    let handler = extract_braced_block(&handlers, "pub async fn get_my_timetable", false);

    assert!(
        handler.contains("timetable_block_service::list_instructor_blocks"),
        "staff self-service timetable must use the exact instructor-owned reader"
    );
    assert!(handler.contains("session.user_id"));
    assert!(
        !handler.contains("require_learning_offering_list_access"),
        "staff self-service timetable must not require academic list permission"
    );
}

#[test]
fn student_timetable_uses_requested_date_for_roster_membership() {
    let service = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_service.rs"),
    ));
    let student_entries = connection_work_body(&service, "list_student_blocks");

    for required in [
        "on_date: chrono::NaiveDate",
        "membership.joined_at <= $4",
        "(membership.left_at IS NULL OR membership.left_at >= $4)",
        ".bind(on_date)",
    ] {
        assert!(
            student_entries.contains(required),
            "student timetable membership query must contain `{required}`"
        );
    }

    assert!(
        !student_entries.contains("membership.membership_status = 'active'"),
        "student timetable history must be selected by the requested date, not current membership status"
    );
}

#[test]
fn calendar_service_uses_private_child_modules() {
    let facade = read_source(manifest_dir().join("crates/school-calendar/src/delivery.rs"));
    let service_dir = workspace_crate_dir("school-calendar").join("src/delivery");
    let domain_facade = read_source(workspace_crate_dir("school-calendar").join("src/services.rs"));
    let domain_service_dir = workspace_crate_dir("school-calendar").join("src/services");

    for module in ["notifications", "reminders"] {
        assert!(
            facade.contains(&format!("mod {module};")),
            "calendar application facade must declare private adapter module `{module}`"
        );
        assert!(
            !facade.contains(&format!("pub mod {module};")),
            "calendar child module `{module}` must remain private"
        );
        assert!(
            service_dir.join(format!("{module}.rs")).is_file(),
            "calendar adapter module `{module}` must have its own source file"
        );
    }

    for module in ["categories_and_tags", "events", "shared", "visibility"] {
        assert!(
            domain_facade.contains(&format!("mod {module};")),
            "calendar domain facade must declare private module `{module}`"
        );
        assert!(
            !domain_facade.contains(&format!("pub mod {module};")),
            "calendar domain child module `{module}` must remain private"
        );
        assert!(
            domain_service_dir.join(format!("{module}.rs")).is_file(),
            "calendar domain module `{module}` must have its own source file"
        );
    }

    let public_surface = format!("{facade}\n{domain_facade}");
    for public_item in [
        "create_event",
        "list_management_events",
        "list_my_events",
        "list_child_events",
        "list_public_events",
        "resolve_event_recipient_user_ids",
        "send_event_notification",
        "process_due_reminders",
        "process_due_calendar_reminders_for_all_tenants",
    ] {
        assert!(
            public_surface.contains(public_item),
            "calendar facade must preserve public item `{public_item}`"
        );
    }

    for forbidden in ["sqlx::", ".fetch_", ".execute(", ".begin(", "SELECT "] {
        assert!(
            !facade.contains(forbidden),
            "calendar facade must not contain persistence fragment `{forbidden}`"
        );
    }

    let nonblank_line_count = facade
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    assert!(
        nonblank_line_count <= 75,
        "calendar facade must stay thin; found {nonblank_line_count} nonblank lines"
    );
}

#[test]
fn exam_schedule_service_uses_a_thin_private_module_facade() {
    let service_dir =
        manifest_dir().join("crates/school-academic-assessment/src/exam_schedule/services");
    let facade_path =
        manifest_dir().join("crates/school-academic-assessment/src/exam_schedule/services.rs");
    let source = read_source(facade_path);

    for module in [
        "invigilation",
        "current_views",
        "term_preparation",
        "room_assignments",
        "rounds_and_days",
        "sessions_and_conflicts",
        "shared",
        "workspace",
    ] {
        assert!(
            source.contains(&format!("mod {module};")),
            "exam schedule facade must declare private module `{module}`"
        );
        assert!(
            !source.contains(&format!("pub mod {module};")),
            "exam schedule child module `{module}` must remain private"
        );
        assert!(
            service_dir.join(format!("{module}.rs")).is_file(),
            "exam schedule child module `{module}` must have its own source file"
        );
    }

    for public_function in [
        "assign_invigilator_to_assignment",
        "create_round",
        "delete_exam_day",
        "delete_exam_session",
        "generate_seats_for_assignment",
        "get_invigilator_workspace",
        "get_workspace",
        "list_child_exam_schedule",
        "list_day_room_assignments",
        "list_invigilator_staff_options",
        "list_my_exam_schedule",
        "list_rounds",
        "list_staff_exam_schedule",
        "place_exam_session",
        "remove_invigilator_from_assignment",
        "update_assignment_invigilators",
        "update_exam_day",
        "update_round",
        "upsert_day_room_assignment",
        "upsert_exam_day",
    ] {
        assert!(
            source.contains(public_function),
            "exam schedule facade must preserve public function `{public_function}`"
        );
    }

    for retired in [
        "mod publishing;",
        "mod published_views;",
        "publish_round",
        "sync_exam_sources",
        "preview_exam_sources",
    ] {
        assert!(
            !source.contains(retired),
            "retired operational workflow must not return: {retired}"
        );
    }
    let nonblank_line_count = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    assert!(
        nonblank_line_count <= 90,
        "exam schedule facade must stay thin; found {nonblank_line_count} nonblank lines"
    );

    for forbidden in ["sqlx::query", ".begin().await", "sqlx::FromRow", "SELECT "] {
        assert!(
            !source.contains(forbidden),
            "exam schedule facade must not contain persistence workflow fragment `{forbidden}`"
        );
    }
}

#[test]
fn student_deactivation_invalidates_effective_permissions() {
    let source = read_source(manifest_dir().join("crates/school-students-http/src/handlers.rs"));
    let body = extract_braced_block(&source, "pub async fn delete_student", false);

    assert!(body.split_whitespace().collect::<String>().contains(
        "student_service::delete_student(&pool,student_id,actor.user_id,state.placement_rosters"
    ));
    assert!(body.contains("invalidate_permission_user(&tenant, student_id)"));
    assert!(body.contains("notify_permission_changed(&tenant, student_id)"));
    let service = read_source(manifest_dir().join("crates/school-students/src/services.rs"));
    let mutation = extract_braced_block(&service, "pub async fn delete_student", false);
    assert!(mutation.contains("student_years::withdraw_for_account_deactivation"));
    assert!(!service.contains("UPDATE student_academic_years"));
    assert!(!service.contains("UPDATE homeroom_placements"));
}

fn active_baseline_migration_path() -> PathBuf {
    manifest_dir().join("migrations").join("001_baseline.sql")
}

fn strip_comments(source: &str) -> String {
    let mut stripped = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    while let Some(char) = chars.next() {
        if in_line_comment {
            if char == '\n' {
                in_line_comment = false;
                stripped.push('\n');
            }
            continue;
        }

        if in_block_comment {
            if char == '*' && chars.peek() == Some(&'/') {
                chars.next();
                in_block_comment = false;
            }
            continue;
        }

        if char == '/' && chars.peek() == Some(&'/') {
            chars.next();
            in_line_comment = true;
            continue;
        }

        if char == '/' && chars.peek() == Some(&'*') {
            chars.next();
            in_block_comment = true;
            continue;
        }

        stripped.push(char);
    }

    stripped
}

struct LexicalMask {
    structural: String,
    comments: Vec<bool>,
    literals: Vec<bool>,
}

fn mark_non_structural(structural: &mut [u8], mask: &mut [bool], start: usize, end: usize) {
    for index in start..end {
        mask[index] = true;
        if structural[index] != b'\n' {
            structural[index] = b' ';
        }
    }
}

fn raw_string_opening(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    if start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        return None;
    }

    let mut cursor = if bytes.get(start) == Some(&b'r') {
        start + 1
    } else if bytes.get(start) == Some(&b'b') && bytes.get(start + 1) == Some(&b'r') {
        start + 2
    } else {
        return None;
    };
    let mut hashes = 0;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }

    (bytes.get(cursor) == Some(&b'"')).then_some((cursor, hashes))
}

fn raw_string_end(bytes: &[u8], quote: usize, hashes: usize) -> usize {
    let mut cursor = quote + 1;
    while cursor < bytes.len() {
        if bytes[cursor] == b'"'
            && cursor + hashes < bytes.len()
            && bytes[cursor + 1..=cursor + hashes]
                .iter()
                .all(|byte| *byte == b'#')
        {
            return cursor + hashes + 1;
        }
        cursor += 1;
    }
    bytes.len()
}

fn quoted_string_opening(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes.get(start) == Some(&b'"') {
        return Some(start);
    }
    if matches!(bytes.get(start), Some(b'b' | b'c')) && bytes.get(start + 1) == Some(&b'"') {
        return Some(start + 1);
    }
    None
}

fn quoted_string_end(bytes: &[u8], quote: usize) -> usize {
    let mut cursor = quote + 1;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'\\' => cursor = (cursor + 2).min(bytes.len()),
            b'"' => return cursor + 1,
            _ => cursor += 1,
        }
    }
    bytes.len()
}

fn character_literal_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(start) != Some(&b'\'') {
        return None;
    }

    let mut cursor = start + 1;
    if bytes.get(cursor) == Some(&b'\\') {
        cursor += 1;
        match bytes.get(cursor) {
            Some(b'u') if bytes.get(cursor + 1) == Some(&b'{') => {
                cursor += 2;
                cursor += bytes[cursor..].iter().position(|byte| *byte == b'}')? + 1;
            }
            Some(b'x') => cursor = (cursor + 3).min(bytes.len()),
            Some(_) => cursor += 1,
            None => return None,
        }
    } else {
        let character = source[cursor..].chars().next()?;
        if character == '\n' || character == '\r' || character == '\'' {
            return None;
        }
        cursor += character.len_utf8();
    }

    (bytes.get(cursor) == Some(&b'\'')).then_some(cursor + 1)
}

fn lexical_mask(source: &str, hash_line_comments: bool) -> LexicalMask {
    let bytes = source.as_bytes();
    let mut structural = bytes.to_vec();
    let mut comments = vec![false; bytes.len()];
    let mut literals = vec![false; bytes.len()];
    let mut cursor = 0;

    while cursor < bytes.len() {
        if bytes.get(cursor) == Some(&b'/') && bytes.get(cursor + 1) == Some(&b'/') {
            let end = bytes[cursor..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| cursor + offset);
            mark_non_structural(&mut structural, &mut comments, cursor, end);
            cursor = end;
            continue;
        }

        if hash_line_comments && bytes.get(cursor) == Some(&b'#') {
            let end = bytes[cursor..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |offset| cursor + offset);
            mark_non_structural(&mut structural, &mut comments, cursor, end);
            cursor = end;
            continue;
        }

        if bytes.get(cursor) == Some(&b'/') && bytes.get(cursor + 1) == Some(&b'*') {
            let mut end = cursor + 2;
            let mut depth = 1_u32;
            while end < bytes.len() && depth > 0 {
                if bytes.get(end) == Some(&b'/') && bytes.get(end + 1) == Some(&b'*') {
                    depth += 1;
                    end += 2;
                } else if bytes.get(end) == Some(&b'*') && bytes.get(end + 1) == Some(&b'/') {
                    depth -= 1;
                    end += 2;
                } else {
                    end += 1;
                }
            }
            mark_non_structural(&mut structural, &mut comments, cursor, end);
            cursor = end;
            continue;
        }

        if let Some((quote, hashes)) = raw_string_opening(bytes, cursor) {
            let end = raw_string_end(bytes, quote, hashes);
            mark_non_structural(&mut structural, &mut literals, cursor, end);
            cursor = end;
            continue;
        }

        if let Some(quote) = quoted_string_opening(bytes, cursor) {
            let end = quoted_string_end(bytes, quote);
            mark_non_structural(&mut structural, &mut literals, cursor, end);
            cursor = end;
            continue;
        }

        if let Some(end) = character_literal_end(source, cursor) {
            mark_non_structural(&mut structural, &mut literals, cursor, end);
            cursor = end;
            continue;
        }

        cursor += 1;
    }

    LexicalMask {
        structural: String::from_utf8(structural).expect("masked source remains UTF-8"),
        comments,
        literals,
    }
}

fn literal_only(source: &str) -> String {
    let lexical = lexical_mask(source, false);
    let mut bytes = source.as_bytes().to_vec();
    for (index, byte) in bytes.iter_mut().enumerate() {
        if !lexical.literals[index] && *byte != b'\n' {
            *byte = b' ';
        }
    }
    String::from_utf8(bytes).expect("literal-only source remains UTF-8")
}

fn balanced_delimiter_end(
    structural: &str,
    opening: usize,
    opening_delimiter: u8,
    closing_delimiter: u8,
) -> Option<usize> {
    let mut depth = 0_u32;
    for (offset, byte) in structural.as_bytes()[opening..].iter().enumerate() {
        if *byte == opening_delimiter {
            depth += 1;
        } else if *byte == closing_delimiter {
            depth -= 1;
            if depth == 0 {
                return Some(opening + offset);
            }
        }
    }
    None
}

fn extract_braced_block(source: &str, marker: &str, hash_line_comments: bool) -> String {
    let lexical = lexical_mask(source, hash_line_comments);
    let start = lexical
        .structural
        .find(marker)
        .unwrap_or_else(|| panic!("missing block marker: {marker}"));
    let opening = lexical.structural[start..]
        .find('{')
        .map(|offset| start + offset)
        .unwrap_or_else(|| panic!("missing opening brace after marker: {marker}"));
    let closing = balanced_delimiter_end(&lexical.structural, opening, b'{', b'}')
        .unwrap_or_else(|| panic!("unterminated block marker: {marker}"));

    lexical.structural[start..=closing].to_string()
}

#[derive(Debug)]
struct MethodInvocation {
    arguments: Vec<String>,
    start_offset: usize,
    end_offset: usize,
    start_line: usize,
    end_line: usize,
}

fn source_line_at(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count()
        + 1
}

fn normalize_rust_expression(
    source: &str,
    lexical: &LexicalMask,
    start: usize,
    end: usize,
) -> String {
    let bytes = source.as_bytes();
    let mut normalized = Vec::with_capacity(end - start);

    for (index, byte) in bytes.iter().enumerate().take(end).skip(start) {
        if lexical.comments[index] {
            continue;
        }
        if lexical.literals[index] || !byte.is_ascii_whitespace() {
            normalized.push(*byte);
        }
    }

    String::from_utf8(normalized).expect("normalized Rust expression remains UTF-8")
}

fn split_invocation_arguments(
    source: &str,
    lexical: &LexicalMask,
    start: usize,
    end: usize,
) -> Vec<String> {
    let structural = lexical.structural.as_bytes();
    let mut arguments = Vec::new();
    let mut argument_start = start;
    let mut parentheses = 0_u32;
    let mut brackets = 0_u32;
    let mut braces = 0_u32;

    for (index, byte) in structural.iter().enumerate().take(end).skip(start) {
        match *byte {
            b'(' => parentheses += 1,
            b')' => parentheses = parentheses.saturating_sub(1),
            b'[' => brackets += 1,
            b']' => brackets = brackets.saturating_sub(1),
            b'{' => braces += 1,
            b'}' => braces = braces.saturating_sub(1),
            b',' if parentheses == 0 && brackets == 0 && braces == 0 => {
                let argument = normalize_rust_expression(source, lexical, argument_start, index);
                if !argument.is_empty() {
                    arguments.push(argument);
                }
                argument_start = index + 1;
            }
            _ => {}
        }
    }

    let argument = normalize_rust_expression(source, lexical, argument_start, end);
    if !argument.is_empty() {
        arguments.push(argument);
    }
    arguments
}

fn extract_method_invocations(
    source: &str,
    lexical: &LexicalMask,
    method: &str,
) -> Vec<MethodInvocation> {
    let marker = format!(".{method}");
    let structural = lexical.structural.as_bytes();
    let mut invocations = Vec::new();
    let mut search_offset = 0;

    while let Some(relative_start) = lexical.structural[search_offset..].find(&marker) {
        let start = search_offset + relative_start;
        let mut opening = start + marker.len();
        while structural
            .get(opening)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            opening += 1;
        }
        if structural.get(opening) != Some(&b'(') {
            search_offset = start + marker.len();
            continue;
        }

        let Some(closing) = balanced_delimiter_end(&lexical.structural, opening, b'(', b')') else {
            break;
        };
        invocations.push(MethodInvocation {
            arguments: split_invocation_arguments(source, lexical, opening + 1, closing),
            start_offset: start,
            end_offset: closing,
            start_line: source_line_at(source, start),
            end_line: source_line_at(source, closing),
        });
        search_offset = closing + 1;
    }

    invocations
}

fn has_matching_following_invocation(
    invalidation: &MethodInvocation,
    notifications: &[MethodInvocation],
) -> bool {
    notifications.iter().any(|notification| {
        notification.start_offset > invalidation.end_offset
            && notification.start_line <= invalidation.end_line + 3
            && notification.arguments == invalidation.arguments
    })
}

fn permission_invalidation_violations(relative_path: &str, source: &str) -> Vec<String> {
    let lexical = lexical_mask(source, false);
    let user_notifications =
        extract_method_invocations(source, &lexical, "notify_permission_changed");
    let tenant_notifications =
        extract_method_invocations(source, &lexical, "notify_all_permissions_changed");
    let mut violations = Vec::new();

    for invalidation in extract_method_invocations(source, &lexical, "invalidate_permission_tenant")
    {
        if !has_matching_following_invocation(&invalidation, &tenant_notifications) {
            violations.push(format!(
                "{relative_path}:{}: tenant invalidation must emit tenant permission_changed with matching tenant",
                invalidation.start_line
            ));
        }
    }

    for invalidation in extract_method_invocations(source, &lexical, "invalidate_permission_user") {
        if !has_matching_following_invocation(&invalidation, &user_notifications) {
            violations.push(format!(
                "{relative_path}:{}: user invalidation must emit tenant permission_changed with matching tenant and user",
                invalidation.start_line
            ));
        }
    }

    violations
}

fn backend_rs_files() -> Vec<PathBuf> {
    [manifest_dir().join("src"), manifest_dir().join("crates")]
        .into_iter()
        .flat_map(|root| {
            list_files(root, |path| {
                path.extension().is_some_and(|ext| ext == "rs")
                    && !is_rust_test_module(path)
                    && !path.components().any(|part| {
                        part.as_os_str() == "integration_tests"
                            || part.as_os_str() == "school-test-db"
                    })
            })
        })
        .collect()
}

fn module_rs_files() -> Vec<PathBuf> {
    [
        "src/system",
        "src/adapters",
        "crates/school-academic-core-http/src",
        "crates/school-academic-delivery-http/src",
        "crates/school-academic-assessment-http/src",
        "crates/school-academic-timetable-http/src",
        "crates/school-academic-results-http/src",
        "crates/school-academic-lifecycle-http/src",
        "crates/school-academic-core/src/policies",
        "crates/school-academic-delivery/src/policies",
        "crates/school-certificates-http/src",
        "crates/school-files-http/src",
        "crates/school-navigation/src",
        "crates/school-navigation-http/src",
        "crates/school-notifications/src",
        "crates/school-notifications-http/src",
        "crates/school-administration/src",
        "crates/school-administration-http/src",
        "crates/school-budget-http/src",
        "crates/school-students-http/src",
        "crates/school-students/src/parents",
        "crates/school-staff-http/src",
        "crates/school-staff/src/achievement",
        "crates/school-supervision-http/src",
        "crates/school-admission-http/src",
        "crates/school-question-bank-http/src",
        "crates/school-fonts-http/src",
        "crates/school-calendar-http/src",
        "crates/school-calendar/src/delivery",
        "crates/school-calendar/src/delivery.rs",
        "crates/school-attendance-http/src",
        "crates/school-attendance/src/application",
        "crates/school-attendance/src/application.rs",
        "crates/school-attendance/src/runtime.rs",
        "crates/school-behavior-http/src",
        "crates/school-student-care-http/src",
        "crates/school-workflow-http/src/http",
        "crates/school-auth-http/src/http",
        "crates/school-auth/src/consent",
    ]
    .into_iter()
    .flat_map(|root| {
        let root = manifest_dir().join(root);
        if root.is_file() {
            return vec![root];
        }
        list_files(root, |path| {
            path.extension().is_some_and(|ext| ext == "rs") && !is_rust_test_module(path)
        })
    })
    .collect()
}

fn is_rust_test_module(path: &Path) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| stem == "tests" || stem.ends_with("_tests"))
}

fn strip_cfg_test_modules(source: &str) -> String {
    let lexical = lexical_mask(source, false);
    let structural = lexical.structural.as_str();
    let attribute = Regex::new(r"#\s*\[").expect("valid outer attribute regex");
    let test_cfg = Regex::new(r"^#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]$")
        .expect("valid test configuration regex");
    let module =
        Regex::new(r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+(?:r#)?[A-Za-z_][A-Za-z0-9_]*\s*")
            .expect("valid module declaration regex");
    let mut runtime = source.as_bytes().to_vec();
    let mut cursor = 0;

    while let Some(found) = attribute.find(&structural[cursor..]) {
        let start = cursor + found.start();
        let mut next_attribute = start;
        let mut test_only = false;
        let attributes_end = loop {
            let opening = next_attribute
                + structural[next_attribute..]
                    .find('[')
                    .expect("attribute must contain its opening bracket");
            let closing = balanced_delimiter_end(structural, opening, b'[', b']')
                .expect("outer attribute must have balanced brackets");
            test_only |= test_cfg.is_match(&structural[next_attribute..=closing]);
            let after = closing + 1;
            let following =
                after + structural[after..].len() - structural[after..].trim_start().len();
            if attribute
                .find(&structural[following..])
                .is_some_and(|next| next.start() == 0)
            {
                next_attribute = following;
            } else {
                break after;
            }
        };
        cursor = attributes_end;
        if !test_only {
            continue;
        }
        let Some(declaration) = module.find(&structural[attributes_end..]) else {
            continue;
        };
        let delimiter = attributes_end + declaration.end();
        let closing = match structural.as_bytes().get(delimiter) {
            Some(b'{') => balanced_delimiter_end(structural, delimiter, b'{', b'}')
                .expect("cfg(test) module must have balanced braces"),
            Some(b';') => delimiter,
            _ => continue,
        };
        for byte in &mut runtime[start..=closing] {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = b' ';
            }
        }
        cursor = closing + 1;
    }

    String::from_utf8(runtime).expect("masking cfg(test) modules preserves UTF-8")
}

fn module_handler_files() -> Vec<PathBuf> {
    module_rs_files()
        .into_iter()
        .filter(|path| {
            let text = path.to_string_lossy().replace('\\', "/");
            text.ends_with("/handlers.rs")
                || text.ends_with("_handlers.rs")
                || text.ends_with("/feature_toggles.rs")
                || text.ends_with("/register_routes.rs")
                || text.ends_with("/version_handlers.rs")
                || text.contains("/handlers/")
        })
        .collect()
}

fn module_service_files() -> Vec<PathBuf> {
    module_rs_files()
        .into_iter()
        .filter(|path| {
            let text = path.to_string_lossy().replace('\\', "/");
            text.ends_with("/services.rs")
                || text.contains("/services/")
                || text.ends_with("school-notifications/src/publisher.rs")
                || text.ends_with("school-calendar/src/delivery.rs")
                || text.contains("school-calendar/src/delivery/")
                || text.ends_with("school-attendance/src/application.rs")
                || text.contains("school-attendance/src/application/")
        })
        .collect()
}

fn is_reexport_only_service_file(source: &str) -> bool {
    let source = strip_comments(source);
    let logic_declaration =
        Regex::new(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:async\s+)?fn|struct|enum|const)\s+")
            .expect("valid service logic declaration regex");

    let has_module_or_reexport = source.lines().map(str::trim).any(|line| {
        line.starts_with("mod ") || line.starts_with("pub mod ") || line.starts_with("pub use ")
    });

    has_module_or_reexport && !logic_declaration.is_match(&source)
}

#[test]
fn rust_module_roots_use_rust_2018_style() {
    let legacy_module_roots = list_files(manifest_dir().join("src"), |path| {
        path.file_name().is_some_and(|name| name == "mod.rs")
    });

    assert!(
        legacy_module_roots.is_empty(),
        "module roots should use foo.rs + foo/ children instead of mod.rs: {:?}",
        legacy_module_roots
            .iter()
            .map(|path| relative(path))
            .collect::<Vec<_>>()
    );
}

#[test]
fn backend_runtime_uses_organization_units_not_department_tables() {
    let legacy_organization_runtime_patterns = Regex::new(
        r"\bdepartments\b|\bdepartment_members\b|\bdepartment_permissions\b|\bpermission_delegations\b|\bdepartment_id\b|\bparent_department_id\b|\bis_primary_department\b|/api/departments|/api/lookup/departments",
    )
    .expect("valid regex");
    let mut violations = Vec::new();

    for file in backend_rs_files() {
        let source = read_source(&file);
        if legacy_organization_runtime_patterns.is_match(&source) {
            violations.push(relative(&file));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn backend_permission_contracts_use_organization_units_not_department_names() {
    let legacy_permission_patterns = Regex::new(
        r#""[^"]*(?:dept_work|\.department)[^"]*"|\bDEPT_WORK_[A-Z0-9_]*\b|\bACADEMIC_CURRICULUM_MANAGE_DEPT\b"#,
    )
    .expect("valid regex");
    let mut violations = Vec::new();

    for file in backend_rs_files() {
        let source = read_source(&file);
        if legacy_permission_patterns.is_match(&source) {
            violations.push(relative(&file));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn active_migrations_are_clean_sequential_timeline() {
    let migrations_dir = manifest_dir().join("migrations");
    let mut active_migrations = list_files(&migrations_dir, |path| {
        path.extension().and_then(|extension| extension.to_str()) == Some("sql")
    })
    .into_iter()
    .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
    .collect::<Vec<_>>();
    active_migrations.sort();

    assert_eq!(
        active_migrations.first().map(String::as_str),
        Some("001_baseline.sql")
    );

    let migration_name_pattern =
        Regex::new(r"^(\d{3})_[a-z0-9_]+\.sql$").expect("valid migration name regex");
    for (index, migration) in active_migrations.iter().enumerate() {
        let captures = migration_name_pattern
            .captures(migration)
            .unwrap_or_else(|| panic!("invalid active migration name: {migration}"));
        let version = captures[1]
            .parse::<usize>()
            .unwrap_or_else(|_| panic!("invalid migration version: {migration}"));
        assert_eq!(
            version,
            index + 1,
            "active migrations must stay sequential after the clean baseline"
        );
    }

    let legacy_dir = manifest_dir().join("migrations_legacy");
    assert!(
        legacy_dir.join("001_create_users.sql").exists()
            && legacy_dir
                .join("127_canonical_permission_code_contracts.sql")
                .exists(),
        "historical migrations should be archived under {} and must not be runtime migrations",
        repo_relative(&legacy_dir)
    );
}

#[test]
fn auth_session_migration_is_forward_only_and_hash_only() {
    let migration = read_source(manifest_dir().join("migrations/034_auth_sessions.sql"));

    for required in [
        "CREATE TABLE auth_sessions",
        "current_token_hash BYTEA NOT NULL",
        "previous_token_hash BYTEA",
        "CREATE UNIQUE INDEX auth_sessions_current_token_hash_key",
        "CREATE UNIQUE INDEX auth_sessions_previous_token_hash_key",
        "CREATE TABLE auth_login_throttles",
        "PRIMARY KEY (bucket_kind, bucket_hash)",
    ] {
        assert!(migration.contains(required), "missing `{required}`");
    }

    for forbidden in [
        "raw_token",
        "csrf_token",
        "username TEXT",
        "ip_address",
        "user_agent",
    ] {
        assert!(
            !migration.contains(forbidden),
            "forbidden persisted field `{forbidden}`"
        );
    }
}

#[test]
fn certificate_migration_keeps_issued_records_restrictive_and_permanent() {
    let migration_path = manifest_dir().join("migrations/035_certificate_issuance.sql");
    let migration = read_source(&migration_path);
    let certificate_reference = Regex::new(
        r"(?i)REFERENCES\s+certificates\s*\(\s*id\s*\)\s+ON\s+DELETE\s+(?P<action>[A-Z_]+)",
    )
    .expect("valid certificate reference regex");
    let delete_actions = certificate_reference
        .captures_iter(&migration)
        .map(|captures| {
            captures
                .name("action")
                .expect("delete action")
                .as_str()
                .to_ascii_uppercase()
        })
        .collect::<Vec<_>>();

    assert_eq!(
        delete_actions.len(),
        4,
        "candidate and replacement links must remain explicit in {}",
        repo_relative(&migration_path)
    );
    assert!(
        delete_actions.iter().all(|action| action == "RESTRICT"),
        "no foreign key may cascade into issued certificates: {delete_actions:?}"
    );
    assert!(migration.contains("CREATE FUNCTION prevent_certificate_delete()"));
    assert!(migration.contains("CREATE FUNCTION enforce_certificate_snapshot_immutability()"));
}

#[test]
fn certificate_campaign_hard_delete_exists_only_in_the_guarded_forward_migration() {
    let original_path = manifest_dir().join("migrations/035_certificate_issuance.sql");
    let original = read_source(&original_path);
    assert!(original.contains("CREATE FUNCTION prevent_certificate_delete()"));
    assert!(original.contains("RAISE EXCEPTION 'issued certificates cannot be deleted'"));

    let purge_path = manifest_dir().join("migrations/039_certificate_campaign_purge.sql");
    let purge = read_source(&purge_path);
    for required in [
        "certificate_campaign_purge_guard_allows",
        "certificate_file_purge_guard_allows",
        "finalize_certificate_campaign_purge",
        "current_setting('schoolorbit.certificate_purge_campaign_id'",
        "DELETE FROM files AS file",
    ] {
        assert!(
            purge.contains(required),
            "guarded purge migration is missing `{required}`"
        );
    }

    let hard_delete =
        Regex::new(r"(?i)DELETE\s+FROM\s+files\b").expect("valid File Platform hard-delete regex");
    let migration_hard_deletes = list_files(manifest_dir().join("migrations"), |path| {
        path.extension().and_then(|extension| extension.to_str()) == Some("sql")
    })
    .into_iter()
    .filter(|path| hard_delete.is_match(&strip_comments(&read_source(path))))
    .map(|path| relative(&path))
    .collect::<Vec<_>>();
    assert_eq!(
        migration_hard_deletes,
        vec!["migrations/039_certificate_campaign_purge.sql"],
        "File Platform metadata may be hard-deleted only by migration 039's guarded finalizer"
    );

    for path in backend_rs_files() {
        let source = strip_comments(&read_source(&path));
        assert!(
            !hard_delete.is_match(&source),
            "application Rust must not hard-delete File Platform metadata: {}",
            relative(&path)
        );
    }
}

#[test]
fn certificate_runtime_keeps_handlers_thin_proofs_private_and_renders_ephemeral() {
    let handlers_path = manifest_dir().join("crates/school-certificates-http/src/handlers.rs");
    let handlers = strip_comments(&read_source(&handlers_path));
    let certificate_services = list_files(
        workspace_crate_dir("school-certificates").join("src/services"),
        |path| {
            path.extension().is_some_and(|extension| extension == "rs")
                && !is_rust_test_module(path)
        },
    )
    .into_iter()
    .map(read_source)
    .collect::<Vec<_>>()
    .join("\n");
    let certificate_migrations = list_files(manifest_dir().join("migrations"), |path| {
        path.extension().and_then(|extension| extension.to_str()) == Some("sql")
    })
    .into_iter()
    .map(read_source)
    .collect::<Vec<_>>()
    .join("\n");

    assert!(handlers.contains("use crate::permission_codes_generated as codes;"));
    for forbidden in [
        "sqlx::query",
        ".fetch_",
        ".execute(",
        ".begin(",
        "QueryBuilder",
        "PgPool",
    ] {
        assert!(
            !handlers.contains(forbidden),
            "certificate handlers must delegate database work; found `{forbidden}` in {}",
            repo_relative(&handlers_path)
        );
    }

    for handler_name in [
        "verify_certificate_manually",
        "verify_certificate_by_qr",
        "create_public_certificate_render_manifest",
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(
            handler.contains("tenant_context(&state.auth_runtime, &headers).await?"),
            "public handler `{handler_name}` must resolve only public tenant context"
        );
        assert!(
            !handler.contains("AuthenticatedSession")
                && !handler.contains("actor_tenant_context_from_session"),
            "public handler `{handler_name}` must not cross the authenticated actor boundary"
        );
    }

    let sql_max =
        Regex::new(r#"(?is)\"[^\"]*\bMAX\s*\("#).expect("valid certificate SQL MAX regex");
    assert!(!sql_max.is_match(&literal_only(
        r#"let label = "counter"; let value = left.max(right);"#
    )));
    assert!(sql_max.is_match(&literal_only(
        r#"let query = "SELECT MAX(sequence) FROM certificates";"#
    )));
    assert!(
        !sql_max.is_match(&literal_only(&certificate_services)),
        "certificate numbering must use locked counters, never SQL MAX(...)"
    );

    let sensitive_candidate_boundary = [
        extract_braced_block(
            &handlers,
            "pub async fn import_certificate_candidates",
            false,
        ),
        read_source(
            workspace_crate_dir("school-certificates").join("src/services/import_validation.rs"),
        ),
        read_source(
            workspace_crate_dir("school-certificates").join("src/services/candidate_service.rs"),
        ),
    ]
    .join("\n");
    let sensitive_candidate_structure = lexical_mask(&sensitive_candidate_boundary, false);
    let log_macro =
        Regex::new(r"(?:(?:tracing|log)::)?(?:trace|debug|info|warn|error)!|(?:e?println|dbg)!")
            .expect("valid certificate logging regex");
    assert!(
        !log_macro.is_match(&sensitive_candidate_structure.structural),
        "certificate import rows and candidate request bodies must never be logged"
    );

    let raw_permission = Regex::new(
        r#"\"certificate\.(?:read|create|update|delete|submit|issue|revoke|download)\.[^\"]+\""#,
    )
    .expect("valid raw certificate permission regex");
    let cfg_test_fixture = r#"
const BEFORE: &str = "certificate.read.school";
#[cfg(test)]
mod tests {
    const ALLOWED: &str = "certificate.read.own";
}
const AFTER: &str = "certificate.issue.school";
"#;
    let stripped_fixture = strip_cfg_test_modules(cfg_test_fixture);
    assert_eq!(raw_permission.find_iter(&stripped_fixture).count(), 2);
    assert!(!stripped_fixture.contains("certificate.read.own"));
    for file in backend_rs_files() {
        if relative(&file) == "crates/school-permissions/src/registry_generated.rs"
            || file.ends_with("permission_codes_generated.rs")
        {
            continue;
        }
        let source = read_source(&file);
        let runtime_source = strip_cfg_test_modules(&source);
        assert!(
            !raw_permission.is_match(&runtime_source),
            "runtime certificate permissions must use generated constants: {}",
            relative(&file)
        );
    }

    let migration = read_source(manifest_dir().join("migrations/035_certificate_issuance.sql"));
    let certificate_table = migration
        .split("CREATE TABLE certificates (")
        .nth(1)
        .and_then(|tail| tail.split("\n);").next())
        .expect("certificate table definition");
    assert!(certificate_table.contains("qr_proof_encrypted TEXT NOT NULL"));
    assert!(certificate_table.contains("qr_proof_hash CHAR(64) NOT NULL"));
    let certificate_persistence_statement = Regex::new(
        r"(?is)(?:CREATE\s+TABLE\s+certificates\s*\(|ALTER\s+TABLE\s+certificates\b).*?;",
    )
    .expect("valid certificate persistence statement regex");
    let certificate_statements = certificate_persistence_statement
        .find_iter(&certificate_migrations)
        .map(|statement| statement.as_str().to_ascii_lowercase())
        .collect::<Vec<_>>();
    assert!(
        !certificate_statements.is_empty(),
        "certificate persistence statements must remain migration-owned"
    );
    for statement in &certificate_statements {
        for forbidden in [
            "proof_plaintext",
            "plaintext_proof",
            "generated_pdf",
            "rendered_pdf",
            "pdf_file_id",
            "output_file_id",
            "storage_key",
            "object_key",
            "download_url",
        ] {
            assert!(
                !statement.contains(forbidden),
                "certificates must not persist `{forbidden}`"
            );
        }
    }
    let plaintext_proof_column =
        Regex::new(r"(?im)(?:^\s*(?:qr_)?proof\s+|\bADD\s+COLUMN\s+(?:qr_)?proof\s+)")
            .expect("valid plaintext proof column regex");
    for statement in &certificate_statements {
        assert!(
            !plaintext_proof_column.is_match(statement),
            "certificate proofs may be persisted only as ciphertext plus a domain-separated hash"
        );
    }
    let template_history =
        Regex::new(r"(?i)CREATE\s+TABLE\s+certificate_template_(?:history|histories|versions?)\b")
            .expect("valid certificate template history regex");
    assert!(
        !template_history.is_match(&certificate_migrations),
        "certificate layouts intentionally update in place; no template history table is allowed"
    );

    let file_purposes =
        read_source(workspace_crate_dir("school-file-contracts").join("src/platform_types.rs"));
    for required in [
        "CertificateTemplateBackground",
        "CertificateTemplateImage",
        "SchoolFont",
    ] {
        assert!(file_purposes.contains(required));
    }
    for forbidden in [
        "CertificateTemplateFont",
        "CertificatePdf",
        "CertificateOutput",
        "certificate_pdf",
        "certificate_output",
        "certificate_generated",
    ] {
        assert!(
            !file_purposes.contains(forbidden),
            "generated certificate PDFs must remain browser-created and ephemeral"
        );
    }
}

#[test]
fn exam_invigilator_conflict_migration_drops_day_staff_unique_constraint() {
    let creation_migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("019_academic_exam_schedule.sql"),
    );
    let conflict_migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("020_academic_exam_invigilator_live_range_conflicts.sql"),
    );

    assert!(
        creation_migration.contains("UNIQUE (exam_day_id, staff_id)"),
        "migration 019 should remain immutable and document the original day/staff uniqueness"
    );
    assert!(
        creation_migration.contains("UNIQUE (day_room_assignment_id, staff_id)"),
        "room-assignment/staff uniqueness must remain part of the original schema"
    );
    assert!(conflict_migration.contains(
        "DROP CONSTRAINT IF EXISTS academic_exam_day_invigilators_exam_day_id_staff_id_key"
    ));
    assert!(conflict_migration
        .contains("CREATE INDEX IF NOT EXISTS idx_academic_exam_day_invigilators_exam_day_staff"));
    assert!(
        conflict_migration.contains("ON academic_exam_day_invigilators (exam_day_id, staff_id)")
    );
    assert!(
        !conflict_migration.contains("UNIQUE INDEX"),
        "staff/day lookup index must not be unique"
    );
}

#[test]
fn exam_day_order_migration_drops_sort_order_column() {
    let migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("021_academic_exam_day_drop_sort_order.sql"),
    );

    assert!(migration
        .contains("DROP CONSTRAINT IF EXISTS academic_exam_days_exam_round_id_sort_order_key"));
    assert!(migration.contains("DROP COLUMN IF EXISTS sort_order"));
}

#[test]
fn exam_round_kind_migration_adds_midterm_final_contract() {
    let migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("022_academic_exam_round_exam_kind.sql"),
    );

    assert!(
        migration.contains("ADD COLUMN exam_kind TEXT NOT NULL DEFAULT 'midterm'"),
        "exam rounds need a non-null default kind for existing tenants"
    );
    assert!(
        migration.contains("exam_kind IN ('midterm', 'final')"),
        "exam round kind must stay limited to the supported assessment categories"
    );
}

#[test]
fn academic_exam_days_use_date_ordering_without_sort_order_contract() {
    let model = read_source(
        workspace_crate_dir("school-academic-assessment").join("src/exam_schedule/models.rs"),
    );
    let service_dir = workspace_crate_dir("school-academic-assessment").join("src/exam_schedule");
    let service = [
        service_dir.join("services.rs"),
        service_dir.join("services/rounds_and_days.rs"),
        service_dir.join("services/workspace.rs"),
    ]
    .into_iter()
    .map(read_source)
    .collect::<Vec<_>>()
    .join("\n");

    assert!(!model.contains("sort_order"));
    assert!(!service.contains("sort_order"));
    assert!(service.contains("ORDER BY exam_date ASC, start_time ASC, id ASC"));
    assert!(service.contains("ORDER BY day.exam_date,"));
}

#[test]
fn organization_baseline_migration_defines_canonical_school_structure() {
    let migration_path = active_baseline_migration_path();
    let source = read_source(&migration_path);

    for required_fragment in [
        "ORG-BASELINE-V1",
        "'SCHOOL'",
        "DIR-01",
        "ACAD-01",
        "STU-01",
        "PER-01",
        "BUD-01",
        "GEN-01",
        "GEN-DOC",
        "SUBJ-OC",
        "\"subject_group_id\"",
    ] {
        assert!(
            source.contains(required_fragment),
            "{} must contain `{required_fragment}`",
            repo_relative(&migration_path)
        );
    }

    assert!(
        !source.contains("SUBJ-OT") && !source.contains("department"),
        "{} must be a clean organization-unit baseline without legacy department aliases",
        repo_relative(&migration_path)
    );
}

#[test]
fn organization_permission_grant_baseline_is_deterministic() {
    let migration_path = active_baseline_migration_path();
    let source = read_source(&migration_path);

    for required_fragment in [
        "CREATE TABLE \"organization_permission_grants\"",
        "academic_curriculum.manage.organization_unit",
        "academic_curriculum.manage.organization_tree",
        "organization_work.approve.organization_unit",
        "staff_profile.read.organization_tree",
        "staff_profile.read.school",
        "staff_pii.read.school",
        "SCHOOL",
        "director",
        "deputy_director",
        "deputy_head",
    ] {
        assert!(
            source.contains(required_fragment),
            "{} must contain `{required_fragment}`",
            repo_relative(&migration_path)
        );
    }
}

#[test]
fn effective_permissions_do_not_inherit_child_organization_grants() {
    let permission_middleware =
        read_source(workspace_crate_dir("school-authorization").join("src/permissions.rs"));

    assert!(
        !permission_middleware.contains("Parent-leader inheritance"),
        "effective permissions must come from explicit role, membership grant, or delegation only"
    );
    assert!(
        !permission_middleware.contains("JOIN organization_units child"),
        "parent organization leaders must not implicitly inherit child organization grants"
    );
    assert!(
        !permission_middleware.contains("child.parent_unit_id = om.organization_unit_id"),
        "use explicit organization_tree policies instead of hidden child-grant inheritance"
    );
}

#[test]
fn academic_curriculum_school_permissions_replace_owner_scopes() {
    let backend_registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let frontend_registry =
        read_source(repo_root().join("frontend-school/src/lib/permissions/registry.generated.ts"));
    let migration =
        read_source(manifest_dir().join("migrations/094_curriculum_school_permissions.sql"));
    for source in [&backend_registry, &frontend_registry, &migration] {
        for code in [
            "academic_curriculum.read.school",
            "academic_curriculum.manage.school",
        ] {
            assert!(
                source.contains(code),
                "school curriculum permission must be registered: {code}"
            );
        }
    }
    for registry in [&backend_registry, &frontend_registry] {
        for scope in ["organization_unit", "organization_tree"] {
            for action in ["read", "manage"] {
                assert!(
                    !registry.contains(&format!("academic_curriculum.{action}.{scope}")),
                    "retired curriculum ownership permission must not return"
                );
            }
        }
    }
}

#[test]
fn academic_assessment_plans_are_offering_and_term_scoped() {
    let migration_path = manifest_dir()
        .join("migrations")
        .join("043_academic_consumer_cutover.sql");
    let migration = read_source(&migration_path);
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
    ));
    let models = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/models.rs"),
    ));

    for required_fragment in [
        "ADD COLUMN learning_offering_id UUID",
        "ADD COLUMN academic_year_id UUID",
        "FOREIGN KEY (learning_offering_id, academic_term_id, academic_year_id)",
        "UNIQUE (learning_offering_id)",
    ] {
        assert!(
            migration.contains(required_fragment),
            "{} must contain `{required_fragment}`",
            repo_relative(&migration_path)
        );
    }

    assert!(
        service.contains("FROM learning_offerings offering")
            && service.contains(
                "LEFT JOIN course_assessment_plans plan ON plan.learning_offering_id = offering.id"
            )
            && service.contains("offering.academic_term_id = $1"),
        "assessment list must use offering identity within an explicit academic term"
    );
    assert!(
        !service.contains("classroom_course_id") && !service.contains("academic_semester_id"),
        "assessment service must not use legacy course or semester identity"
    );
    assert!(models.contains("pub offering_id: Uuid"));
    assert!(models.contains("pub academic_term_id: Uuid"));
    assert!(models.contains("pub academic_year_id: Uuid"));
}

#[test]
fn academic_assessment_unions_resource_and_current_assignment_scope() {
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
    ));
    let models = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/models.rs"),
    ));
    let backend_registry = strip_comments(&read_source(
        manifest_dir().join("crates/school-permissions/src/registry_generated.rs"),
    ));
    let list = extract_source_block(
        &service,
        "pub async fn list_assessment_plans_on_connection(",
        false,
    );
    let policy = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/policy/assessment.rs"),
    ));
    let detail_policy = extract_source_block(
        &policy,
        "pub async fn require_assessment_plan_access_on_connection(",
        false,
    );
    let detail_flow = normalize_rust_expression(
        &detail_policy,
        &lexical_mask(&detail_policy, false),
        0,
        detail_policy.len(),
    );

    assert!(
        backend_registry.contains("academic_assessment.read.organization_unit"),
        "assessment organization-unit read permission must remain registered"
    );
    assert!(
        list.contains("AcademicResourceListFilter")
            && list.contains("access.allowed_organization_unit_ids()")
            && list.contains(
                "AND ($4 OR offering.owning_organization_unit_id = ANY($5) OR EXISTS ("
            )
            && list.contains("AND $6::uuid IS NOT NULL")
            && list.contains("AND learning_group.id = ANY($9::uuid[])"),
        "assessment list must union school, exact organization ownership and current group assignment"
    );
    assert!(
        detail_flow.contains("school_academic_delivery::services::current::group_teacher_assignments_on_connection(connection,year,term,&group_ids,)")
            && detail_flow.contains(".any(|group|group.teacher_ids.contains(&actor.user_id))")
            && detail_flow.contains("resource_access_policy::academic_resource_access_for(&filter,owning_organization_unit_id,actor_is_assigned,)"),
        "assessment detail policy must union the same resource ownership and context-bound Delivery membership"
    );
    assert!(
        models.contains("pub learning_group_ids: Vec<Uuid>"),
        "assessment summaries must expose their canonical learning groups"
    );
}

#[test]
fn academic_assessment_teacher_scope_uses_delivery_ids_before_pagination() {
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
    ));
    let list = extract_source_block(
        &service,
        "pub async fn list_assessment_plans_on_connection(",
        false,
    );
    for (marker, teacher) in [
        (
            "let assigned_group_ids = if let Some(actor) = access.assigned_actor_id",
            "actor",
        ),
        (
            "let instructor_group_ids = match query.instructor_id",
            "instructor",
        ),
    ] {
        let resolution = extract_source_block(&list, marker, false);
        let flow = normalize_rust_expression(
            &resolution,
            &lexical_mask(&resolution, false),
            0,
            resolution.len(),
        );
        assert!(
            flow.contains(&format!("school_academic_delivery::services::current::assigned_group_ids_on_connection(connection,year,query.academic_term_id,{teacher},).await?.learning_group_ids")),
            "assessment {teacher} scope must resolve exact-context group IDs through Delivery"
        );
    }
    let queries = extract_method_invocations(&list, &lexical_mask(&list, false), "query_as");
    assert_eq!(
        queries.len(),
        1,
        "inspect the executed assessment list query"
    );
    let sql = queries[0]
        .arguments
        .get(1)
        .expect("assessment list query requires its SQL argument");
    let (before_limit, _) = sql
        .split_once("LIMIT 500")
        .expect("assessment list must retain its bounded SQL result");

    assert!(
        before_limit.contains("AND ($3::uuid IS NULL OR EXISTS (")
            && before_limit.contains("AND learning_group.id = ANY($8::uuid[])")
            && before_limit.contains("AND learning_group.id = ANY($9::uuid[])")
            && list.contains(".bind(&instructor_group_ids)\n        .bind(&assigned_group_ids)"),
        "assessment instructor and assigned scopes must bind Delivery IDs into SQL before pagination"
    );
    assert!(
        !service.contains("primary_instructor_id")
            && !service.contains("classroom_course_instructors")
            && !list.contains("learning_group_teachers")
            && !list.contains("academic_delivery_versions"),
        "assessment filtering must not restore legacy identity or own Delivery membership selection"
    );
}

#[test]
fn academic_assessment_save_is_statusless_and_optimistically_versioned() {
    let migration_path = manifest_dir()
        .join("migrations")
        .join("056_assessment_phase_gradebook_foundation.sql");
    let migration = read_source(&migration_path);
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
    ));

    assert!(
        migration.contains("DROP COLUMN status")
            && migration.contains("DROP COLUMN submitted_at")
            && migration.contains("DROP COLUMN locked_at"),
        "{} must remove the retired submit and lock workflow columns",
        repo_relative(&migration_path)
    );
    assert!(
        service.contains("SET assessment_coordinator_id = $2,")
            && service.contains("row_version = row_version + 1")
            && service.contains("WHERE id = $1 AND row_version = $3"),
        "assessment auto-save must remain coordinator-aware and optimistically versioned"
    );
    assert!(
        !service.contains("submitted_at")
            && !service.contains("submitted_by")
            && !service.contains("locked_at")
            && !service.contains("SET status ="),
        "assessment auto-save must not revive submit, lock, or saved-status compatibility"
    );
}

#[test]
fn academic_assessment_list_prioritizes_current_coordinator_then_has_stable_offering_order() {
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
    ));

    assert!(
        service.contains("WHEN plan.assessment_coordinator_id = $7 THEN 0")
            && service.contains("offering.code_snapshot,")
            && service.contains("offering.id\n        LIMIT 500"),
        "assessment list must prioritize the current coordinator before its deterministic canonical offering order"
    );
    assert!(
        !service.contains("sort_actor_id") && !service.contains("classroom_room_number"),
        "assessment ordering must not infer legacy classroom context"
    );
}

#[test]
fn production_targets_use_the_workspace_migration_runner() {
    let bin_files = list_files(manifest_dir().join("src/bin"), |path| {
        path.extension().and_then(|extension| extension.to_str()) == Some("rs")
    });
    let direct_migrate_pattern =
        Regex::new(r#"sqlx::migrate!\s*\(\s*"\./migrations"\s*\)\s*\.run\s*\("#)
            .expect("valid regex");
    let mut violations = Vec::new();

    for file in &bin_files {
        let source = strip_comments(&read_source(file));
        let lines = source.lines().collect::<Vec<_>>();
        for (index, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("#[path =")
                && lines[..index]
                    .iter()
                    .rev()
                    .find(|candidate| !candidate.trim().is_empty())
                    .is_none_or(|previous| previous.trim() != "#[cfg(test)]")
            {
                violations.push(format!("{}: {}", relative(file), line.trim()));
            }
        }
        if direct_migrate_pattern.is_match(&source) {
            violations.push(format!("{}: direct sqlx migrator", relative(file)));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
    for (binary, entrypoint) in [
        (
            "migrate_tenant_schema.rs",
            "school_migrations::run_tenant_migrations_detailed(&pool)",
        ),
        (
            "seed_sandbox.rs",
            "school_migrations::run_fresh_tenant_migrations(&pool)",
        ),
    ] {
        let source = read_source(manifest_dir().join("src/bin").join(binary));
        let production_main = extract_source_block(&source, "fn main(", false);
        assert!(production_main.contains(entrypoint));
        assert!(!production_main.contains("school_migrations::run_tenant_migrations(&pool)"));
        assert!(!source.contains("pub mod migration"));
        assert!(!source.contains("permission_sync"));
    }
}

#[test]
fn lookup_models_expose_reference_data_only() {
    let lookup_models = strip_comments(&read_source(
        manifest_dir().join("crates/school-administration/src/lookup/models.rs"),
    ));
    let forbidden_lookup_fields =
        Regex::new(r"\b(?:username|national_id|phone|email|address|line_id)\s*:")
            .expect("valid regex");

    assert!(
        !forbidden_lookup_fields.is_match(&lookup_models),
        "lookup DTOs must stay minimal reference data; move sensitive or account fields behind workflow-specific endpoints"
    );
}

#[test]
fn staff_profile_handler_uses_scoped_access_policy_and_pii_flag() {
    let staff_handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff-http/src/http/handlers/staff.rs"),
    ));

    assert!(staff_handler.contains("staff_access_policy::can_read_staff_profile"));
    assert!(staff_handler.contains("staff_access_policy::can_read_staff_pii"));
    assert!(staff_handler.contains("get_staff_profile(&pool, staff_id, include_pii)"));
    assert!(!staff_handler.contains("actor.require_permission(codes::STAFF_READ_ALL)?;"));
}

#[test]
fn staff_list_uses_resource_aware_access_scope() {
    let staff_handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff-http/src/http/handlers/staff.rs"),
    ));
    let staff_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/staff_service.rs"),
    ));

    assert!(staff_handler.contains("staff_access_policy::resolve_staff_profile_list_access"));
    assert!(staff_handler.contains("staff_service::list_staff(&pool, filter, access)"));
    assert!(!staff_handler.contains("actor.require_any_permission(&["));
    assert!(staff_handler.contains("staff_list_access"));
    assert!(staff_service.contains("StaffListAccess"));
    assert!(staff_service.contains("push_staff_access_filter"));
    let directory_query = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/staff_directory_query.rs"),
    ));
    let overview = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/personnel_overview_service.rs"),
    ));
    assert!(directory_query.contains("fn push_staff_access_filter"));
    assert!(overview.contains("push_staff_access_filter"));
}

#[test]
fn staff_dashboard_endpoint_is_staff_scoped_and_aggregate_only() {
    let routes = strip_comments(&application_route_source());
    let staff_handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff-http/src/http/handlers/staff.rs"),
    ));
    let dashboard_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/dashboard_service.rs"),
    ));

    assert!(routes.contains("\"/api/staff/dashboard\""));
    assert!(routes.contains("get(school_staff_http::http::handlers::staff::get_staff_dashboard)"));
    assert!(
        routes.find("\"/api/staff/dashboard\"") < routes.find("\"/api/staff/{id}\""),
        "dashboard route must be registered before /api/staff/{{id}}"
    );

    assert!(staff_handler.contains("dashboard_service::ensure_active_staff_user"));
    assert!(staff_handler.contains("Query(query): Query<StaffDashboardQuery>"));
    assert!(staff_handler
        .contains("dashboard_service::get_staff_dashboard(&pool, query.academic_year_id)"));
    assert!(staff_handler.contains("ApiResponse::ok(data)"));
    assert!(!staff_handler.contains("actor.require_permission(codes::STAFF_READ_ALL)"));

    assert!(dashboard_service.contains("COUNT(*)"));
    assert!(dashboard_service.contains("user_type = 'staff'"));
    assert!(dashboard_service.contains("user_type = 'student'"));
    assert!(dashboard_service.contains("FROM homerooms"));
    assert!(dashboard_service.contains("academic_year_id = $1"));
    assert!(!dashboard_service.contains("class_rooms"));

    for forbidden in [
        "national_id",
        "phone",
        "email",
        "first_name",
        "last_name",
        "staff_service::list_staff",
        "student_service::list_students",
    ] {
        assert!(
            !dashboard_service.contains(forbidden),
            "staff dashboard aggregate service must not expose or select `{forbidden}`"
        );
    }
}

#[test]
fn daily_teaching_overview_endpoint_is_read_only_and_pii_safe() {
    let routes = strip_comments(&academic_transport_routes_source());
    let handler = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable-http/src/handlers/timetable_blocks.rs"),
    ));
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-timetable/src/services/daily_teaching.rs"),
    ));
    let registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let daily_handler =
        extract_braced_block(&handler, "pub async fn daily_teaching_overview", false);

    assert!(routes.contains("\"/timetable/daily-teaching\""));
    assert!(routes.contains("get(handlers::timetable_blocks::daily_teaching_overview)"));

    assert!(daily_handler
        .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
    assert!(daily_handler.contains("ACADEMIC_TIMETABLE_TODAY_READ_SCHOOL"));
    assert!(!daily_handler.contains("TimetableAction::Manage"));
    assert!(daily_handler.contains("daily_teaching_service::get_daily_teaching_overview"));
    assert!(daily_handler.contains("ApiResponse::ok(overview)"));

    assert!(service.contains("#[serde(rename_all = \"camelCase\")]"));
    assert!(service.contains("DailyTeachingOverview"));
    assert!(service.contains("academic_timetable_block_group_instructors"));
    assert!(service.contains("timetable_service::get_for_term_on_connection"));
    assert!(!service.contains("FROM academic_terms"));
    assert!(service.contains("bell_schedule_periods"));
    assert!(service.contains("course_offering_details"));
    assert!(service.contains("activity_offering_details"));
    assert!(service.contains("subject_versions"));
    assert!(service.contains("activity_versions"));
    assert!(registry.contains("academic_timetable.read.school"));

    for legacy in ["academic_semesters", "classroom_courses", "activity_slots"] {
        assert!(
            !service.contains(legacy),
            "daily teaching service must not use legacy `{legacy}` identity"
        );
    }

    for forbidden in [
        "national_id",
        "phone",
        "email",
        "username",
        "address",
        "student_",
    ] {
        assert!(
            !service.contains(forbidden),
            "daily teaching service must not expose or select `{forbidden}`"
        );
    }
}

#[test]
fn academic_core_handlers_are_thin_authorized_and_signal_only_after_mutation() {
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core-http/src/core/handlers.rs"),
    ));
    let context_service = strip_comments(&read_source(
        workspace_crate_dir("school-academic-core").join("src/services/context.rs"),
    ));

    assert!(handlers
        .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
    assert!(!handlers.contains("sqlx::query"));
    assert!(!handlers.contains(".fetch_"));
    assert!(!handlers.contains(".execute("));
    assert!(!handlers.contains(".begin("));

    let context_handler =
        extract_braced_block(&handlers, "pub async fn list_context_options", false);
    assert!(context_handler.contains("ACADEMIC_CONTEXT_READ_SCHOOL"));
    assert!(context_handler.contains("context::list_options(&pool).await?"));
    assert!(!context_handler.contains("signal_core_changed"));
    for forbidden in ["UPDATE ", "INSERT ", "DELETE "] {
        assert!(
            !context_service.contains(forbidden),
            "context options must remain read-only: {forbidden}"
        );
    }

    for (handler_name, permission) in [
        ("create_year", "ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("update_year", "ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("create_term", "ACADEMIC_TERM_MANAGE_SCHOOL"),
        ("update_term", "ACADEMIC_TERM_MANAGE_SCHOOL"),
        ("delete_term", "ACADEMIC_TERM_MANAGE_SCHOOL"),
        ("create_bell_schedule", "ACADEMIC_TERM_MANAGE_SCHOOL"),
        ("update_bell_schedule", "ACADEMIC_TERM_MANAGE_SCHOOL"),
        (
            "replace_bell_schedule_periods",
            "ACADEMIC_TERM_MANAGE_SCHOOL",
        ),
        ("replace_grade_progressions", "ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("create_homeroom", "HOMEROOM_MANAGE_SCHOOL"),
        ("update_homeroom", "HOMEROOM_MANAGE_SCHOOL"),
        ("replace_homeroom_advisors", "HOMEROOM_MANAGE_SCHOOL"),
        ("create_student_year", "STUDENT_ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("update_student_year", "STUDENT_ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("create_placement", "STUDENT_ACADEMIC_YEAR_MANAGE_SCHOOL"),
        ("transfer_placement", "STUDENT_ACADEMIC_YEAR_MANAGE_SCHOOL"),
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(handler
            .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
        assert!(
            handler.contains(&format!("actor.require_permission(codes::{permission})?")),
            "{handler_name} must require {permission}"
        );
        assert!(
            handler.contains("signal_core_changed"),
            "{handler_name} must emit a bounded invalidation after success"
        );
    }
}

#[test]
fn academic_core_curriculum_handlers_enforce_resource_policy_contract() {
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core-http/src/core/handlers.rs"),
    ));
    let cases = [
        ("get_curriculum", "CurriculumAction::Read"),
        ("update_curriculum", "CurriculumAction::Manage"),
        ("list_curriculum_levels", "CurriculumAction::Read"),
        ("create_curriculum_level", "CurriculumAction::Manage"),
        ("get_curriculum_level", "CurriculumAction::Read"),
        ("update_curriculum_level", "CurriculumAction::Manage"),
        ("publish_curriculum", "CurriculumAction::Manage"),
        (
            "get_curriculum_structure_workspace",
            "CurriculumAction::Read",
        ),
        ("replace_curriculum_term_slots", "CurriculumAction::Manage"),
        ("replace_study_program_order", "CurriculumAction::Manage"),
        (
            "replace_curriculum_credit_criteria",
            "CurriculumAction::Manage",
        ),
        ("list_study_programs", "CurriculumAction::Read"),
        ("create_study_program", "CurriculumAction::Manage"),
        ("copy_study_program", "CurriculumAction::Manage"),
        ("get_study_program", "CurriculumAction::Read"),
        ("update_study_program", "CurriculumAction::Manage"),
        ("replace_curriculum_structure", "CurriculumAction::Manage"),
    ];

    for (handler_name, action) in cases {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}("), false);
        assert!(handler
            .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
        assert!(
            (handler.contains("require_academic_curriculum_access")
                || handler.contains("require_academic_curriculum_list_access"))
                && handler.contains(action),
            "{handler_name} must use the curriculum resource policy with {action}"
        );
    }

    let list_handler = extract_braced_block(&handlers, "pub async fn list_curricula(", false);
    let create_handler = extract_braced_block(&handlers, "pub async fn create_curriculum(", false);
    assert!(list_handler.contains("require_academic_curriculum_list_access"));
    assert!(list_handler.contains("CurriculumAction::Read"));
    assert!(create_handler.contains("require_academic_curriculum_list_access"));
    assert!(create_handler.contains("CurriculumAction::Manage"));
    assert!(!create_handler.contains("owner_allowed"));

    for (handler_name, action) in [
        ("get_curriculum_overview", "CurriculumAction::Read"),
        ("get_curriculum_create_options", "CurriculumAction::Manage"),
        (
            "get_curriculum_management_options",
            "CurriculumAction::Manage",
        ),
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}("), false);
        assert!(handler
            .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
        assert!(handler.contains("require_academic_curriculum_list_access"));
        assert!(
            handler.contains(action),
            "{handler_name} must require {action}"
        );
    }
    let management_handler = extract_braced_block(
        &handlers,
        "pub async fn get_curriculum_management_options(",
        false,
    );
    assert!(management_handler.contains("require_academic_curriculum_list_access"));
}

#[test]
fn academic_core_catalog_handlers_enforce_resource_policy_contract() {
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core-http/src/core/handlers.rs"),
    ));
    let cases = [
        ("get_catalog_subject", "CatalogAction::Read"),
        ("update_catalog_subject", "CatalogAction::Manage"),
        ("list_subject_versions", "CatalogAction::Read"),
        ("create_subject_version", "CatalogAction::Manage"),
        ("get_subject_version", "CatalogAction::Read"),
        ("update_subject_version", "CatalogAction::Manage"),
        ("publish_subject_version", "CatalogAction::Manage"),
        ("get_catalog_activity", "CatalogAction::Read"),
        ("update_catalog_activity", "CatalogAction::Manage"),
        ("list_activity_versions", "CatalogAction::Read"),
        ("create_activity_version", "CatalogAction::Manage"),
        ("get_activity_version", "CatalogAction::Read"),
        ("update_activity_version", "CatalogAction::Manage"),
        ("publish_activity_version", "CatalogAction::Manage"),
    ];

    for (handler_name, action) in cases {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}("), false);
        assert!(handler
            .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
        assert!(
            handler.contains("require_academic_catalog_access") && handler.contains(action),
            "{handler_name} must use the catalog resource policy with {action}"
        );
    }

    let list_subjects =
        extract_braced_block(&handlers, "pub async fn list_catalog_subjects", false);
    let create_activity =
        extract_braced_block(&handlers, "pub async fn create_catalog_activity", false);
    assert!(list_subjects.contains("require_academic_catalog_list_access"));
    assert!(list_subjects.contains("CatalogAction::Read"));
    assert!(create_activity.contains("require_academic_catalog_list_access"));
    assert!(create_activity.contains("CatalogAction::Manage"));
    assert!(create_activity.contains("owner_allowed"));
}

#[test]
fn academic_exam_schedule_routes_are_registered_and_authorized() {
    fn handler_body<'a>(source: &'a str, handler_name: &str) -> &'a str {
        let marker = format!("pub async fn {handler_name}");
        let start = source
            .find(&marker)
            .unwrap_or_else(|| panic!("missing handler {handler_name}"));
        let after_start = &source[start..];
        let end = after_start[marker.len()..]
            .find("pub async fn ")
            .map(|offset| marker.len() + offset)
            .unwrap_or(after_start.len());

        &after_start[..end]
    }

    fn app_route_snippet<'a>(source: &'a str, route: &str) -> &'a str {
        let start = source
            .find(route)
            .unwrap_or_else(|| panic!("missing app route {route}"));
        source[start..]
            .split("\n        .route(")
            .next()
            .unwrap_or_else(|| panic!("missing app route snippet {route}"))
    }

    fn assert_handler_permission(source: &str, handler_name: &str, permission: &str) {
        let body = handler_body(source, handler_name);
        let expected_check = format!("actor.require_permission(codes::{permission})");
        assert!(
            body.contains(&expected_check),
            "{handler_name} must require {permission}"
        );

        for other_permission in [
            "ACADEMIC_EXAM_SCHEDULE_READ_SCHOOL",
            "ACADEMIC_EXAM_SCHEDULE_MANAGE_SCHOOL",
            "ACADEMIC_EXAM_SCHEDULE_PUBLISH_SCHOOL",
        ] {
            if other_permission != permission {
                assert!(
                    !body.contains(other_permission),
                    "{handler_name} must not require {other_permission}"
                );
            }
        }
    }

    let academic_handler_root = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-assessment-http/src/handlers.rs"),
    ));
    let academic_routes = strip_comments(&academic_transport_routes_source());
    let app_routes = strip_comments(&application_route_source());
    let parent_handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-students-http/src/handlers/parents.rs"),
    ));
    let parent_services = strip_comments(&read_source(
        manifest_dir().join("crates/school-students/src/parents/services.rs"),
    ));
    let exam_service = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-assessment/src/exam_schedule/services/current_views.rs"),
    ));
    let exam_handler_path =
        manifest_dir().join("crates/school-academic-assessment-http/src/handlers/exam_schedule.rs");

    assert!(
        academic_handler_root.contains("pub mod exam_schedule;"),
        "academic handlers root must export the exam_schedule handler module"
    );
    assert!(
        exam_handler_path.exists(),
        "academic exam schedule handlers must live in crates/school-academic-assessment-http/src/handlers/exam_schedule.rs"
    );

    let exam_handler = strip_comments(&read_source(exam_handler_path));

    for route in [
        "\"/exam-schedules\"",
        "\"/exam-schedules/{round_id}\"",
        "\"/exam-schedules/{round_id}/days\"",
        "\"/exam-schedules/days/{exam_day_id}\"",
        "\"/exam-schedules/days/{exam_day_id}/room-assignments\"",
        "\"/exam-schedules/room-assignments/{assignment_id}/seats\"",
        "\"/exam-schedules/sessions\"",
        "\"/exam-schedules/sessions/{session_id}\"",
        "\"/exam-schedules/{round_id}/invigilators\"",
        "\"/exam-schedules/{round_id}/invigilator-staff-options\"",
        "\"/exam-schedules/room-assignments/{assignment_id}/invigilators\"",
    ] {
        assert!(
            academic_routes.contains(route),
            "missing academic route {route}"
        );
    }

    for handler_ref in [
        "get(handlers::exam_schedule::list_rounds)",
        "post(handlers::exam_schedule::create_round)",
        "get(handlers::exam_schedule::get_workspace)",
        ".patch(handlers::exam_schedule::update_round)",
        "post(handlers::exam_schedule::upsert_day)",
        "patch(handlers::exam_schedule::update_day)",
        "delete(handlers::exam_schedule::delete_day)",
        "get(handlers::exam_schedule::list_day_room_assignments)",
        "post(handlers::exam_schedule::upsert_day_room_assignment)",
        "post(handlers::exam_schedule::generate_seats)",
        "post(handlers::exam_schedule::place_session)",
        "delete(handlers::exam_schedule::delete_session)",
        "get(handlers::exam_schedule::get_invigilator_workspace)",
        "get(handlers::exam_schedule::get_invigilator_staff_options)",
        "put(handlers::exam_schedule::update_assignment_invigilators)",
    ] {
        assert!(
            academic_routes.contains(handler_ref),
            "missing academic handler registration {handler_ref}"
        );
    }

    for retired_registration in [
        "\"/exam-schedules/{round_id}/import-items\"",
        "\"/exam-schedules/{round_id}/clear-mismatched-items\"",
        "handlers::exam_schedule::import_items",
        "handlers::exam_schedule::clear_mismatched_items",
        "\"/exam-schedules/{round_id}/source-preview\"",
        "\"/exam-schedules/{round_id}/source-sync\"",
        "\"/exam-schedules/{round_id}/publish\"",
        "handlers::exam_schedule::preview_sources",
        "handlers::exam_schedule::sync_sources",
        "handlers::exam_schedule::publish_round",
    ] {
        assert!(
            !academic_routes.contains(retired_registration),
            "retired exam source compatibility must stay absent: {retired_registration}"
        );
    }

    let self_route = app_route_snippet(&app_routes, "\"/api/me/exam-schedules\"");
    assert!(self_route.contains("exam_schedule::list_my_exam_schedule"));

    let staff_route = app_route_snippet(&app_routes, "\"/api/staff/exam-schedules\"");
    assert!(staff_route.contains("exam_schedule::list_staff_exam_schedule"));

    let parent_route = app_route_snippet(
        &app_routes,
        "\"/api/parent/students/{student_id}/exam-schedules\"",
    );
    assert!(
        parent_route.contains("school_students_http::handlers::parents::get_child_exam_schedule")
    );
    assert_eq!(
        app_routes
            .matches("from_fn_with_state(runtime, session_middleware)")
            .count(),
        1
    );

    for read_handler in [
        "list_rounds",
        "get_workspace",
        "list_day_room_assignments",
        "get_invigilator_workspace",
    ] {
        assert_handler_permission(
            &exam_handler,
            read_handler,
            "ACADEMIC_EXAM_SCHEDULE_READ_SCHOOL",
        );
    }

    for manage_handler in [
        "create_round",
        "update_round",
        "upsert_day",
        "delete_day",
        "upsert_day_room_assignment",
        "generate_seats",
        "place_session",
        "delete_session",
        "get_invigilator_staff_options",
        "update_assignment_invigilators",
    ] {
        assert_handler_permission(
            &exam_handler,
            manage_handler,
            "ACADEMIC_EXAM_SCHEDULE_MANAGE_SCHOOL",
        );
    }

    let self_handler = handler_body(&exam_handler, "list_my_exam_schedule");
    assert!(self_handler.contains("exam_schedule_service::list_my_exam_schedule("));
    assert!(
        !self_handler.contains("ACADEMIC_EXAM_SCHEDULE_"),
        "self exam schedule route must not require academic permissions"
    );

    let staff_handler = handler_body(&exam_handler, "list_staff_exam_schedule");
    assert!(staff_handler.contains("exam_schedule_service::list_staff_exam_schedule("));
    assert!(
        !staff_handler.contains("ACADEMIC_EXAM_SCHEDULE_"),
        "staff exam schedule route must not require academic permissions"
    );
    assert!(exam_service.contains("ensure_active_staff_user_for_exam_schedule"));
    assert!(exam_service.contains("pub async fn list_staff_exam_schedule_on_connection("));

    assert!(parent_handlers.contains("pub async fn get_child_exam_schedule"));
    assert!(parent_services.contains("pub async fn get_child_exam_schedule"));
    assert!(parent_services.contains("list_child_exam_schedule"));
}

#[test]
fn academic_curriculum_access_uses_school_permission_policy() {
    let curriculum_policy = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-core/src/policies/academic_curriculum_access_policy.rs"),
    ));

    assert!(curriculum_policy.contains("ACADEMIC_CURRICULUM_READ_SCHOOL"));
    assert!(curriculum_policy.contains("ACADEMIC_CURRICULUM_MANAGE_SCHOOL"));
    assert!(curriculum_policy.contains("AcademicResourceAccess::School"));
    assert!(!curriculum_policy.contains("resolve_academic_resource_list_filter"));
    assert!(!curriculum_policy.contains("academic_resource_access_for"));
    assert!(!curriculum_policy.contains("WITH RECURSIVE"));
    assert!(!curriculum_policy.contains("JOIN organization_tree parent_tree"));
}

#[test]
fn academic_curriculum_permission_decisions_live_in_policy_layer() {
    let policies_root =
        read_source(workspace_crate_dir("school-academic-core").join("src/policies.rs"));
    let catalog_policy = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-core/src/policies/academic_catalog_access_policy.rs"),
    ));
    let curriculum_policy = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-core/src/policies/academic_curriculum_access_policy.rs"),
    ));
    let core_handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core-http/src/core/handlers.rs"),
    ));
    let catalog_service = strip_comments(&read_source(
        workspace_crate_dir("school-academic-core").join("src/services/catalog.rs"),
    ));

    assert!(policies_root.contains("pub mod academic_catalog_access_policy;"));
    assert!(policies_root.contains("pub mod academic_curriculum_access_policy;"));
    assert!(catalog_policy.contains("academic_catalog_list_access"));
    assert!(catalog_policy.contains("academic_catalog_access"));
    assert!(curriculum_policy.contains("academic_curriculum_list_access"));
    assert!(curriculum_policy.contains("academic_curriculum_access"));
    assert!(
        core_handler.contains("academic_catalog_access_policy::require_academic_catalog_access")
    );
    assert!(core_handler
        .contains("academic_curriculum_access_policy::require_academic_curriculum_access"));
    assert!(!catalog_service.contains("actor.has_permission("));
    assert!(!catalog_service.contains("ResourceAccessPermissions"));
}

#[test]
fn academic_core_resource_policies_preserve_independent_scopes() {
    let policies_root =
        read_source(workspace_crate_dir("school-academic-core").join("src/policies.rs"))
            + &read_source(workspace_crate_dir("school-academic-delivery").join("src/policies.rs"));
    let shared_policy = strip_comments(&read_source(
        workspace_crate_dir("school-authorization").join("src/academic_resource.rs"),
    ));
    let exact_unit_policy = strip_comments(&read_source(
        workspace_crate_dir("school-authorization").join("src/organization_scope.rs"),
    ));
    let catalog_policy = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-core/src/policies/academic_catalog_access_policy.rs"),
    ));
    let curriculum_policy = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-core/src/policies/academic_curriculum_access_policy.rs"),
    ));
    let offering_policy =
        strip_comments(&read_source(manifest_dir().join(
            "crates/school-academic-delivery/src/policies/learning_offering_access_policy.rs",
        )));

    for module in [
        "pub mod academic_catalog_access_policy;",
        "pub mod academic_curriculum_access_policy;",
        "pub mod learning_offering_access_policy;",
    ] {
        assert!(
            policies_root.contains(module),
            "missing policy module: {module}"
        );
    }

    assert!(curriculum_policy.contains("AcademicResourceAccess::School"));
    assert!(!curriculum_policy.contains("organization_scope"));
    for policy in [&catalog_policy, &offering_policy] {
        assert!(policy.contains("resolve_academic_resource_list_filter"));
        assert!(policy.contains("academic_resource_access_for"));
    }

    assert!(shared_policy.contains("accessible_exact_units_for_permission"));
    assert!(shared_policy.contains("accessible_tree_units_for_permission"));
    assert!(exact_unit_policy.contains("p.is_active = true"));
    assert!(offering_policy.contains("current::assigned_offering_ids_on_connection"));
    assert!(!offering_policy.contains("JOIN learning_group_teachers"));
    let current = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/current.rs"),
    ));
    assert!(current.contains("account.status='active' AND account.user_type='staff'"));
    assert!(current.contains("teacher.teacher_id=$3"));
}

#[test]
fn academic_subject_catalog_uses_versioned_stable_identity() {
    let catalog = strip_comments(&read_source(
        workspace_crate_dir("school-academic-core").join("src/services/catalog.rs"),
    ));

    for required in [
        "pub async fn list_subjects",
        "pub async fn create_subject",
        "pub async fn update_subject",
        "pub async fn list_subject_versions",
        "pub async fn create_subject_version",
        "pub async fn publish_subject_version",
        "subject_default_instructors",
    ] {
        assert!(
            catalog.contains(required),
            "canonical subject catalog must contain `{required}`"
        );
    }
    assert!(!catalog.contains("subjects.default_instructor_id"));
}

#[test]
fn academic_subject_default_instructors_live_in_catalog_junction() {
    let catalog = strip_comments(&read_source(
        workspace_crate_dir("school-academic-core").join("src/services/catalog.rs"),
    ));
    let drop_migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("017_drop_subject_default_instructor_id.sql"),
    );

    assert!(catalog.contains("list_subject_default_teachers"));
    assert!(catalog.contains("subject_default_instructors"));
    assert!(!catalog.contains("subjects.default_instructor_id"));

    assert!(drop_migration.contains("DROP TRIGGER IF EXISTS subject_sync_junction ON subjects"));
    assert!(drop_migration.contains("DROP FUNCTION IF EXISTS refresh_subject_default_instructor"));
    assert!(drop_migration.contains("DROP FUNCTION IF EXISTS trg_subject_sync_junction"));
    assert!(drop_migration.contains("DROP FUNCTION IF EXISTS trg_sdi_sync_primary"));
    assert!(drop_migration.contains("INSERT INTO subject_default_instructors"));
    assert!(drop_migration.contains("WHERE default_instructor_id IS NOT NULL"));
    assert!(drop_migration.contains("ON CONFLICT (subject_id, instructor_id)"));
    assert!(drop_migration.contains("DROP COLUMN IF EXISTS default_instructor_id"));
    assert!(drop_migration.contains("CREATE TRIGGER sdi_enforce_single_primary"));
    assert!(drop_migration.contains("trg_sdi_enforce_single_primary"));
}

#[test]
fn student_profile_access_uses_resource_policy_and_separate_pii_scope() {
    let policies_root = read_source(manifest_dir().join("src/integration_tests/policies.rs"));
    let student_handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-students-http/src/handlers.rs"),
    ));
    let student_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-students/src/services.rs"),
    ));
    let backend_registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let frontend_registry = read_source(
        repo_root()
            .join("frontend-school")
            .join("src/lib/permissions/registry.generated.ts"),
    );

    assert!(policies_root.contains("pub mod student_access_policy;"));
    assert_eq!(
        student_handler
            .matches("student_access_policy::authorize_student_profile_read")
            .count(),
        2
    );
    assert!(!student_handler.contains("student_access_policy::can_read_student_pii"));
    let policy = read_source(manifest_dir().join("crates/school-students/src/access_policy.rs"));
    assert!(policy.contains("STUDENT_PII_ACCESS"));
    assert!(policy.contains("resource_access_policy::require_resource_access"));
    assert!(student_handler.contains("student_access_policy::resolve_student_list_access"));
    assert!(!student_handler.contains("actor.require_permission(codes::STUDENT_READ"));
    assert!(student_handler.contains("student_list_access"));
    assert!(student_service.contains("StudentListAccess"));
    assert!(student_service.contains("include_pii: bool"));
    assert!(student_service.contains("hide_student_pii_fields"));

    for source in [&backend_registry, &frontend_registry] {
        assert!(source.contains("student.read.school"));
        assert!(source.contains("student.read.assigned"));
        assert!(source.contains("student_pii.read.own"));
        assert!(source.contains("student_pii.read.assigned"));
        assert!(source.contains("student_pii.read.school"));
    }
}

#[test]
fn achievement_access_uses_resource_policy_and_no_plain_stderr_logging() {
    let policies_root = read_source(manifest_dir().join("crates/school-staff/src/achievement.rs"));
    let achievement_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/achievement/services.rs"),
    ));

    assert!(policies_root.contains("pub mod access_policy;"));
    assert!(
        achievement_service.contains("achievement_access_policy::resolve_achievement_list_access")
    );
    assert!(achievement_service.contains("achievement_access_policy::can_create_achievement_for"));
    assert!(achievement_service.contains("achievement_access_policy::can_update_achievement"));
    assert!(achievement_service.contains("achievement_access_policy::can_delete_achievement"));
    assert!(achievement_service.contains("UserResourceListAccess"));
    assert!(!achievement_service.contains("actor.has_permission(codes::ACHIEVEMENT"));
    assert!(!achievement_service.contains("eprintln!"));
}

#[test]
fn activity_offerings_use_the_shared_delivery_resource_policy() {
    let policies_root = read_source(manifest_dir().join("src/integration_tests/policies.rs"));
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    ));
    let offerings = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/offerings.rs"),
    ));

    assert!(policies_root.contains("pub mod learning_offering_access_policy;"));
    assert!(
        handlers.contains("learning_offering_access_policy::require_learning_offering_list_access")
    );
    assert!(handlers.contains("require_learning_offering_access"));
    assert!(offerings.contains("activity_offering_details"));
    assert!(offerings.contains("activity_versions"));
    assert!(!handlers.contains("activity_access_policy"));
    assert!(!offerings.contains("activity_slots"));
}

#[test]
fn activity_delivery_routes_use_offerings_and_learning_groups() {
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery.rs"),
    ));

    assert!(routes.contains("\"/offerings\""));
    assert!(routes.contains("\"/offerings/{id}/groups\""));
    assert!(routes.contains("\"/learning-groups/{id}\""));
    assert!(routes.contains("\"/learning-groups/{id}/roster\""));
    assert!(!routes.contains("activity-slots"));
    assert!(!routes.contains("/activities"));
}

#[test]
fn activity_delivery_requests_use_strict_typed_snapshots() {
    let models = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/models.rs"),
    ));

    for required in [
        "pub struct CreateActivityOfferingRequest",
        "pub struct ActivityAttendanceRequirement",
        "pub struct ActivityPassCriteria",
        "pub struct ActivityOfferingSnapshot",
        "ActivityRegistrationType",
        "ActivitySchedulingMode",
    ] {
        assert!(models.contains(required));
    }
    assert!(models.contains("deny_unknown_fields"));
    assert!(!models.contains("activity_slot_id"));
}

#[test]
fn organization_delegation_handlers_use_policy_layer_for_authorization() {
    let policies_root = read_source(manifest_dir().join("crates/school-staff/src/lib.rs"));
    let organization_policy = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/organization_access_policy.rs"),
    ));
    let delegation_handler = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-staff-http/src/http/handlers/organization_delegations.rs"),
    ));

    assert!(policies_root.contains("pub mod organization_access_policy;"));
    assert!(organization_policy.contains("ORGANIZATION_WORK_APPROVE_ORGANIZATION_UNIT"));
    assert!(organization_policy.contains("is_organization_unit_leader"));
    assert!(organization_policy.contains("can_revoke_organization_delegation"));
    assert!(
        delegation_handler.contains("organization_access_policy::can_approve_organization_work")
    );
    assert!(delegation_handler
        .contains("organization_access_policy::can_revoke_organization_delegation"));
    assert!(!delegation_handler.contains("actor.has_permission("));
}

#[test]
fn organization_delegation_authorizing_positions_are_explicit() {
    let delegation_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/organization_delegation_service.rs"),
    ));
    let single = extract_braced_block(
        &delegation_service,
        "pub async fn is_organization_unit_leader_on_connection",
        false,
    );
    assert!(
        single.contains("organization_unit_leader_ids_on_connection("),
        "single and batch leadership checks must share the authoritative provider"
    );
    let provider = extract_source_block(
        &delegation_service,
        "pub async fn organization_unit_leader_ids_on_connection",
        false,
    );
    let predicate =
        Regex::new(r"(?:\b[a-zA-Z_][a-zA-Z_0-9]*\.)?position_code\s+IN\s*\(([^)]*)\)").unwrap();
    let lists = predicate.captures_iter(&provider).collect::<Vec<_>>();
    assert_eq!(
        lists.len(),
        1,
        "the authoritative provider must contain one explicit leadership allowlist"
    );
    let positions = lists[0][1]
        .split(',')
        .map(|value| value.trim().trim_matches('\''))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        positions,
        BTreeSet::from(["director", "deputy_director", "head", "deputy_head"])
    );
    assert!(!provider.contains("'coordinator'"));
    assert!(!provider.contains("'member'"));
}

#[test]
fn organization_delegatable_permissions_are_unique_across_position_grants() {
    let delegation_service = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/services/organization_delegation_service.rs"),
    ));

    assert!(
        delegation_service.contains("GROUP BY p.id")
            || delegation_service.contains("DISTINCT ON (p.id)")
            || delegation_service.contains("SELECT DISTINCT p.id"),
        "delegatable permissions must collapse position-scoped organization grants to one row per permission"
    );
}

#[test]
fn staff_access_policy_uses_resource_access_foundation() {
    let policies_root = read_source(manifest_dir().join("crates/school-authorization/src/lib.rs"));
    let staff_policy = strip_comments(&read_source(
        manifest_dir().join("crates/school-staff/src/staff_access_policy.rs"),
    ));
    let resource_policy = strip_comments(&read_source(
        manifest_dir().join("crates/school-authorization/src/resource_access_policy.rs"),
    ));

    assert!(policies_root.contains("pub mod resource_access_policy;"));
    assert!(staff_policy.contains("resource_access_policy::ResourceAccessPermissions"));
    assert!(staff_policy.contains("resource_access_policy::require_user_resource_access"));
    assert!(staff_policy.contains("resource_access_policy::can_access_direct_resource"));
    assert!(!staff_policy.contains("WITH RECURSIVE"));
    assert!(!staff_policy.contains("FROM organization_members"));

    for required_type in [
        "pub enum ResourceAccessScope",
        "pub struct ResourceAccessPermissions",
        "pub struct ResourceAccessTarget",
        "pub async fn require_user_resource_access",
        "pub fn can_access_direct_resource",
    ] {
        assert!(
            resource_policy.contains(required_type),
            "resource access foundation must define `{required_type}`"
        );
    }
}

#[test]
fn foundation_handlers_delegate_database_work_to_services() {
    let direct_database_patterns = [
        "sqlx::query",
        "sqlx::query_as",
        "sqlx::query_scalar",
        ".fetch_one(",
        ".fetch_all(",
        ".fetch_optional(",
        ".execute(",
        ".begin(",
    ];
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let file_name = relative(&file);
        if file_name == "src/system/handlers/migration.rs" {
            continue;
        }

        let source = fs::read_to_string(&file)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", file.display()));
        let source = strip_comments(&source);

        if direct_database_patterns
            .iter()
            .any(|pattern| source.contains(pattern))
        {
            violations.push(format!(
                "{}: move database work into services",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn foundation_handlers_do_not_own_database_row_or_pool_types() {
    let database_type_patterns = ["sqlx::FromRow", "use sqlx::PgPool", "&sqlx::PgPool"];
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let file_name = relative(&file);
        if file_name == "src/system/handlers/migration.rs" {
            continue;
        }

        let source = strip_comments(&read_source(&file));

        for pattern in database_type_patterns {
            if source.contains(pattern) {
                violations.push(format!(
                    "{}: move database row/pool types into models or services ({pattern})",
                    relative(&file)
                ));
            }
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn module_handlers_use_central_api_response_envelope() {
    let legacy_envelope_patterns = [
        "Json(json!({ \"success\"",
        "Json(serde_json::json!({ \"success\"",
        "JsonResponse(serde_json::json!({ \"success\"",
        "json!({ \"success\"",
        "serde_json::json!({ \"success\"",
        "ApiResponse::ok(serde_json::json!",
        "ApiResponse::ok(json!",
        "ApiResponse::with_message(serde_json::json!",
        "ApiResponse::with_message(json!",
        "struct ApiResponse",
        "ApiResponse::success(",
    ];
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let source = strip_comments(&read_source(&file));

        for pattern in legacy_envelope_patterns {
            if source.contains(pattern) {
                violations.push(format!(
                    "{}: use school_http::ApiResponse instead of local/ad-hoc envelopes ({pattern})",
                    relative(&file)
                ));
            }
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn module_json_handlers_do_not_return_no_content_for_empty_mutations() {
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let source = strip_comments(&read_source(&file));
        if source.contains("StatusCode::NO_CONTENT") {
            violations.push(format!(
                "{}: JSON mutations should return ApiResponse::empty() instead of 204 No Content",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn module_service_logic_has_focused_unit_tests() {
    let mut violations = Vec::new();

    for file in module_service_files() {
        let source = read_source(&file);
        if relative(&file) == "crates/school-attendance/src/application/finalization.rs" {
            let tests = read_source(
                manifest_dir()
                    .join("src/integration_tests/attendance/services/finalization_tests.rs"),
            );
            assert!(tests.contains("#[tokio::test]"));
            continue;
        }

        if is_reexport_only_service_file(&source) {
            continue;
        }

        let family_tests_path = file
            .parent()
            .expect("service source should have a parent directory")
            .join("tests.rs");
        let has_focused_family_tests =
            family_tests_path.is_file() && read_source(&family_tests_path).contains("#[test]");
        let service_stem = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let focused_sibling_paths = [
            file.with_file_name(format!("{service_stem}_tests.rs")),
            file.with_file_name(format!(
                "{}_tests.rs",
                service_stem.strip_suffix('s').unwrap_or(service_stem)
            )),
        ];
        let block_family_path = file
            .parent()
            .map(|parent| parent.join("timetable_block_service_tests.rs"));
        let has_focused_sibling_tests = focused_sibling_paths.iter().any(|path| {
            path.is_file() && {
                let tests = read_source(path);
                tests.contains("#[test]") || tests.contains("#[tokio::test]")
            }
        });
        let has_timetable_block_family_tests = service_stem.starts_with("timetable_block_")
            && block_family_path
                .is_some_and(|path| path.is_file() && read_source(path).contains("#[tokio::test]"));
        let characterization_tests_path = if file
            .parent()
            .and_then(|parent| parent.file_name())
            .is_some_and(|name| name == "services")
        {
            file.parent()
                .and_then(Path::parent)
                .map(|parent| parent.join("services_tests.rs"))
        } else {
            file.parent()
                .and_then(|parent| {
                    parent.file_name().map(|name| {
                        parent
                            .parent()
                            .map(|root| root.join(format!("{}_tests.rs", name.to_string_lossy())))
                    })
                })
                .flatten()
        };
        let has_characterization_tests = characterization_tests_path.is_some_and(|path| {
            path.is_file() && {
                let tests = read_source(path);
                tests.contains("#[test]") || tests.contains("#[tokio::test]")
            }
        });

        if !source.contains("#[cfg(test)]")
            && !has_focused_family_tests
            && !has_focused_sibling_tests
            && !has_timetable_block_family_tests
            && !has_characterization_tests
        {
            violations.push(format!(
                "{}: service logic files must include focused #[cfg(test)] coverage in-file or in a colocated tests.rs",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

fn mask_export_openapi_cli_block(source: &str) -> String {
    let marker = r#"if command_args.first().map(String::as_str) == Some("export-openapi")"#;
    let lexical = lexical_mask(source, false);
    let Some(start) = source.match_indices(marker).find_map(|(start, _)| {
        (!lexical.comments[start] && !lexical.literals[start]).then_some(start)
    }) else {
        return source.to_owned();
    };
    let opening = lexical.structural[start..]
        .find('{')
        .map(|offset| start + offset)
        .unwrap_or_else(|| panic!("missing opening brace after {marker}"));
    let closing = balanced_delimiter_end(&lexical.structural, opening, b'{', b'}')
        .unwrap_or_else(|| panic!("unterminated {marker} block"));
    let mut masked = source.as_bytes().to_vec();

    for byte in &mut masked[start..=closing] {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }

    String::from_utf8(masked).expect("masked Rust source remains UTF-8")
}

fn mask_operational_cli_output_functions(source: &str) -> String {
    let lexical = lexical_mask(source, false);
    let mut masked = source.as_bytes().to_vec();
    for name in [
        "json",
        "diagnostic",
        "invalid_arguments",
        "legacy_inventory",
        "legacy_manifest",
        "legacy_binding",
    ] {
        let marker = format!("pub fn {name}(");
        for (start, _) in source.match_indices(&marker) {
            if lexical.comments[start] || lexical.literals[start] {
                continue;
            }
            let opening = lexical.structural[start..]
                .find('{')
                .map(|offset| start + offset)
                .expect("CLI protocol function body");
            let closing = balanced_delimiter_end(&lexical.structural, opening, b'{', b'}')
                .expect("balanced CLI protocol function");
            for byte in &mut masked[start..=closing] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
    }
    String::from_utf8(masked).expect("CLI boundary masking preserves UTF-8")
}

fn structured_logging_violations(file_name: &str, source: &str) -> Vec<String> {
    if file_name.starts_with("src/bin/") {
        return Vec::new();
    }

    let source = if file_name.ends_with("/build.rs") {
        Regex::new(r#"(?m)^[ \t]*println\s*!\s*\(\s*"cargo:[^"\r\n]*"\s*\)\s*;[ \t]*$"#)
            .expect("literal Cargo directive pattern should compile")
            .replace_all(source, "")
            .into_owned()
    } else if file_name == "src/main.rs" {
        mask_export_openapi_cli_block(source)
    } else if file_name == "src/operations/cli_output.rs" {
        mask_operational_cli_output_functions(source)
    } else {
        source.to_owned()
    };
    let structural = lexical_mask(&source, false).structural;
    let mut violations = Vec::new();

    for macro_name in ["println", "eprintln"] {
        let invocation = Regex::new(&format!(r"\b{}\s*!\s*\(", regex::escape(macro_name)))
            .expect("plain output macro pattern should compile");
        if invocation.is_match(&structural) {
            violations.push(format!(
                "{file_name}: use tracing macros instead of {macro_name}! in runtime code"
            ));
        }
    }

    violations
}

#[test]
fn backend_runtime_uses_structured_logging_instead_of_plain_stdout_stderr() {
    let mut violations = Vec::new();

    for file in backend_rs_files() {
        let file_name = relative(&file);
        violations.extend(structured_logging_violations(
            &file_name,
            &read_source(&file),
        ));
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn module_services_do_not_return_raw_json_values_for_api_contracts() {
    let raw_json_result_patterns = [
        Regex::new(r"Result\s*<\s*serde_json::Value\s*,\s*AppError\s*>").expect("valid regex"),
        Regex::new(r"Result\s*<\s*Vec\s*<\s*serde_json::Value\s*>\s*,\s*AppError\s*>")
            .expect("valid regex"),
    ];
    let mut violations = Vec::new();

    for file in module_service_files() {
        let source = strip_comments(&read_source(&file));

        for pattern in &raw_json_result_patterns {
            if pattern.is_match(&source) {
                violations.push(format!(
                    "{}: return a typed DTO/outcome instead of raw serde_json::Value",
                    relative(&file)
                ));
            }
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn module_handlers_use_typed_api_dtos_instead_of_raw_json_values() {
    let raw_json_patterns = ["serde_json::Value", "use serde_json::Value"];
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let source = strip_comments(&read_source(&file));

        for pattern in raw_json_patterns {
            if source.contains(pattern) {
                violations.push(format!(
                    "{}: use typed request/response DTOs in handlers instead of {pattern}",
                    relative(&file)
                ));
            }
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn known_shape_jsonb_api_arrays_use_typed_boundaries() {
    let forbidden_fields = [
        (
            "crates/school-admission/src/models/rounds.rs",
            "scoring_subject_ids: serde_json::Value",
        ),
        (
            "crates/school-auth/src/consent/models.rs",
            "data_categories: serde_json::Value",
        ),
        (
            "crates/school-academic-timetable/src/services/timetable_template_service.rs",
            "grade_level_ids: serde_json::Value",
        ),
        (
            "crates/school-academic-timetable/src/services/timetable_template_service.rs",
            "classroom_ids: serde_json::Value",
        ),
        (
            "crates/school-academic-timetable/src/services/timetable_template_service.rs",
            "instructor_ids: serde_json::Value",
        ),
        (
            "src/integration_tests/academic/models.rs",
            "advisors: serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/rounds.rs",
            "selection_settings: Option<serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/rounds.rs",
            "subjects_by_track: Option<serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/rounds.rs",
            "method_by_track: Option<serde_json::Value",
        ),
        (
            "crates/school-admission/src/services/portal_service.rs",
            "selection_settings: Option<serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/applications.rs",
            "parent_status: Option<serde_json::Value",
        ),
    ];
    let legacy_value_helpers = Regex::new(
        r"fn\s+\w*(?:uuid|ids|categories)\w*_json\s*\([^)]*\)\s*->\s*(?:Option\s*<\s*)?serde_json::Value",
    )
    .expect("valid regex");
    let mut violations = Vec::new();

    for (relative_path, pattern) in forbidden_fields {
        let source = strip_comments(&read_source(manifest_dir().join(relative_path)));
        if source.contains(pattern) {
            violations.push(format!(
                "{relative_path}: known-shape JSONB arrays should expose Vec<T> at the API boundary"
            ));
        }
    }

    for file in module_service_files() {
        let source = strip_comments(&read_source(&file));
        if legacy_value_helpers.is_match(&source) {
            violations.push(format!(
                "{}: known-shape JSONB helper should return sqlx::types::Json<Vec<T>>, not serde_json::Value",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn remaining_raw_json_values_are_explicit_dynamic_payloads() {
    let allowed_dynamic_value_patterns = [
        (
            "crates/school-admission/src/models/applications.rs",
            "pub metadata: serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/applications.rs",
            "pub form_data: serde_json::Value",
        ),
        (
            "crates/school-admission/src/models/applications.rs",
            "pub form_data: Option<serde_json::Value>",
        ),
        (
            "crates/school-admission/src/models/rounds.rs",
            "pub report_config: Option<serde_json::Value>",
        ),
        (
            "crates/school-admission/src/services/application_service.rs",
            "pub form_data: Option<serde_json::Value>",
        ),
        (
            "crates/school-admission/src/services/application_service.rs",
            "let form_data: Option<serde_json::Value>",
        ),
        (
            "crates/school-auth/src/models.rs",
            "pub metadata: serde_json::Value",
        ),
        (
            "crates/school-auth/src/consent/models.rs",
            "pub metadata: serde_json::Value",
        ),
        (
            "crates/school-auth/src/consent/services.rs",
            "metadata: serde_json::Value",
        ),
    ];
    let mut violations = Vec::new();

    for file in module_rs_files() {
        let file_name = relative(&file);
        let mut source = strip_comments(&read_source(&file));
        if !source.contains("serde_json::Value") {
            continue;
        }

        for (allowed_file, allowed_pattern) in allowed_dynamic_value_patterns {
            if file_name == allowed_file {
                source = source.replace(allowed_pattern, "");
            }
        }

        if source.contains("serde_json::Value") {
            violations.push(format!(
                "{file_name}: raw serde_json::Value must be typed or explicitly allowlisted as dynamic metadata/form/config/WebSocket payload"
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn migrated_utility_handlers_use_shared_request_context() {
    let direct_context_patterns = [
        "resolve_tenant_pool",
        "resolve_tenant_context",
        "resolve_tenant_context_by_subdomain",
        "load_actor_context",
        "extract_user_id",
        "Uuid::parse_str(&claims.sub",
    ];
    let local_helper_pattern =
        Regex::new(r"\b(?:get_pool|get_db_pool|tenant_pool_by_subdomain|user_id_from_claims)\s*\(")
            .expect("valid regex");
    let mut violations = Vec::new();

    for file in module_handler_files() {
        let file_name = relative(&file);
        if file_name == "src/system/handlers/migration.rs" {
            continue;
        }

        let source = strip_comments(&read_source(&file));

        for pattern in direct_context_patterns {
            if source.contains(pattern) {
                violations.push(format!(
                    "{}: use utils::request_context instead of {pattern}",
                    relative(&file)
                ));
            }
        }

        if local_helper_pattern.is_match(&source) {
            violations.push(format!(
                "{}: use shared request context helpers instead of local pool/user helpers",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

fn permission_literal_calls(source: &str) -> Vec<String> {
    use syn::parse::Parser;
    use syn::visit::{self, Visit};
    fn permission(name: &str) -> bool {
        matches!(
            name,
            "has_permission"
                | "has_any_permission"
                | "has_all_permissions"
                | "require_permission"
                | "require_any_permission"
                | "require_all_permissions"
        )
    }
    struct Literals(bool);
    impl<'ast> Visit<'ast> for Literals {
        fn visit_lit_str(&mut self, _: &'ast syn::LitStr) {
            self.0 = true;
        }
    }
    struct Calls(Vec<String>);
    impl<'ast> Visit<'ast> for Calls {
        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
            if permission(&call.method.to_string()) {
                let mut literals = Literals(false);
                for argument in &call.args {
                    literals.visit_expr(argument);
                }
                if literals.0 {
                    self.0.push(call.method.to_string());
                }
            }
            visit::visit_expr_method_call(self, call);
        }
        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            if let syn::Expr::Path(path) = &*call.func {
                if let Some(name) = path.path.segments.last() {
                    if permission(&name.ident.to_string()) {
                        let mut literals = Literals(false);
                        for argument in &call.args {
                            literals.visit_expr(argument);
                        }
                        if literals.0 {
                            self.0.push(name.ident.to_string());
                        }
                    }
                }
            }
            visit::visit_expr_call(self, call);
        }
        fn visit_macro(&mut self, mac: &'ast syn::Macro) {
            if let Ok(expressions) =
                syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated
                    .parse2(mac.tokens.clone())
            {
                for expression in &expressions {
                    self.visit_expr(expression);
                }
            }
        }
    }
    let syntax = syn::parse_file(source).expect("backend Rust source must parse");
    let mut calls = Calls(Vec::new());
    calls.visit_file(&syntax);
    calls.0
}

#[test]
fn permission_checks_use_registry_constants() {
    let mut violations = Vec::new();
    for file in backend_rs_files() {
        for method in permission_literal_calls(&read_source(&file)) {
            violations.push(format!(
                "{}: {method} contains a raw permission string",
                relative(&file)
            ));
        }
    }
    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn permission_literal_guard_limits_its_scope_to_actual_permission_arguments() {
    let query_label = r#"async fn check(actor: Actor, pool: Pool, unit: &str) {
        if actor.has_permission(unit) { TenantPool::observed_checkout_pool(pool, "budget.policy.read_scope").await; }
    }"#;
    assert!(permission_literal_calls(query_label).is_empty());
    for bad in [
        r#"fn check(actor: Actor) { actor.has_permission("unknown.permission"); }"#,
        r#"fn check(actor: Actor) { actor.has_permission("budget.policy.read_scope"); }"#,
        r#"fn check(actor: Actor) { actor.has_any_permission(&[codes::READ, "unknown.permission"]); }"#,
        r#"fn check(actor: Actor) { assert!(actor.has_permission("unknown.permission")); }"#,
    ] {
        assert!(
            !permission_literal_calls(bad).is_empty(),
            "raw permission argument escaped: {bad}"
        );
    }
}

#[test]
fn permission_registry_wraps_generated_contract() {
    let wrapper = read_source(manifest_dir().join("crates/school-permissions/src/registry.rs"));

    assert!(wrapper.contains("include!(\"registry_generated.rs\")"));
    assert!(!wrapper.contains("pub const STAFF_READ_ALL"));
    assert!(!wrapper.contains("pub const ALL_PERMISSIONS"));
}

#[test]
fn permission_constants_are_local_to_consumers() {
    let root = manifest_dir();
    let registry =
        read_source(workspace_crate_dir("school-permissions").join("src/registry_generated.rs"));
    assert!(registry.contains("\nmod codes {"));
    assert!(!registry.contains("pub mod codes"));

    let legacy_path =
        Regex::new(r"school_permissions\s*::\s*registry\s*::\s*(?:codes\b|\{[^}]*\bcodes\b)")
            .expect("valid legacy registry import regex");
    for directory in ["src", "tests", "crates"] {
        for path in list_files(root.join(directory), |path| {
            path.extension().is_some_and(|ext| ext == "rs")
                && !path.ends_with("static_architecture.rs")
        }) {
            assert!(
                !legacy_path.is_match(&lexical_mask(&read_source(&path), false).structural),
                "{} still imports shared permission constants",
                path.display()
            );
        }
    }
}

#[test]
fn permission_registry_codes_match_declared_module_action_scope() {
    let registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let permission_const_pattern =
        Regex::new(r#"pub const (?P<constant>[A-Z0-9_]+):\s*&str\s*=\s*"(?P<code>[^"]+)";"#)
            .expect("valid regex");
    let permission_def_pattern = Regex::new(
        r#"(?s)PermissionDef\s*\{\s*code:\s*codes::(?P<constant>[A-Z0-9_]+).*?module:\s*"(?P<module>[^"]+)".*?action:\s*"(?P<action>[^"]+)".*?scope:\s*"(?P<scope>[^"]+)""#,
    )
    .expect("valid regex");
    let permission_codes = permission_const_pattern
        .captures_iter(&registry)
        .map(|captures| {
            (
                captures
                    .name("constant")
                    .expect("permission constant")
                    .as_str()
                    .to_string(),
                captures
                    .name("code")
                    .expect("permission code")
                    .as_str()
                    .to_string(),
            )
        })
        .collect::<std::collections::HashMap<_, _>>();
    let mut violations = Vec::new();

    for captures in permission_def_pattern.captures_iter(&registry) {
        let constant = captures
            .name("constant")
            .expect("permission constant")
            .as_str();
        let module = captures.name("module").expect("permission module").as_str();
        let action = captures.name("action").expect("permission action").as_str();
        let scope = captures.name("scope").expect("permission scope").as_str();

        if constant == "WILDCARD" {
            continue;
        }

        let expected_constant = format!(
            "{}_{}_{}",
            module.to_ascii_uppercase(),
            action.to_ascii_uppercase(),
            scope.to_ascii_uppercase()
        );
        let expected_code = format!("{module}.{action}.{scope}");

        if constant != expected_constant {
            violations.push(format!(
                "codes::{constant} should be named codes::{expected_constant} for {module}.{action}.{scope}"
            ));
        }

        if permission_codes.get(constant).map(String::as_str) != Some(expected_code.as_str()) {
            violations.push(format!(
                "codes::{constant} should be `{expected_code}` to match its PermissionDef fields"
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn permission_registry_uses_canonical_action_and_scope_vocabulary() {
    let registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let permission_def_pattern = Regex::new(
        r#"(?s)PermissionDef\s*\{.*?code:\s*codes::(?P<constant>[A-Z0-9_]+).*?action:\s*"(?P<action>[^"]+)".*?scope:\s*"(?P<scope>[^"]+)""#,
    )
    .expect("valid regex");
    let allowed_actions = [
        "activate",
        "all",
        "approve",
        "assign",
        "close",
        "correct",
        "create",
        "delete",
        "download",
        "enroll",
        "evaluate",
        "execute",
        "issue",
        "lock",
        "manage",
        "manage_members",
        "publish",
        "read",
        "remove",
        "reopen",
        "request",
        "revoke",
        "scores",
        "sign",
        "submit",
        "update",
        "verify",
    ];
    let allowed_scopes = [
        "all",
        "assigned",
        "global",
        "organization_tree",
        "organization_unit",
        "own",
        "school",
    ];
    let mut violations = Vec::new();

    for captures in permission_def_pattern.captures_iter(&registry) {
        let constant = captures
            .name("constant")
            .expect("permission constant")
            .as_str();
        let action = captures.name("action").expect("permission action").as_str();
        let scope = captures.name("scope").expect("permission scope").as_str();

        if !allowed_actions.contains(&action) {
            violations.push(format!(
                "codes::{constant} uses unsupported action `{action}`"
            ));
        }
        if !allowed_scopes.contains(&scope) {
            violations.push(format!(
                "codes::{constant} uses unsupported scope `{scope}`"
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn permission_handlers_use_actor_context_loader_apis_only() {
    let legacy_permission_helpers = Regex::new(
        r"\b(?:check_permission|check_any_permission|check_all_permissions|check_user_permission|get_actor_context|get_actor_context_or_error)\b",
    )
    .expect("valid regex");
    let mut violations = Vec::new();

    for file in backend_rs_files() {
        let source = strip_comments(&read_source(&file));
        if legacy_permission_helpers.is_match(&source) {
            violations.push(format!(
                "{}: use load_actor_context/load_actor_context_for_session and actor.require_* helpers",
                relative(&file)
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn permissions_do_not_use_legacy_user_permissions_resolver() {
    let mut violations = Vec::new();

    for file in backend_rs_files() {
        let source = read_source(&file);
        if source.contains("UserPermissions") || source.contains("get_user_with_permissions") {
            violations.push(relative(&file));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

fn authorization_handlers_from_router(router: &str) -> Vec<String> {
    let handler_pattern = Regex::new(r"\b(?P<handler>(?:school_auth_http::http::(?:handlers|session_handlers)|school_staff_http::http::handlers::(?:roles|permissions|user_roles|organization_permissions|organization_delegations|organization_members))::[A-Za-z_][A-Za-z0-9_]*)\b").expect("valid authorization handler regex");
    let router = strip_comments(router);
    let mut handlers = handler_pattern
        .captures_iter(&router)
        .map(|captures| {
            captures
                .name("handler")
                .expect("handler capture")
                .as_str()
                .to_string()
        })
        .collect::<Vec<_>>();
    handlers.sort();
    handlers.dedup();
    handlers
}

fn openapi_path_registry(contract: &str) -> &str {
    let paths_start = contract
        .find("paths(")
        .expect("OpenAPI contract must declare paths");
    let components_offset = contract[paths_start..]
        .find("components(schemas(")
        .expect("OpenAPI paths must precede component schemas");
    &contract[paths_start..paths_start + components_offset]
}

fn authorization_handlers_missing_from_contract(router: &str, contract: &str) -> Vec<String> {
    let path_registry = openapi_path_registry(contract);

    authorization_handlers_from_router(router)
        .into_iter()
        .filter(|handler| !path_registry.contains(handler))
        .collect()
}

fn direct_route_path_before_handler(source: &str, handler_offset: usize) -> Option<&str> {
    let route_start = source[..handler_offset].rfind(".route(")?;
    let route_prefix = &source[route_start..handler_offset];
    let quote_start = route_prefix.find('"')? + 1;
    let path_tail = &route_prefix[quote_start..];
    let quote_end = path_tail.find('"')?;
    Some(&path_tail[..quote_end])
}

fn is_read_oriented_direct_path(path: &str) -> bool {
    path == "/api/menu/user"
        || path.starts_with("/api/admin/features")
        || path.starts_with("/api/admin/menu/")
        || path.starts_with("/api/lookup/")
        || path == "/api/staff"
        || path.starts_with("/api/staff/")
        || path == "/api/student/profile"
        || path.starts_with("/api/parent/")
        || path.starts_with("/api/me/")
        || path == "/api/public/calendar/events"
        || path.starts_with("/api/school/")
        || (path.starts_with("/api/notifications") && path != "/api/notifications/stream")
}

fn read_oriented_handlers_from_routers(main_router: &str, calendar_router: &str) -> Vec<String> {
    let direct_handler_pattern =
        Regex::new(r"\bget\(\s*(?P<handler>school_[A-Za-z_]+::[A-Za-z_][A-Za-z0-9_:]*)\s*\)")
            .expect("valid direct GET handler regex");
    let nested_calendar_pattern =
        Regex::new(r"\bget\(\s*handlers::(?P<handler>[A-Za-z_][A-Za-z0-9_:]*)\s*\)")
            .expect("valid nested calendar GET handler regex");
    let main_router = strip_comments(main_router);
    let calendar_router = strip_comments(calendar_router);

    let mut handlers = direct_handler_pattern
        .captures_iter(&main_router)
        .filter_map(|captures| {
            let matched = captures.get(0).expect("direct handler match");
            let path = direct_route_path_before_handler(&main_router, matched.start())?;
            if !is_read_oriented_direct_path(path) {
                return None;
            }
            Some(format!(
                "{}",
                captures.name("handler").expect("handler capture").as_str()
            ))
        })
        .chain(
            nested_calendar_pattern
                .captures_iter(&calendar_router)
                .map(|captures| {
                    format!(
                        "school_calendar_http::handlers::{}",
                        captures.name("handler").expect("handler capture").as_str()
                    )
                }),
        )
        .collect::<Vec<_>>();
    handlers.sort();
    handlers.dedup();
    handlers
}

fn read_oriented_handlers_missing_from_contract(
    main_router: &str,
    calendar_router: &str,
    contract: &str,
) -> Vec<String> {
    let path_registry = openapi_path_registry(contract);
    read_oriented_handlers_from_routers(main_router, calendar_router)
        .into_iter()
        .filter(|handler| !path_registry.contains(handler))
        .collect()
}

#[test]
fn authorization_handlers_are_registered_in_the_openapi_document() {
    let router = application_route_source();
    let contract = read_source(manifest_dir().join("src/api_contract.rs"));

    assert!(
        authorization_handlers_from_router(&router).len() >= 32,
        "authorization router parser must find the current phase inventory"
    );

    let handlers = authorization_handlers_from_router(&router);
    for handler in [
        "school_staff_http::http::handlers::roles::deactivate_role",
        "school_staff_http::http::handlers::roles::deactivate_organization_unit",
    ] {
        assert!(
            handlers.iter().any(|registered| registered == handler),
            "missing runtime deactivation handler: {handler}"
        );
    }

    assert_eq!(
        authorization_handlers_missing_from_contract(&router, &contract),
        Vec::<String>::new()
    );
}

#[test]
fn authorization_openapi_guard_detects_a_new_router_handler() {
    let router = r#"
        .route("/api/auth/login", post(school_auth_http::http::handlers::login))
        .route("/api/auth/refresh", post(school_auth_http::http::handlers::refresh))
    "#;
    let contract = r#"
        #[openapi(
            paths(school_auth_http::http::handlers::login),
            components(schemas(ApiErrorResponse))
        )]
    "#;

    assert_eq!(
        authorization_handlers_missing_from_contract(router, contract),
        vec!["school_auth_http::http::handlers::refresh".to_string()]
    );
}

#[test]
fn read_oriented_handlers_are_registered_in_the_openapi_document() {
    let main_router = application_route_source();
    let calendar_router =
        read_source(manifest_dir().join("crates/school-calendar-http/src/routes.rs"));
    let contract = read_source(manifest_dir().join("src/api_contract.rs"));

    let handlers = read_oriented_handlers_from_routers(&main_router, &calendar_router);
    assert!(
        !handlers.is_empty(),
        "the router-derived inventory must be nonempty"
    );
    for handler in ["get_personnel_overview", "list_job_positions"] {
        assert!(
            handlers.iter().any(|path| path.ends_with(handler)),
            "missing personnel read route: {handler}"
        );
    }
    assert_eq!(
        read_oriented_handlers_missing_from_contract(&main_router, &calendar_router, &contract),
        Vec::<String>::new()
    );
}

#[test]
fn read_oriented_openapi_guard_detects_a_removed_router_registration() {
    let complete_router = r#"
        .route(
            "/api/lookup/staff",
            get(school_administration_http::handlers::lookup::lookup_staff),
        )
        .route(
            "/api/lookup/students",
            get(school_administration_http::handlers::lookup::lookup_students),
        )
    "#;
    let missing_route_router = r#"
        .route(
            "/api/lookup/staff",
            get(school_administration_http::handlers::lookup::lookup_staff),
        )
    "#;

    assert_eq!(
        read_oriented_handlers_from_routers(complete_router, "").len(),
        2
    );
    assert_eq!(
        read_oriented_handlers_from_routers(missing_route_router, "").len(),
        1,
        "removing a registered read route must reduce the derived inventory"
    );
}

#[test]
fn read_oriented_openapi_guard_detects_direct_and_nested_router_handlers() {
    let main_router = r#"
        .route(
            "/api/lookup/staff",
            get(school_administration_http::handlers::lookup::lookup_staff),
        )
        .nest("/api/calendar", school_calendar_http::routes::management_routes())
    "#;
    let calendar_router = r#"
        Router::new().route(
            "/events",
            get(handlers::list_calendar_events).post(handlers::create_calendar_event),
        )
    "#;
    let contract = r#"
        #[openapi(
            paths(school_administration_http::handlers::lookup::lookup_staff),
            components(schemas(ApiErrorResponse))
        )]
    "#;

    assert_eq!(
        read_oriented_handlers_missing_from_contract(main_router, calendar_router, contract),
        vec!["school_calendar_http::handlers::list_calendar_events".to_string()]
    );
}

#[test]
fn module_handlers_use_actor_context_instead_of_raw_permission_lists() {
    let raw_permission_lookup =
        Regex::new(r"\bget_cached_user_permissions\b|\bpermission_matches\s*\(")
            .expect("valid regex");
    let mut violations = Vec::new();

    for file in module_rs_files() {
        if matches!(
            relative(&file).as_str(),
            "crates/school-auth-http/src/http/handlers.rs"
        ) {
            continue;
        }

        let source = read_source(&file);
        if raw_permission_lookup.is_match(&source) {
            violations.push(relative(&file));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn auth_responses_use_shared_effective_permission_resolver() {
    let auth_handler =
        read_source(manifest_dir().join("crates/school-auth-http/src/http/handlers.rs"));
    let session_service =
        read_source(workspace_crate_dir("school-auth").join("src/session_service.rs"));
    let login_snapshot =
        extract_braced_block(&session_service, "async fn load_login_snapshot", false);
    let current_snapshot = extract_braced_block(
        &session_service,
        "async fn load_active_shell_snapshot",
        false,
    );

    assert!(login_snapshot.contains("get_cached_user_permissions"));
    assert!(current_snapshot.contains("get_cached_user_permissions"));
    assert!(!auth_handler.contains("permission_delegations"));
    assert!(!auth_handler.contains("department_permissions dp"));
    assert!(!auth_handler.contains("JOIN role_permissions"));
    assert!(!session_service.contains("permission_delegations"));
    assert!(!session_service.contains("department_permissions dp"));
    assert!(!session_service.contains("JOIN role_permissions"));
}

#[test]
fn menu_and_feature_handlers_do_not_parse_auth_or_query_permissions_directly() {
    let checked_files = [
        "crates/school-navigation-http/src/handlers/admin.rs",
        "crates/school-navigation/src/services/menu_service.rs",
        "crates/school-navigation-http/src/handlers/feature_toggles.rs",
    ];
    let forbidden_patterns = Regex::new(
        r"\bJwtService\b|\bfield_encryption\b|JOIN role_permissions|permission_delegations",
    )
    .expect("valid regex");
    let mut violations = Vec::new();

    for relative_path in checked_files {
        let source = read_source(manifest_dir().join(relative_path));
        if forbidden_patterns.is_match(&source) {
            violations.push(relative_path.to_string());
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn menu_workspace_contract_is_explicit_and_permission_based() {
    let menu_models = read_source(manifest_dir().join("crates/school-navigation/src/models.rs"));
    let admin_menu_handler =
        read_source(manifest_dir().join("crates/school-navigation-http/src/handlers/admin.rs"));
    let public_menu_service = read_source(
        manifest_dir().join("crates/school-navigation/src/services/public_menu_service.rs"),
    );
    let public_menu_handler =
        read_source(manifest_dir().join("crates/school-navigation-http/src/handlers/public.rs"));
    let route_registration_service = read_source(
        manifest_dir().join("crates/school-navigation/src/services/route_registration_service.rs"),
    );
    let route_migration =
        read_source(manifest_dir().join("migrations/029_configurable_menu_workspaces.sql"));

    assert!(menu_models.contains("pub workspace: Option<String>"));
    assert!(menu_models.contains("pub struct MenuWorkspace"));
    assert!(menu_models.contains("pub workspace_code: String"));
    assert!(menu_models.contains("pub workspace_name: String"));
    assert!(menu_models.contains("pub workspace_order: i32"));
    assert!(menu_models.contains("#[serde(rename_all = \"camelCase\")]"));
    assert!(public_menu_service.contains("mg.workspace_code"));
    assert!(public_menu_service.contains("JOIN menu_workspaces mw"));
    assert!(public_menu_service.contains("workspace_code: row.group_workspace_code"));
    assert!(public_menu_service.contains("workspace_name: row.workspace_name"));
    assert!(public_menu_handler.contains("public_menu_service::group_and_filter_menu"));
    assert!(route_registration_service.contains("route_workspace_code("));
    assert!(route_registration_service.contains("ensure_route_navigation_defaults("));
    assert!(!route_registration_service
        .contains("UPDATE menu_groups SET workspace_code = $1 WHERE code = $2"));
    assert!(!route_registration_service.contains("name = EXCLUDED.name"));
    assert!(!route_registration_service.contains("icon = EXCLUDED.icon"));
    assert!(route_registration_service.contains("path = EXCLUDED.path"));
    assert!(
        route_registration_service.contains("required_permission = EXCLUDED.required_permission")
    );
    for recommendation_column in [
        "recommended_workspace_code",
        "recommended_group_code",
        "recommended_display_order",
    ] {
        assert!(route_registration_service.contains(recommendation_column));
    }
    assert!(route_migration.contains("CREATE TABLE menu_workspaces"));
    assert!(route_migration.contains("workspace_code"));
    for permission in [
        "codes::MENU_READ_ALL",
        "codes::MENU_CREATE_ALL",
        "codes::MENU_UPDATE_ALL",
        "codes::MENU_DELETE_ALL",
    ] {
        assert!(admin_menu_handler.contains(permission));
    }
    assert!(!admin_menu_handler.contains("has_module_permission"));
    assert!(!public_menu_service.contains("feature_toggles"));
    assert!(!public_menu_handler.contains("feature_toggles"));
}

#[test]
fn braced_block_extractor_ignores_comment_contents() {
    let source = r#"
        fn guarded() {
            // forbidden_call(); }
            actual_call();
        }

        fn after_guarded() { forbidden_call(); }
    "#;
    let block = extract_braced_block(source, "fn guarded()", false);

    assert!(block.contains("actual_call();"), "block: {block}");
    assert!(!block.contains("forbidden_call();"), "block: {block}");
}

#[test]
fn braced_block_extractor_ignores_string_contents_and_excludes_following_code() {
    let source = r#"
        fn guarded() {
            let fake = "forbidden_call(); }";
            let raw = r"forbidden_call(); }";
            actual_call();
        }

        fn after_guarded() { forbidden_call(); }
    "#;
    let block = extract_braced_block(source, "fn guarded()", false);

    assert!(block.contains("actual_call();"), "block: {block}");
    assert!(!block.contains("forbidden_call();"), "block: {block}");
}

#[test]
fn structured_logging_guard_scopes_the_main_cli_exception() {
    let cli_only = r#"
        async fn main() {
            let command_args = env::args().skip(1).collect::<Vec<_>>();
            if command_args.first().map(String::as_str) == Some("export-openapi") {
                eprintln!("allowed CLI diagnostic");
                return;
            }
        }
    "#;
    let source = r#"
        async fn main() {
            let command_args = env::args().skip(1).collect::<Vec<_>>();
            if command_args.first().map(String::as_str) == Some("export-openapi") {
                eprintln!("allowed CLI diagnostic");
                return;
            }

            println!("runtime stdout");
            eprintln!("runtime stderr");
        }
    "#;

    assert_eq!(
        structured_logging_violations("src/main.rs", cli_only),
        Vec::<String>::new()
    );
    assert_eq!(
        structured_logging_violations("src/main.rs", source),
        vec![
            "src/main.rs: use tracing macros instead of println! in runtime code".to_string(),
            "src/main.rs: use tracing macros instead of eprintln! in runtime code".to_string(),
        ]
    );
}

#[test]
fn structured_logging_guard_scopes_named_operational_output_functions() {
    let protocol = r#"
        pub fn json(value: &impl Serialize) { println!("{}", value); }
        pub fn diagnostic(error: &BindingError) { eprintln!("{error}"); }
    "#;
    assert!(structured_logging_violations("src/operations/cli_output.rs", protocol).is_empty());
    for path in [
        "src/operations/tenant_rollout.rs",
        "src/operations/storage_namespace.rs",
        "src/startup.rs",
    ] {
        assert_eq!(
            structured_logging_violations(path, protocol).len(),
            2,
            "only the explicit protocol owner may print: {path}"
        );
    }
    let injected = format!(
        "{protocol}\nfn runtime() {{ println!(\"runtime\"); eprintln!(\"runtime error\"); }}"
    );
    assert_eq!(
        structured_logging_violations("src/operations/cli_output.rs", &injected).len(),
        2,
        "unrelated functions in the protocol file must remain checked"
    );
    let decoy = r#"// pub fn json(value: &impl Serialize) { }
        const MARKER: &str = "pub fn diagnostic(error: &BindingError) { }";
        fn runtime() { eprintln!("runtime"); }
    "#;
    assert_eq!(
        structured_logging_violations("src/operations/cli_output.rs", decoy).len(),
        1
    );
}

#[test]
fn operational_cli_has_one_application_library_owner_and_two_thin_drivers() {
    let library = read_source(manifest_dir().join("src/lib.rs"));
    assert!(library.contains("pub mod operations;"));
    assert!(!library.contains("AppState"));
    assert!(manifest_dir().join("src/operations.rs").is_file());
    assert!(!manifest_dir().join("src/operations/mod.rs").exists());
    for path in ["src/main.rs", "src/bin/file_storage_namespace.rs"] {
        let driver = read_source(manifest_dir().join(path));
        assert!(
            driver.contains("use backend_school::operations;"),
            "{path}: use the single compiled package library"
        );
        assert!(!strip_cfg_test_modules(&driver).contains("#[path"));
    }
    for path in [
        "src/operations/tenant_rollout.rs",
        "src/operations/storage_namespace.rs",
    ] {
        assert!(
            structured_logging_violations(path, &read_source(manifest_dir().join(path))).is_empty()
        );
    }
    let main = read_source(manifest_dir().join("src/main.rs"));
    let runtime = extract_braced_block(&main, "async fn run()", false);
    assert!(
        !runtime.contains("cli_output::"),
        "runtime initialization must keep tracing diagnostics"
    );
}

#[test]
fn structured_logging_guard_ignores_cli_marker_decoys() {
    let source = r##"
        async fn main() {
            // if command_args.first().map(String::as_str) == Some("export-openapi") {
            let _decoy = r#"if command_args.first().map(String::as_str) == Some("export-openapi") {"#;
            eprintln!("runtime stderr must remain visible to the guard");

            let command_args = env::args().skip(1).collect::<Vec<_>>();
            if command_args.first().map(String::as_str) == Some("export-openapi") {
                eprintln!("allowed CLI diagnostic");
                return;
            }
        }
    "##;

    assert_eq!(
        structured_logging_violations("src/main.rs", source),
        vec!["src/main.rs: use tracing macros instead of eprintln! in runtime code".to_string()]
    );
}

#[test]
fn structured_logging_guard_detects_spaced_macro_tokens() {
    let source = r#"
        async fn main() {
            println ! ("runtime stdout");
            eprintln /* diagnostic */ ! ("runtime stderr");
        }
    "#;

    assert_eq!(
        structured_logging_violations("src/main.rs", source),
        vec![
            "src/main.rs: use tracing macros instead of println! in runtime code".to_string(),
            "src/main.rs: use tracing macros instead of eprintln! in runtime code".to_string(),
        ]
    );
}

#[test]
fn structured_logging_guard_allows_only_literal_cargo_build_directives() {
    let directive_only = r#"
        fn main() {
            println!("cargo:rerun-if-changed=../../migrations");
        }
    "#;
    let directive_with_plain_output = r#"
        fn main() {
            println!("cargo:rerun-if-changed=../../migrations");
            println!("runtime stdout");
        }
    "#;

    assert_eq!(
        structured_logging_violations("crates/school-migrations/build.rs", directive_only),
        Vec::<String>::new()
    );
    assert_eq!(
        structured_logging_violations(
            "crates/school-migrations/build.rs",
            directive_with_plain_output
        ),
        vec![
            "crates/school-migrations/build.rs: use tracing macros instead of println! in runtime code"
                .to_string()
        ]
    );
}

#[test]
fn timetable_websocket_handler_orders_session_auth_before_room_state() {
    let source =
        read_source(manifest_dir().join("crates/school-academic-timetable-http/src/websockets.rs"));
    let params = extract_braced_block(&source, "pub struct WsParams", false);

    assert!(params.contains("pub academic_term_id: Uuid"));
    assert!(params.contains("pub school_subdomain: Option<String>"));
    assert!(!params.contains("user_id"));
    assert!(!params.contains("name:"));
    assert!(!params.contains("school_key"));

    let handler = extract_braced_block(&source, "pub async fn timetable_websocket_handler", false);
    assert!(handler.contains("parse_realtime_tenant_hint("));
    assert!(handler.contains("session_events.subscribe()"));
    assert!(handler.contains("permission_events.subscribe()"));
    assert!(handler.contains("session_service::acknowledge("));
    assert!(!handler.contains("session_service::activity("));
    assert!(handler.contains("session_service::authenticate("));
    assert!(handler.contains("session_service::revalidate("));
    assert!(
        handler.contains("actor_tenant_context_from_session(&state.auth_runtime, &authenticated)")
    );
    assert!(handler.contains("authorize_socket("));
    let permission_subscribe = handler
        .find("permission_events.subscribe()")
        .expect("WebSocket must subscribe to permission changes before authentication");
    let session_subscribe = handler
        .find("session_events.subscribe()")
        .expect("WebSocket must subscribe to session changes before authentication");
    let authenticate = handler
        .find("session_service::authenticate(")
        .expect("WebSocket must authenticate through the central tenant context");
    let authorize = handler
        .find("authorize_socket(")
        .expect("WebSocket must authorize timetable access before upgrade");
    assert!(
        permission_subscribe < authenticate
            && session_subscribe < authenticate
            && authenticate < authorize,
        "session and permission subscriptions must precede authentication and authorization"
    );
    let immediate_revalidation = handler
        .find("session_service::revalidate(")
        .expect("WebSocket must immediately revalidate the authenticated session");
    assert!(authorize < immediate_revalidation);
    assert!(handler.contains("permission_event_receiver"));

    let socket_loop = extract_braced_block(&source, "async fn handle_socket", false);
    assert!(socket_loop.contains("sanitize_client_event("));
    assert!(socket_loop.contains("permission_event_receiver.recv()"));
    assert!(socket_loop.contains("permission_event_decision("));
    assert!(socket_loop.contains("session_event_receiver.recv()"));
    assert!(socket_loop.contains("session_event_decision("));
    assert!(socket_loop.contains("queued_session_decision("));

    let queued_permission_drain = socket_loop
        .find("initialize_socket_if_permissions_current(")
        .expect("queued permission changes must be drained through the production initializer");
    for operation in [
        "get_or_create_room(",
        "join_room(",
        "get_state_snapshot(",
        "TimetableEvent::StateSync",
        "TimetableEvent::UserJoined",
    ] {
        let operation_offset = socket_loop
            .find(operation)
            .unwrap_or_else(|| panic!("missing socket initialization operation: {operation}"));
        assert!(
            queued_permission_drain < operation_offset,
            "queued permission drain must precede {operation}"
        );
    }

    let select = socket_loop
        .find("tokio::select!")
        .expect("socket lifecycle must use one select loop");
    let biased = socket_loop[select..]
        .find("biased;")
        .map(|offset| select + offset)
        .expect("permission revocation must win when multiple socket branches are ready");
    let session_branch = socket_loop[select..]
        .find("session_change = session_event_receiver.recv()")
        .map(|offset| select + offset)
        .expect("select loop must receive session revocations");
    let permission_branch = socket_loop[select..]
        .find("permission_change = permission_event_receiver.recv()")
        .map(|offset| select + offset)
        .expect("select loop must receive permission changes");
    let heartbeat_branch = socket_loop[select..]
        .find("_ = heartbeat.tick()")
        .map(|offset| select + offset)
        .expect("socket must run the delayed heartbeat");
    let incoming_branch = socket_loop[select..]
        .find("incoming = socket.next()")
        .map(|offset| select + offset)
        .expect("select loop must receive client frames");
    let room_broadcast_branch = socket_loop[select..]
        .find("broadcast = rx.recv()")
        .map(|offset| select + offset)
        .expect("select loop must receive room events");
    assert!(
        select < biased
            && biased < session_branch
            && session_branch < permission_branch
            && permission_branch < heartbeat_branch
            && heartbeat_branch < incoming_branch
            && incoming_branch < room_broadcast_branch,
        "biased select must prioritize revocation and due revalidation before socket and room input"
    );

    let heartbeat = extract_braced_block(&socket_loop, "_ = heartbeat.tick() =>", false);
    let heartbeat_revalidation = heartbeat
        .find("school_auth_context::tenant::revalidate_realtime_session(")
        .expect("heartbeat must reacquire a tenant lease and revalidate the authoritative session");
    let heartbeat_ping = heartbeat
        .find("Message::Ping")
        .expect("heartbeat must send a ping after revalidation");
    assert!(heartbeat_revalidation < heartbeat_ping);

    let tenant_adapter =
        read_source(manifest_dir().join("crates/school-auth-context/src/tenant.rs"));
    let revalidation = extract_braced_block(
        &tenant_adapter,
        "pub async fn revalidate_realtime_session",
        false,
    );
    let tenant_lookup = revalidation
        .find("resolve_tenant_context_by_subdomain(runtime, &session.tenant.subdomain).await?")
        .expect("realtime validation must reacquire through the central tenant resolver");
    let stable_identity = revalidation
        .find("if tenant.tenant_id != session.tenant.tenant_id")
        .expect("realtime validation must reject a different immutable tenant identity");
    let refreshed_session = revalidation
        .find("active.tenant = tenant")
        .expect("authoritative validation must use the freshly leased tenant context");
    let session_validation = revalidation
        .find("school_auth::session_service::revalidate(&active,")
        .expect("realtime validation must retain authoritative session checks");
    assert!(tenant_lookup < stable_identity && stable_identity < refreshed_session);
    assert!(refreshed_session < session_validation);
    let identity_mismatch = extract_braced_block(
        &revalidation,
        "if tenant.tenant_id != session.tenant.tenant_id",
        false,
    );
    assert!(identity_mismatch.contains("return Ok(false)"));
    for (branch, reason) in [
        ("Ok(false) =>", "SocketCloseReason::SessionInvalid"),
        ("Err(_) =>", "SocketCloseReason::SessionUnavailable"),
    ] {
        let denied = extract_braced_block(&heartbeat, branch, false);
        assert!(denied.contains("close_realtime_socket("));
        assert!(denied.contains(reason));
        assert!(denied.contains("break;"));
    }
}

#[test]
fn timetable_websocket_authorization_authenticates_active_user_before_permissions() {
    let service = read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_realtime_service.rs"),
    );
    let authorize = connection_work_body(&service, "authorize_socket");
    let active_user_lookup = authorize
        .find(".query_as::<RealtimeUser>")
        .expect("socket authorization must authenticate an active user");
    let permission_check = authorize
        .find("socket_permission(actor)")
        .expect("socket authorization must evaluate timetable permissions");
    let term_lookup = authorize
        .find(".scalar::<bool>")
        .expect("socket authorization must verify the selected academic term");
    assert!(service.contains("FROM user_display_names WHERE id = $1 AND status = 'active'"));
    assert!(service.contains("FROM academic_terms WHERE id = $1"));

    assert!(
        active_user_lookup < permission_check && permission_check < term_lookup,
        "active-user authentication must precede permission and term authorization"
    );

    let app = read_source(manifest_dir().join("src/app.rs"));
    assert!(!app.contains("WebSocket Route (No standard middleware auth, uses Query Params)"));
    assert!(academic_transport_routes_source()
        .contains("get(crate::websockets::timetable_websocket_handler)"));
}

#[test]
fn auth_me_rejects_inactive_users_before_loading_roles_or_permissions() {
    let handler_source =
        read_source(manifest_dir().join("crates/school-auth-http/src/http/session_handlers.rs"));
    let handler = extract_braced_block(&handler_source, "pub async fn me", false);
    let session_service =
        read_source(workspace_crate_dir("school-auth").join("src/session_service.rs"));
    let load_current =
        extract_braced_block(&session_service, "pub async fn load_current_user", false);
    let snapshot = extract_braced_block(
        &session_service,
        "async fn load_active_shell_snapshot",
        false,
    );
    let auth_services = read_source(workspace_crate_dir("school-auth").join("src/services.rs"));
    let active_lookup = connection_work_body(&auth_services, "find_active_user_shell_by_id");

    assert!(handler.contains("session_service::load_current_user(&context, &session).await?"));
    let verify_active = load_current
        .find("find_active_user_shell_by_id")
        .expect("auth me must load only an active user");
    let load_snapshot = load_current
        .find("load_active_shell_snapshot")
        .expect("auth me must hydrate the response after active-user validation");
    assert!(active_lookup.contains(".query_as::<ActiveUserShell>"));
    assert!(active_lookup.contains("WHERE id = $1 AND status = 'active'"));
    assert!(snapshot.contains("get_primary_role_name"));
    assert!(snapshot.contains("get_cached_user_permissions"));

    assert!(
        verify_active < load_snapshot,
        "auth me must reject an inactive user before loading roles or permissions"
    );
}

#[test]
fn deleting_staff_revokes_cached_and_active_permissions_after_soft_delete() {
    let source =
        read_source(manifest_dir().join("crates/school-staff-http/src/http/handlers/staff.rs"));
    let handler = extract_braced_block(&source, "pub async fn delete_staff", false)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    let tenant = handler
        .find("lettenant=context.tenant.subdomain.clone()")
        .expect("delete_staff must retain the tenant before moving the pool");
    let pool = handler
        .find("letpool=context.tenant.pool")
        .expect("delete_staff must use the resolved tenant pool");
    let soft_delete = handler
        .find("staff_service::soft_delete_staff(&pool,staff_id).await?")
        .expect("delete_staff must soft-delete the user");
    let invalidate = handler
        .find("state.auth_runtime.invalidate_permission_user(&tenant,staff_id)")
        .expect("delete_staff must invalidate the deleted user's cached permissions");
    let notify = handler
        .find("state.auth_runtime.notify_permission_changed(&tenant,staff_id)")
        .expect("delete_staff must revoke the deleted user's active permission sessions");

    assert!(tenant < pool);
    assert!(soft_delete < invalidate && invalidate < notify);
}

#[test]
fn timetable_websocket_proxy_does_not_log_query_identity() {
    let nginx = read_source(repo_root().join("nginx-configs/school-api.conf.template"));
    let websocket_location = extract_braced_block(&nginx, "location /ws/ {", true);
    let access_log_directives = websocket_location
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("access_log "))
        .collect::<Vec<_>>();

    assert_eq!(access_log_directives, vec!["access_log off;"]);
    for forbidden in ["$request", "$args", "$query_string", "$request_uri"] {
        assert!(
            !websocket_location.contains(forbidden),
            "WebSocket access logging must not include {forbidden}"
        );
    }

    let testing = read_source(repo_root().join("docs/TESTING.md"));
    assert!(testing.contains("legacy query identity"));
    for legacy_identity in ["`user_id`", "`name`", "`school_key`"] {
        assert!(
            testing.contains(legacy_identity),
            "rollout log checklist must name {legacy_identity}"
        );
    }
}

#[test]
fn permission_cache_and_process_events_are_tenant_explicit() {
    let cache = read_source(workspace_crate_dir("school-authorization").join("src/cache.rs"));
    let events = read_source(workspace_crate_dir("school-auth").join("src/events.rs"));
    let publishers = format!(
        "{}\n{}",
        read_source(workspace_crate_dir("school-auth").join("src/runtime.rs")),
        read_source(workspace_crate_dir("school-workflow-http").join("src/http/state.rs"))
    );

    assert!(cache.contains("TenantUserKey"));
    assert!(cache.contains("PermissionCacheRevision"));
    assert!(cache.contains("snapshot_revision"));
    assert!(cache.contains("fill_if_current"));
    assert!(
        Regex::new(r"invalidate_user\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&cache)
    );
    assert!(
        Regex::new(r"invalidate_tenant\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&cache)
    );
    assert!(!cache.contains("clear_all"));
    assert!(events.contains("pub tenant: String"));
    assert!(
        Regex::new(r"notify_permission_changed\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&publishers)
    );
    assert!(
        Regex::new(r"notify_work_items_changed\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&publishers)
    );

    let permission_middleware =
        read_source(workspace_crate_dir("school-authorization").join("src/permissions.rs"));
    let load = extract_braced_block(
        &permission_middleware,
        "pub async fn get_cached_user_permissions",
        false,
    );
    let revision_snapshot = load
        .find("cache.snapshot_revision(tenant, user_id)")
        .expect("permission load must snapshot cache revision before fetching");
    let database_fetch = load
        .find("fetch_user_permissions(user_id, &mut connection).await")
        .expect("permission load must fetch permissions on a cache miss");
    let checkout = load
        .find("observed_checkout_pool(")
        .expect("cache miss owns one observed checkout");
    let hit = load
        .find("cache.get(tenant, user_id)")
        .expect("permission cache retains its fast path");
    let hit_return = load
        .find("return Ok(permissions)")
        .expect("cache hit returns without DB work");
    assert!(
        hit < hit_return
            && hit_return < checkout
            && revision_snapshot < checkout
            && checkout < database_fetch
    );
    let guarded_fill = load
        .find("cache.fill_if_current(")
        .expect("permission load must conditionally fill only the captured revision");
    assert!(
        revision_snapshot < database_fetch && database_fetch < guarded_fill,
        "revision snapshot must surround the in-flight permission fetch"
    );
}

#[test]
fn feature_modules_do_not_parse_jwt_directly() {
    for path in module_rs_files() {
        let source = read_source(&path);
        assert!(
            !source.contains("JwtService::verify_token"),
            "duplicate JWT verification in {}",
            relative(&path)
        );
    }
}

#[test]
fn browser_auth_uses_one_session_boundary_and_no_jwt_runtime() {
    let main = read_source(manifest_dir().join("src/main.rs"));
    let app = read_source(manifest_dir().join("src/app.rs"));
    assert!(!main.contains("auth_middleware"));
    assert_eq!(
        app.matches("from_fn_with_state(runtime, session_middleware)")
            .count(),
        1
    );
    assert!(!manifest_dir().join("src/utils/jwt.rs").exists());
    assert!(!manifest_dir().join("src/middleware/auth.rs").exists());
    assert!(!app.contains("Authorization"));
    assert!(!read_source(manifest_dir().join("Cargo.toml")).contains("jsonwebtoken"));
}

#[test]
fn public_and_protected_routes_are_explicitly_partitioned() {
    let app = read_source(manifest_dir().join("src/app.rs"));
    assert!(app.contains("public_routes(&state)"));
    assert!(app.contains("protected_routes(&state)"));
    assert!(app.contains("admission_public_routes()"));
    assert!(app.contains("admission_staff_routes()"));
    assert!(app.contains("/internal/migrate-all"));
    assert!(application_route_source().contains("/api/admin/routes/sync"));
    let auth = read_source(workspace_crate_dir("school-auth-http").join("src/http/routes.rs"));
    let compact: String = auth
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    for handler in ["login", "activity", "change_password"] {
        assert!(compact.contains(&format!("post(session_handlers::{handler}).layer(DefaultBodyLimit::max(AUTH_JSON_BODY_LIMIT))")),
            "{handler} must retain its own bounded JSON body");
    }
    let public = extract_braced_block(&auth, "pub fn public_routes", false);
    let protected = extract_braced_block(&auth, "pub fn protected_routes", false);
    assert!(!public.contains("session_handlers::activity"));
    assert!(protected.contains("session_handlers::activity"));
    assert!(app.contains("DefaultBodyLimit::max(APPLICATION_BODY_LIMIT)"));
}

#[test]
fn academic_router_codegen_stays_with_its_concrete_http_state() {
    for (owner, file, factory, state) in [
        (
            "core",
            "routes.rs",
            "academic_routes",
            "AcademicCoreHttpState",
        ),
        ("core", "core.rs", "routes", "AcademicCoreHttpState"),
        (
            "core",
            "routes.rs",
            "public_routes",
            "AcademicCoreHttpState",
        ),
        (
            "core",
            "routes.rs",
            "personal_routes",
            "AcademicCoreHttpState",
        ),
        (
            "delivery",
            "routes.rs",
            "academic_routes",
            "AcademicDeliveryHttpState",
        ),
        (
            "delivery",
            "delivery.rs",
            "routes",
            "AcademicDeliveryHttpState",
        ),
        (
            "delivery",
            "routes.rs",
            "personal_routes",
            "AcademicDeliveryHttpState",
        ),
        (
            "assessment",
            "routes.rs",
            "academic_routes",
            "AcademicAssessmentHttpState",
        ),
        (
            "assessment",
            "gradebook.rs",
            "routes",
            "AcademicAssessmentHttpState",
        ),
        (
            "assessment",
            "learner_evaluation.rs",
            "routes",
            "AcademicAssessmentHttpState",
        ),
        (
            "assessment",
            "routes.rs",
            "personal_routes",
            "AcademicAssessmentHttpState",
        ),
        (
            "timetable",
            "routes.rs",
            "academic_routes",
            "AcademicTimetableHttpState",
        ),
        (
            "timetable",
            "routes.rs",
            "personal_routes",
            "AcademicTimetableHttpState",
        ),
        (
            "timetable",
            "routes.rs",
            "websocket_routes",
            "AcademicWebSocketState",
        ),
        (
            "results",
            "routes.rs",
            "academic_routes",
            "AcademicResultsHttpState",
        ),
        (
            "results",
            "results.rs",
            "routes",
            "AcademicResultsHttpState",
        ),
        (
            "lifecycle",
            "routes.rs",
            "academic_routes",
            "AcademicLifecycleHttpState",
        ),
        (
            "lifecycle",
            "lifecycle.rs",
            "routes",
            "AcademicLifecycleHttpState",
        ),
    ] {
        let source = read_source(
            workspace_crate_dir(&format!("school-academic-{owner}-http"))
                .join("src")
                .join(file),
        );
        let marker = format!("pub fn {factory}()");
        let start = source
            .find(&marker)
            .expect("route factory must not be generic");
        let signature = source[start..]
            .split('{')
            .next()
            .expect("factory signature");
        assert!(
            signature.contains(state),
            "{owner}/{file}: concrete owner state required"
        );
        assert!(
            source[..start].ends_with("#[inline(never)]\n"),
            "{owner}/{file}: compile factory in owner"
        );
        assert!(!source.contains("AppState"));
    }
    let app = read_source(manifest_dir().join("src/app.rs"));
    let startup = extract_braced_block(&app, "pub fn build_app", false);
    let protected = extract_source_block(&app, "fn protected_routes", false);
    let public = extract_braced_block(&app, "fn public_routes", false);
    for (owner, state) in [
        ("core", "AcademicCoreHttpState"),
        ("delivery", "AcademicDeliveryHttpState"),
        ("assessment", "AcademicAssessmentHttpState"),
        ("timetable", "AcademicTimetableHttpState"),
        ("results", "AcademicResultsHttpState"),
        ("lifecycle", "AcademicLifecycleHttpState"),
    ] {
        assert!(protected.contains(&format!(
            "school_academic_{owner}_http::routes::academic_routes()"
        )));
        assert!(protected.contains(&format!(".with_state({state}::from_ref(state))")));
    }
    for owner in ["core", "delivery", "assessment", "timetable"] {
        assert!(protected.contains(&format!(
            "school_academic_{owner}_http::routes::personal_routes()"
        )));
    }
    assert!(public.contains("school_academic_core_http::routes::public_routes()"));
    assert!(public.contains("school_academic_timetable_http::routes::websocket_routes()"));
    assert!(
        startup
            .find("let protected = protected_routes(&state)")
            .unwrap()
            < startup
                .find("protected.route_layer(from_fn_with_state(runtime, session_middleware))")
                .unwrap()
    );
    let academic_mount =
        extract_method_invocations(&protected, &lexical_mask(&protected, false), "nest")
            .into_iter()
            .find(|invocation| {
                invocation.arguments.first().map(String::as_str) == Some("\"/api/academic\"")
            })
            .expect("academic management routes must be mounted inside protected_routes");
    let academic_router = academic_mount
        .arguments
        .get(1)
        .expect("academic mount must receive its bound router");
    let question_bank = extract_method_invocations(
        academic_router,
        &lexical_mask(academic_router, false),
        "nest",
    )
    .into_iter()
    .find(|invocation| {
        invocation.arguments.first().map(String::as_str) == Some("\"/question-bank\"")
    })
    .expect("question bank must remain nested inside protected academic management routes");
    let question_bank_router = question_bank
        .arguments
        .get(1)
        .expect("question-bank router");
    assert!(question_bank_router
        .starts_with("school_question_bank_http::routes::question_bank_routes().with_state("));
    let state_bindings = extract_method_invocations(
        question_bank_router,
        &lexical_mask(question_bank_router, false),
        "with_state",
    );
    assert_eq!(state_bindings.len(), 1);
    assert_eq!(
        state_bindings[0].arguments,
        ["school_question_bank_http::state::QuestionBankHttpState::from_ref(state)"]
    );
}

#[test]
fn academic_transport_owners_remain_independent_and_realtime_stays_protocol_only() {
    assert!(!workspace_crate_dir("school-academic-http").exists());
    let app_manifest = read_source(manifest_dir().join("Cargo.toml"));
    assert!(!app_manifest.contains("school-academic-http"));
    let state_projections = read_source(manifest_dir().join("src/http_state.rs"));
    assert!(!state_projections.contains("AcademicHttpState"));
    for owner in [
        "core",
        "delivery",
        "assessment",
        "timetable",
        "results",
        "lifecycle",
    ] {
        let package = format!("school-academic-{owner}-http");
        let manifest = read_source(workspace_crate_dir(&package).join("Cargo.toml"));
        let dependencies = school_dependencies_in_section(&manifest, "dependencies");
        assert!(dependencies.contains("school-academic-realtime"));
        for dependency in dependencies {
            assert!(
                !dependency.starts_with("school-academic-") || !dependency.ends_with("-http"),
                "{package} must use domain providers instead of sibling HTTP owners"
            );
        }
        let state = read_source(workspace_crate_dir(&package).join("src/state.rs"));
        assert!(!state.contains("AcademicHttpState"));
        assert!(state.contains("#[derive(Clone)]"));
        assert!(state.contains("Arc<dyn AcademicRealtimePort>"));
        assert!(state_projections.contains(&format!(
            "impl FromRef<AppState> for school_academic_{owner}_http::state::Academic"
        )));
    }
    let realtime_manifest =
        read_source(workspace_crate_dir("school-academic-realtime").join("Cargo.toml"));
    let dependencies = realtime_manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    let names: BTreeSet<_> = dependencies
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .collect();
    assert_eq!(names, BTreeSet::from(["school-errors", "serde", "uuid"]));
    let protocol = strip_cfg_test_modules(&read_source(
        workspace_crate_dir("school-academic-realtime").join("src/lib.rs"),
    ));
    for forbidden in [
        "axum::",
        "sqlx::",
        "AuthRuntime",
        "WebSocketManager",
        "TimetableCollaborationRuntime",
    ] {
        assert!(
            !protocol.contains(forbidden),
            "protocol owner must not acquire runtime responsibility: {forbidden}"
        );
    }
}

#[test]
fn extracted_domain_cores_keep_http_in_their_companions() {
    for domain in [
        "administration",
        "admission",
        "attendance",
        "behavior",
        "budget",
        "calendar",
        "fonts",
        "navigation",
        "notifications",
        "question-bank",
        "student-care",
        "students",
        "supervision",
    ] {
        let core = format!("school-{domain}");
        let core_directory = workspace_crate_dir(&core);
        let core_manifest = read_source(core_directory.join("Cargo.toml"));
        let core_dependencies = school_dependencies_in_section(&core_manifest, "dependencies");
        assert!(
            core_dependencies
                .iter()
                .all(|dependency| !dependency.ends_with("-http")),
            "{core} must use domain providers for production work"
        );
        let core_production = core_manifest
            .split("[dependencies]\n")
            .nth(1)
            .expect("core dependency section")
            .split("\n[")
            .next()
            .unwrap();
        assert!(
            !core_production
                .lines()
                .any(|line| line.trim_start().starts_with("axum =")),
            "{core} must keep Axum in its HTTP companion"
        );
        let old_http_modules = list_files(core_directory.join("src"), |path| {
            path.file_name().is_some_and(|name| name == "http.rs")
                || path.components().any(|part| part.as_os_str() == "http")
        });
        assert!(
            old_http_modules.is_empty(),
            "{core} still owns HTTP modules: {old_http_modules:?}"
        );

        let companion = format!("{core}-http");
        let companion_directory = workspace_crate_dir(&companion);
        let companion_manifest = read_source(companion_directory.join("Cargo.toml"));
        let companion_dependencies =
            school_dependencies_in_section(&companion_manifest, "dependencies");
        assert!(
            companion_dependencies.contains(&core),
            "{companion} must consume the owning domain's public API"
        );
        for module in ["handlers.rs", "routes.rs", "state.rs"] {
            assert!(
                companion_directory.join("src").join(module).is_file(),
                "{companion} must own {module}"
            );
        }
    }
}

#[test]
fn domain_routes_keep_handlers_with_their_owner_and_bind_before_session_middleware() {
    let app = read_source(manifest_dir().join("src/app.rs"));
    let direct_domain_handler = Regex::new(r"\b(?:get|post|put|patch|delete)\(\s*school_").unwrap();
    assert!(
        !direct_domain_handler.is_match(&app),
        "bind feature factories before the session boundary"
    );
    for file in list_files(manifest_dir().join("src"), |path| {
        path.file_name().is_some_and(|name| name == "handlers.rs")
    }) {
        assert!(
            file.starts_with(manifest_dir().join("src/system"))
                || file.starts_with(manifest_dir().join("src/integration_tests")),
            "production feature handlers must stay in their owning crate: {}",
            relative(&file)
        );
    }
    let routes = read_source(workspace_crate_dir("school-certificates-http").join("src/routes.rs"));
    for factory in ["public_routes", "protected_routes"] {
        assert!(routes.contains(&format!(
            "#[inline(never)]\npub fn {factory}() -> Router<CertificateHttpState>"
        )));
    }
    assert!(!routes.contains("AppState"));
    let public = extract_braced_block(&app, "fn public_routes", false);
    let protected = extract_braced_block(&app, "fn protected_routes", false);
    assert!(public.contains("school_certificates_http::routes::public_routes()"));
    assert!(protected.contains("school_certificates_http::routes::protected_routes()"));
    for source in [&public, &protected] {
        assert!(source.contains("CertificateHttpState::from_ref(state)"));
    }
    assert!(routes.contains(".route_layer(from_fn(public_certificate_security_headers))"));
    assert!(routes.contains("DefaultBodyLimit::max(PUBLIC_CERTIFICATE_JSON_BODY_LIMIT)"));
    assert!(
        read_source(manifest_dir().join("crates/school-files-http/src/http/routes.rs"))
            .contains("DefaultBodyLimit::max(24 * 1024 * 1024)")
    );
    // Also validate that every discovered route owner is mounted at its declared prefix.
    assert!(!application_route_source().is_empty());
}

#[test]
fn permission_cache_invalidations_notify_active_clients() {
    let mut violations = Vec::new();

    for file in list_files(manifest_dir().join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs") && !is_rust_test_module(path)
    }) {
        if matches!(relative(&file).as_str(), "src/main.rs") {
            continue;
        }
        violations.extend(permission_invalidation_violations(
            &relative(&file),
            &read_source(&file),
        ));
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn permission_invalidation_guard_rejects_mismatched_notification_arguments() {
    let violations = permission_invalidation_violations(
        "src/modules/example.rs",
        r#"
            state.invalidate_permission_user(&tenant_a, user_a);
            state.notify_permission_changed(&tenant_b, user_a);

            state.invalidate_permission_user(&tenant_a, user_a);
            state.notify_permission_changed(&tenant_a, user_b);

            state.invalidate_permission_tenant(&tenant_a);
            state.notify_all_permissions_changed(&tenant_b);
        "#,
    );

    assert_eq!(violations.len(), 3, "violations: {violations:#?}");
}

#[test]
fn permission_invalidation_guard_parses_multiline_and_nested_arguments() {
    let mismatched = permission_invalidation_violations(
        "src/modules/multiline_mismatch.rs",
        r#"
            state.invalidate_permission_user(
                tenant_for(&tenant_a, region("north,west")),
                user_for((user_a, fallback(user_b, user_c))),
            );
            state.notify_permission_changed(
                tenant_for(&tenant_b, region("north,west")),
                user_for((user_a, fallback(user_b, user_c))),
            );

            state.invalidate_permission_user(
                tenant_for(&tenant_a, region("north,west")),
                user_for((user_a, fallback(user_b, user_c))),
            );
            state.notify_permission_changed(
                tenant_for(&tenant_a, region("north,west")),
                user_for((user_b, fallback(user_a, user_c))),
            );
        "#,
    );
    assert_eq!(mismatched.len(), 2, "violations: {mismatched:#?}");

    let matching = permission_invalidation_violations(
        "src/modules/multiline_match.rs",
        r#"
            state.invalidate_permission_user(
                tenant_for(&tenant_a, region("north,west")),
                user_for((user_a, fallback(user_b, user_c))),
            );
            state.notify_permission_changed(
                tenant_for(&tenant_a, region("north,west")),
                user_for((user_a, fallback(user_b, user_c))),
            );

            state.invalidate_permission_tenant(
                tenant_for(&tenant_a, region("north,west")),
            );
            state.notify_all_permissions_changed(
                tenant_for(&tenant_a, region("north,west")),
            );
        "#,
    );
    assert!(matching.is_empty(), "violations: {matching:#?}");
}

#[test]
fn permission_invalidation_guard_ignores_comment_and_string_decoys() {
    let violations = permission_invalidation_violations(
        "src/modules/decoys.rs",
        r##"
            let normal = ".invalidate_permission_user(&tenant_a, user_a);";
            let raw = r#".invalidate_permission_tenant(&tenant_a);"#;
            // state.invalidate_permission_user(&tenant_a, user_a);
            /* state.invalidate_permission_tenant(&tenant_a); */
        "##,
    );

    assert!(violations.is_empty(), "violations: {violations:#?}");
}

#[test]
fn permission_change_sse_supports_user_targeted_and_broadcast_invalidation() {
    let event_source = read_source(workspace_crate_dir("school-auth").join("src/events.rs"));
    let notification_handler =
        read_source(manifest_dir().join("crates/school-notifications-http/src/handlers.rs"));
    let app_state = read_source(workspace_crate_dir("school-auth").join("src/runtime.rs"));

    for expected in [
        "pub fn for_user(tenant: &str, user_id: Uuid)",
        "pub fn for_all_users(tenant: &str)",
        "pub fn applies_to(&self, tenant: &str, user_id: Uuid) -> bool",
    ] {
        assert!(event_source.contains(expected), "missing {expected}");
    }

    for expected in [
        "permission_events.subscribe()",
        "event.applies_to(&tenant, user_id)",
        ".event(\"permission_changed\")",
    ] {
        assert!(
            notification_handler.contains(expected),
            "missing {expected}"
        );
    }

    assert!(
        app_state.contains("notify_permission_changed(&self, tenant: &str, user_id: uuid::Uuid)")
    );
    assert!(app_state.contains("notify_all_permissions_changed(&self, tenant: &str)"));
}

#[test]
fn work_change_sse_supports_work_item_and_window_refresh_signals() {
    let event_source =
        read_source(manifest_dir().join("crates/school-notifications/src/events.rs"));
    let notification_handler =
        read_source(manifest_dir().join("crates/school-notifications-http/src/handlers.rs"));
    let app_state =
        read_source(workspace_crate_dir("school-workflow-http").join("src/http/state.rs"));
    let work_handler =
        read_source(manifest_dir().join("crates/school-workflow-http/src/http/work_handlers.rs"));
    let workflow_handler =
        read_source(manifest_dir().join("crates/school-workflow-http/src/http/handlers.rs"));

    for expected in [
        "pub enum WorkChangeKind",
        "WorkItemsChanged",
        "WorkflowWindowChanged",
        "pub struct WorkChangeEvent",
        "pub fn work_items_changed(tenant: &str)",
        "pub fn workflow_window_changed(tenant: &str)",
        "pub fn applies_to(&self, tenant: &str) -> bool",
    ] {
        assert!(event_source.contains(expected), "missing {expected}");
    }

    for expected in [
        "work_event_channel.subscribe()",
        "event.applies_to(&tenant)",
        "event.event_name()",
        "NotificationStreamEvent::WorkChanged(event.event_name())",
        ".event(event_name)",
    ] {
        assert!(
            notification_handler.contains(expected),
            "missing {expected}"
        );
    }

    assert!(
        Regex::new(r"notify_work_items_changed\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&app_state)
    );
    assert!(
        Regex::new(r"notify_workflow_window_changed\s*\(\s*&self,\s*tenant:\s*&str")
            .unwrap()
            .is_match(&app_state)
    );

    assert!(work_handler.contains("state.notify_work_items_changed(&context.tenant.subdomain)"));
    assert!(workflow_handler
        .contains("state.notify_workflow_window_changed(&context.tenant.subdomain)"));
}

#[test]
fn teaching_supervision_registry_and_module_are_registered() {
    let registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let modules = read_source(manifest_dir().join("src/integration_tests.rs"));

    for expected in [
        "SUPERVISION_READ_OWN",
        "SUPERVISION_READ_ASSIGNED",
        "SUPERVISION_READ_ORGANIZATION_UNIT",
        "SUPERVISION_READ_ORGANIZATION_TREE",
        "SUPERVISION_READ_SCHOOL",
        "SUPERVISION_REQUEST_OWN",
        "SUPERVISION_MANAGE_ORGANIZATION_UNIT",
        "SUPERVISION_MANAGE_ORGANIZATION_TREE",
        "SUPERVISION_MANAGE_SCHOOL",
        "SUPERVISION_EVALUATE_ASSIGNED",
        "supervision.read.own",
        "supervision.manage.organization_unit",
        "supervision.manage.organization_tree",
        "supervision.read.school",
    ] {
        assert!(
            registry.contains(expected),
            "missing supervision registry entry {expected}"
        );
    }

    assert!(!registry.contains("supervision.approve.school"));
    assert!(modules.contains("pub mod supervision;"));
}

#[test]
fn teaching_supervision_subject_group_management_permissions_are_seeded() {
    let migration = read_source(
        manifest_dir()
            .join("migrations/007_teaching_supervision_scoped_management_permissions.sql"),
    );

    for expected in [
        "supervision.manage.organization_unit",
        "supervision.manage.organization_tree",
        "organization_permission_grants",
        "unit_type = 'subject_group'",
        "position_code",
        "'head'",
        "'deputy_head'",
        "ON CONFLICT DO NOTHING",
    ] {
        assert!(
            migration.contains(expected),
            "missing supervision scoped management seed {expected}"
        );
    }
}

#[test]
fn teaching_supervision_academic_affairs_approval_permission_is_seeded() {
    let migration = read_source(
        manifest_dir().join("migrations/010_supervision_academic_affairs_approval_grant.sql"),
    );

    for expected in [
        "supervision.approve.school",
        "organization_permission_grants",
        "code = 'ACAD-01'",
        "'head'",
        "'deputy_head'",
        "ON CONFLICT DO NOTHING",
    ] {
        assert!(
            migration.contains(expected),
            "missing supervision academic affairs approval seed {expected}"
        );
    }
}

#[test]
fn teaching_supervision_default_staff_permissions_are_seeded() {
    let migration = read_source(
        manifest_dir().join("migrations/006_teaching_supervision_default_permissions.sql"),
    );

    for expected in [
        "supervision.read.own",
        "supervision.request.own",
        "supervision.read.assigned",
        "supervision.evaluate.assigned",
        "role_permissions",
        "organization_permission_grants",
        "ON CONFLICT DO NOTHING",
    ] {
        assert!(
            migration.contains(expected),
            "missing supervision default permission seed {expected}"
        );
    }
}

#[test]
fn teaching_supervision_handlers_use_request_context_and_services() {
    let handler = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision-http/src/handlers.rs"),
    ));

    assert!(handler.contains("actor_tenant_context_from_session"));
    assert!(handler.contains("ApiResponse::ok"));
    assert!(handler.contains("supervision_access_policy"));
    assert!(handler.contains("require_observation_management_access"));
    assert!(handler.contains("services::"));
    assert!(!handler.contains("sqlx::query"));
    assert!(!handler.contains(".fetch_"));
    assert!(!handler.contains(".execute("));
}

#[test]
fn teaching_supervision_observation_detail_actions_are_registered() {
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision-http/src/routes.rs"),
    ));
    let models = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision/src/models.rs"),
    ));
    let service = strip_comments(
        &[
            "crates/school-supervision/src/services/shared.rs",
            "crates/school-supervision/src/services/observations.rs",
            "crates/school-supervision/src/services/evaluations.rs",
        ]
        .into_iter()
        .map(|path| read_source(manifest_dir().join(path)))
        .collect::<String>(),
    );

    for expected in [
        "patch(handlers::update_observation)",
        "put(handlers::replace_observation_evaluators)",
        "post(handlers::cancel_observation)",
    ] {
        assert!(
            routes.contains(expected),
            "missing supervision observation detail route/action {expected}"
        );
    }

    for expected in [
        "UpdateSupervisionObservationRequest",
        "ReplaceObservationEvaluatorsRequest",
        "CancelObservationRequest",
        "SupervisionAction",
        "pub actions: Vec<SupervisionAction>",
    ] {
        assert!(
            models.contains(expected),
            "missing supervision observation detail DTO {expected}"
        );
    }

    for expected in [
        "manager_can_edit_observation",
        "replace_observation_evaluators",
        "cancel_observation",
        "normalize_evaluator_replacement",
        "load_observation_actions",
    ] {
        assert!(
            service.contains(expected),
            "missing supervision observation detail service helper {expected}"
        );
    }
}

#[test]
fn teaching_supervision_services_use_bulk_mutations_for_multi_row_writes() {
    let service = strip_comments(
        &[
            "crates/school-supervision/src/services/templates.rs",
            "crates/school-supervision/src/services/evaluations.rs",
        ]
        .into_iter()
        .map(|path| read_source(manifest_dir().join(path)))
        .collect::<String>(),
    );

    for expected in [
        "build_template_section_bulk_rows",
        "bulk_insert_template_sections",
        "bulk_insert_template_items",
        "load_evaluation_item_specs",
        "bulk_upsert_evaluation_responses",
        "dedupe_evaluation_responses",
    ] {
        assert!(
            service.contains(expected),
            "supervision service should keep multi-row mutation helper {expected}"
        );
    }

    assert!(
        !service.contains("for response in input.responses"),
        "supervision evaluation responses should not be saved one database call per response"
    );
}

#[test]
fn mutation_performance_foundation_services_use_bulk_helpers() {
    let checked = [
        (
            "crates/school-admission/src/services/score_service.rs",
            [
                "upsert_application_scores",
                "score_entries_to_bulk_rows",
                "bulk_update_scores",
            ]
            .as_slice(),
            ["for entry in scores"].as_slice(),
        ),
        (
            "crates/school-admission/src/services/exam_room_service.rs",
            ["insert_exam_seat_assignments"].as_slice(),
            [
                "for (app_id, rid, seat, eid) in &new_assignments",
                "for (app_id, rid, seat, eid) in &assignments",
            ]
            .as_slice(),
        ),
        (
            "crates/school-admission/src/services/application_service.rs",
            [
                "student_id_assignment_rows",
                "bulk_update_assigned_student_ids",
            ]
            .as_slice(),
            ["for student in &students"].as_slice(),
        ),
        (
            "crates/school-navigation/src/services/menu_service.rs",
            ["reorder_menu_groups"].as_slice(),
            ["for (id, display_order) in &groups"].as_slice(),
        ),
        (
            "crates/school-supervision/src/services/evaluations.rs",
            ["insert_supervision_evaluators"].as_slice(),
            ["for evaluator in input.evaluators"].as_slice(),
        ),
        (
            "crates/school-supervision/src/services/cycles.rs",
            ["Failed to insert supervision cycle targets"].as_slice(),
            ["Failed to insert supervision cycle target:"].as_slice(),
        ),
        (
            "crates/school-supervision/src/services/templates.rs",
            ["Failed to insert supervision template steps"].as_slice(),
            ["Failed to insert supervision template step:"].as_slice(),
        ),
        (
            "crates/school-staff/src/services/organization_permission_service.rs",
            ["bulk_insert_organization_permission_grants"].as_slice(),
            ["for grant in unique_permission_grants"].as_slice(),
        ),
        (
            "crates/school-staff/src/services/role_service.rs",
            ["insert_role_permissions"].as_slice(),
            ["for perm_id in perm_ids"].as_slice(),
        ),
        (
            "crates/school-staff/src/services/staff_service.rs",
            [
                "insert_user_roles",
                "insert_organization_memberships",
                "organization_assignments_to_bulk_rows",
            ]
            .as_slice(),
            [
                "for role_id in &payload.role_ids",
                "for role_id in role_ids",
                "for assignment in organization_assignments",
            ]
            .as_slice(),
        ),
        (
            "crates/school-workflow/src/work.rs",
            ["insert_work_item_assignees"].as_slice(),
            ["for assignee in assignees"].as_slice(),
        ),
    ];

    for (path, required_helpers, rejected_patterns) in checked {
        let source = strip_comments(&read_source(manifest_dir().join(path)));
        for helper in required_helpers {
            assert!(
                source.contains(helper),
                "{path}: missing bulk mutation helper {helper}"
            );
        }
        for pattern in rejected_patterns {
            assert!(
                !source.contains(pattern),
                "{path}: replace per-row mutation loop `{pattern}` with a bulk helper"
            );
        }
    }
}

#[test]
fn internal_api_secrets_use_constant_time_comparison_and_caller_headers() {
    let checked_files = [
        repo_root().join("backend-school/src/middleware/internal_auth.rs"),
        repo_root().join("backend-admin/src/handlers/internal.rs"),
    ];

    for file in checked_files {
        let source = read_source(&file);
        assert!(
            source.contains("ConstantTimeEq"),
            "{} must use ConstantTimeEq",
            repo_relative(&file)
        );
        assert!(
            source.contains("X-Internal-Caller"),
            "{} must use X-Internal-Caller",
            repo_relative(&file)
        );
        assert!(
            source.contains("INTERNAL_API_SECRET_"),
            "{} must support caller-specific secrets",
            repo_relative(&file)
        );
        assert!(
            !source.contains("!= internal_secret"),
            "{} must not use naive secret comparison",
            repo_relative(&file)
        );
        assert!(
            !source.contains("== internal_secret"),
            "{} must not use naive secret comparison",
            repo_relative(&file)
        );
    }

    let backend_school_client =
        read_source(repo_root().join("backend-school/crates/school-tenancy/src/admin_client.rs"));
    let backend_admin_client =
        read_source(repo_root().join("backend-admin/src/clients/backend_school_client.rs"));

    assert!(backend_school_client.contains("X-Internal-Caller"));
    assert!(backend_school_client.contains("backend-school"));
    assert!(backend_admin_client.contains("X-Internal-Caller"));
    assert!(backend_admin_client.contains("backend-admin"));
}

#[test]
fn module_handlers_resolve_tenant_pools_through_the_central_resolver() {
    let mut violations = Vec::new();
    let pool_manager_get_pool =
        Regex::new(r"\.pool_manager\s*\.get_pool\s*\(").expect("valid regex");

    for file in module_rs_files() {
        let source = read_source(&file);
        let file_name = relative(&file);

        if source.contains("get_school_database_url") {
            violations.push(format!(
                "{file_name}: use utils::tenant resolver instead of get_school_database_url"
            ));
        }

        if source.contains("PgPool::connect(") {
            violations.push(format!(
                "{file_name}: use AppState PoolManager via utils::tenant resolver"
            ));
        }

        if file_name == "crates/school-attendance/src/runtime.rs" {
            // Background work reacquires through the central directory/manager;
            // dormant schedule registrations retain no pool or credentials.
            let registration = extract_braced_block(&source, "struct Registration", false);
            for forbidden in ["PgPool", "TenantPool", "database_url", "SchoolDatabaseInfo"] {
                assert!(!registration.contains(forbidden));
            }
            let runtime = extract_braced_block(&source, "pub async fn start", false);
            let work = extract_braced_block(&runtime, "for (tenant, mut r) in work", false);
            assert!(work.contains("get_school_database_info(&tenant)"));
            assert!(work.contains("background_turns()"));
            assert!(work.contains("TenantJobKind::AttendanceMaintenance"));
            let pool = work
                .find(".get_pool(&school.database_url, &tenant)")
                .unwrap();
            let run = work
                .find("run(&tenant, &mut r, &operation_pool, state.behavior)")
                .unwrap();
            assert!(pool < run);
            assert!(!work[..run].contains("drop(operation_pool)"));
            assert!(!work.contains("spawn("));
        } else if file_name == "crates/school-notifications/src/runtime.rs" {
            let runtime = extract_braced_block(&source, "pub async fn start", false);
            assert!(runtime.contains("BTreeMap<String, TenantSchedule>"));
            let schedule = extract_braced_block(&source, "struct TenantSchedule", false);
            for forbidden in ["PgPool", "TenantPool", "database_url", "SchoolDatabaseInfo"] {
                assert!(!schedule.contains(forbidden));
            }
            assert!(schedule.contains("pending: bool"));
            assert!(schedule.contains("next_probe: tokio::time::Instant"));
            assert!(runtime.contains(".buffer_unordered(limit)"));
            assert!(runtime.contains("deliver_managed_tenant_batch"));
            let managed =
                extract_braced_block(&source, "async fn deliver_managed_with_transport", false);
            assert!(managed.contains("background_turns()"));
            assert!(managed.contains("TenantJobKind::NotificationDispatch"));
            assert!(managed.contains("deliver_database_batch"));
            let access = extract_braced_block(&source, "impl DeliveryDatabase", false);
            assert!(access.contains("resolve_database_work(tenant)"));
            assert!(access.contains("pool_for_resolved_work("));
            assert!(!access.contains("get_school_database_info("));
            let phase = extract_braced_block(&source, "async fn resolved_phase", false);
            assert!(
                phase.find("access.resolve(tenant).await?").unwrap()
                    < phase.find("admitted(turn").unwrap()
            );
            assert!(phase.contains("access.pool(resolved.as_ref(), expected)"));
            let batch = extract_braced_block(&source, "async fn deliver_database_batch", false);
            assert!(batch.matches("resolved_phase(").count() >= 4);
            // Inbox-first cutover: consumption commits before independent SSE/Push.
            assert!(batch.contains("dispatch::consume"));
            assert!(
                batch.find("dispatch::consume").unwrap() < batch.find("publisher.publish").unwrap()
            );
            assert!(
                batch.find("publisher.publish").unwrap()
                    < batch.find("NotificationService::prepare_stored").unwrap()
            );
            assert!(batch.contains("NotificationService::prepare_stored"));
            assert!(batch.contains(".deliver(&publisher, pending.recipient_id, prepared)"));
            assert!(batch.contains("NotificationService::complete_delivery"));
            assert!(!source.contains("DELIVERY_ITEM_TIMEOUT"));
            assert!(!source.contains("dispatch::claim"));
            assert!(!batch.contains("spawn("));
            let publisher = read_source(
                repo_root().join("backend-school/crates/school-notifications/src/publisher.rs"),
            );
            let prepared = extract_braced_block(&publisher, "struct PreparedNotification", false);
            for forbidden in ["PgPool", "TenantPool", "Transaction", "Semaphore"] {
                assert!(!prepared.contains(forbidden));
            }
        } else if file_name != "src/system/handlers/migration.rs"
            && pool_manager_get_pool.is_match(&source)
        {
            violations.push(format!(
                "{file_name}: use utils::tenant resolver instead of pool_manager.get_pool"
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn backend_school_registers_separate_liveness_and_readiness_routes() {
    let main = read_source(repo_root().join("backend-school/src/main.rs"));
    let app = read_source(repo_root().join("backend-school/src/app.rs"));
    let health = read_source(repo_root().join("backend-school/src/system/handlers/health.rs"));
    let health_route = Regex::new(r#"\.route\(\s*"/health","#).expect("valid health regex");
    let ready_route = Regex::new(r#"\.route\(\s*"/ready","#).expect("valid ready regex");

    assert!(health_route.is_match(&app));
    assert!(ready_route.is_match(&app));
    assert!(app.contains("handlers::health::health_check"));
    assert!(app.contains("handlers::health::readiness_check"));
    assert!(main.contains("GET  /ready"));
    assert!(health.contains("state.admin_client.check_readiness()"));
    assert!(health.contains("state.file_platform.check_readiness()"));
    assert!(!health.contains("get_pool("));
    assert!(!health.contains("PgPool"));
}

#[test]
fn school_session_runtime_is_deployment_owned() {
    let main = read_source(repo_root().join("backend-school/src/main.rs"));
    let session_config = main
        .find("school_auth::config::SessionConfig::from_env()")
        .expect("backend-school must initialize session configuration");
    let app = main
        .find("app::build_app(state.clone())")
        .expect("backend-school must build the application");
    assert!(session_config < app);

    for file in ["compose.local.yml", "podman-compose.yml"] {
        let compose = read_source(repo_root().join(file));
        let admin_start = compose
            .find("  backend-admin:")
            .expect("compose must define backend-admin");
        let school_start = compose
            .find("  backend-school:")
            .expect("compose must define backend-school");
        let school_end = compose[school_start..]
            .find("\n  clamd:")
            .map(|offset| school_start + offset)
            .expect("compose must define clamd after backend-school");
        let admin = &compose[admin_start..school_start];
        let school = &compose[school_start..school_end];

        assert!(admin.contains("DATABASE_URL"));
        assert!(admin.contains("${BASE_DOMAIN"));
        assert!(!admin.contains("JWT_SECRET"));
        assert!(!admin.contains("${SCHOOL_ROLLBACK_JWT_SECRET"));
        assert!(!school.contains("JWT_SECRET"));
        assert!(!school.contains("${JWT_SECRET"));
        assert!(school.contains("${SESSION_HMAC_KEY"));
        assert!(school.contains("${BASE_DOMAIN"));
        assert!(school.contains("TRUSTED_PROXY_CIDRS"));
        assert!(school.contains("SCHOOL_ALLOWED_DEV_ORIGINS"));
    }
}

#[test]
fn recurring_healthchecks_use_liveness_while_deployment_and_smoke_use_readiness() {
    let local_compose = read_source(repo_root().join("compose.local.yml"));
    let podman_compose = read_source(repo_root().join("podman-compose.yml"));
    let school_deploy = [
        read_source(repo_root().join(".github/workflows/deploy-school-release.yml")),
        read_source(repo_root().join("scripts/lib/pipeline-remote/school-deploy-backend.sh")),
        read_source(repo_root().join("scripts/lib/pipeline-remote/school-verify-release.sh")),
    ]
    .join("\n");
    let admin_deploy = read_source(repo_root().join("scripts/lib/pipeline-remote/admin-deploy.sh"));
    let smoke = read_source(repo_root().join("scripts/smoke_test.sh"));

    for compose in [&local_compose, &podman_compose] {
        assert!(compose.contains("http://localhost:8080/health"));
        assert!(compose.contains("http://localhost:8081/health"));
        assert!(!compose.contains("http://localhost:8080/ready"));
        assert!(!compose.contains("http://localhost:8081/ready"));
        assert!(compose.contains("BACKEND_ADMIN_REQUEST_TIMEOUT_MS"));
        assert!(compose.contains("BACKEND_ADMIN_RETRY_MAX_ATTEMPTS"));
        assert!(compose.contains("BACKEND_ADMIN_RETRY_BASE_DELAY_MS"));
        assert!(compose.contains("docker.io/clamav/clamav-debian:1.5.3"));
    }
    assert!(!repo_root().join("docker-compose.yml").exists());
    assert!(school_deploy.contains("docker.io/amazon/aws-cli:2.36.9"));
    assert!(school_deploy.contains("docker.io/clamav/clamav-debian:1.5.3"));
    assert!(!repo_root()
        .join("backend-school/docker-compose.yml")
        .exists());
    assert!(!school_deploy.contains("list-buckets"));
    assert!(school_deploy.contains(r#"r2_cli s3api head-bucket --bucket "$public_bucket""#));
    assert!(school_deploy.contains(r#"r2_cli s3api head-bucket --bucket "$private_bucket""#));
    let cors_helper = read_source(repo_root().join("scripts/reconcile_r2_cors.sh"));
    assert!(cors_helper.contains("put-bucket-cors"));
    assert!(cors_helper.contains("get-bucket-cors"));
    assert!(school_deploy.contains("schoolorbit_reconcile_r2_cors"));
    assert!(school_deploy.contains(r#"private_cors_origin="https://*.${base_domain}""#));
    assert!(school_deploy.contains(r#"AllowedMethods:["GET","HEAD"]"#));
    assert!(school_deploy
        .contains(r#"podman-compose -f "${runtime_compose}.next" --dry-run up -d backend-school"#));
    assert!(school_deploy
        .contains(r#"podman-compose -f "$runtime_compose" --dry-run up -d clamd backend-school"#));
    assert!(school_deploy.contains("http://127.0.0.1:8081/ready"));
    assert!(admin_deploy.contains("http://127.0.0.1:8080/ready"));
    assert!(school_deploy.contains(r#"--resolve "${school_host}:443:127.0.0.1""#));
    assert!(admin_deploy.contains(r#"--resolve "${admin_host}:443:127.0.0.1""#));
    for deploy in [&school_deploy, &admin_deploy] {
        assert!(!deploy.contains("cloudflare-origin-rsa-root.pem"));
        assert!(!deploy.contains("CURL_CA_BUNDLE"));
        assert!(!deploy.contains("--cacert"));
        assert!(!deploy.contains("--insecure"));
    }
    assert!(school_deploy.contains("seq 1 36"));
    assert!(admin_deploy.contains("seq 1 12"));
    assert!(school_deploy.contains("timeout 180 bash -c"));
    assert!(admin_deploy.contains("timeout 180 bash -c"));
    assert!(school_deploy.contains("BACKEND_SCHOOL_URL: ${{ vars.BACKEND_SCHOOL_URL }}"));
    assert!(school_deploy.contains("127.0.0.1:18081:127.0.0.1:8081"));
    assert!(school_deploy.contains("http://127.0.0.1:18081/health"));
    assert!(school_deploy.contains(r#".filePlatform == "ready""#));
    assert!(smoke.contains("$SMOKE_ADMIN_API_URL/ready"));
    assert!(smoke.contains("$SMOKE_API_URL/ready"));
}

#[test]
fn scheduled_jobs_use_explicit_bangkok_timezone() {
    let main = read_source(&repo_root().join("backend-school/src/main.rs"));
    let scheduling = read_source(&repo_root().join("backend-school/src/scheduling.rs"));

    assert!(!main.contains("Job::new_async("));
    assert!(scheduling.contains("Job::new_async_tz"));
    assert!(scheduling.contains("chrono_tz::Asia::Bangkok"));
    assert!(scheduling.contains("0 0 * * * *"));
    assert!(!scheduling.contains("0 */5 * * * *"));
}

fn scheduler_pool_access_is_non_migrating(source: &str) -> bool {
    let structural = lexical_mask(source, false).structural;
    let normalized: String = structural.chars().filter(|c| !c.is_whitespace()).collect();
    normalized.contains(".get_pool_without_migrations(") && !normalized.contains(".get_pool(")
}

fn scheduler_pool_owners() -> [&'static str; 3] {
    [
        "backend-school/crates/school-tenancy/src/admin_client.rs",
        "backend-school/crates/school-calendar/src/delivery/reminders.rs",
        "backend-school/crates/school-auth/src/retention.rs",
    ]
}

#[test]
fn scheduled_jobs_never_trigger_lazy_tenant_migrations() {
    let main = read_source(repo_root().join("backend-school/src/main.rs"));
    assert!(main.contains("services::cleaner::reconcile_all_tenants("));
    let cleaner = read_source(repo_root().join("backend-school/src/services/cleaner.rs"));
    let phase = extract_braced_block(&cleaner, "async fn database_phase", false);
    assert!(
        phase.find("access.resolve(tenant).await?").unwrap() < phase.find("turn.run(").unwrap()
    );
    let access = extract_braced_block(&cleaner, "impl FileDatabase", false);
    assert!(access.contains("pool_for_resolved_work("));
    let client = read_source(workspace_crate_dir("school-tenancy").join("src/admin_client.rs"));
    let pool = extract_braced_block(&client, "pub async fn pool_for_resolved_work", false);
    assert_eq!(pool.matches("validate_work(work, expected)").count(), 2);
    assert!(
        !pool.contains("resolve_database_work(") && !pool.contains("get_school_database_info(")
    );
    for owner in scheduler_pool_owners() {
        let source = read_source(repo_root().join(owner));
        assert!(
            scheduler_pool_access_is_non_migrating(&source),
            "{owner} must acquire runtime pools without lazy migrations"
        );
    }
}

#[test]
fn scheduler_pool_guard_rejects_lazy_provider_mutation_in_every_owner() {
    for owner in scheduler_pool_owners() {
        let source = read_source(repo_root().join(owner));
        let mutated = source.replacen("get_pool_without_migrations", "get_pool", 1);
        assert_ne!(
            mutated, source,
            "{owner} fixture must mutate a real provider call"
        );
        assert!(
            !scheduler_pool_access_is_non_migrating(&mutated),
            "{owner} must refuse a lazy migration provider"
        );
    }
    let renamed_and_spaced = r#"
        // manager.get_pool(&obsolete_name, &school.subdomain)
        let diagnostic = ".get_pool(&not_a_call, tenant)";
        manager . get_pool_without_migrations (
            runtime_url, current_tenant
        ).await
    "#;
    assert!(scheduler_pool_access_is_non_migrating(renamed_and_spaced));
    assert!(!scheduler_pool_access_is_non_migrating(
        "manager . get_pool_without_migrations(url, tenant).await; manager . get_pool (url, tenant).await;"
    ));
}

#[test]
fn coordinated_school_release_keeps_maintenance_until_acceptance() {
    let child = read_source(repo_root().join(".github/workflows/deploy-school-release.yml"));
    let parent = read_source(repo_root().join(".github/workflows/release.yml"));
    let maintenance = read_source(repo_root().join("scripts/lib/pipeline-remote/maintenance.sh"));
    let deploy =
        read_source(repo_root().join("scripts/lib/pipeline-remote/school-deploy-backend.sh"))
            .replace(r#"\""#, "\"");
    let acceptance = child
        .split_once("\n  accept-release:\n")
        .expect("School acceptance job")
        .1;
    let next_job = Regex::new(r"(?m)^  [A-Za-z0-9_-]+:\s*$").unwrap();
    let acceptance = &acceptance[..next_job
        .find(acceptance)
        .map_or(acceptance.len(), |job| job.start())];
    let steps: Vec<_> = acceptance.split("\n      - name: ").collect();
    assert!(steps[0].contains("    if: always()"));
    let gate = steps
        .get(1)
        .expect("acceptance prerequisites must run first");
    assert!(gate.starts_with("Require successful selected School release prerequisites\n"));
    assert!(gate.contains("id: release-gate"));
    assert!(gate.contains("set -euo pipefail"));
    assert!(gate.contains("test \"$CI_RESULT\" = success"));
    for binding in [
        "CI_RESULT: ${{ needs.verify-release-ci.result }}",
        "NEEDS_FRONTEND: ${{ needs.verify-release-ci.outputs.needs_frontend }}",
        "DISCOVERY_RESULT: ${{ needs.discover-schools.result }}",
        "STAGE_RESULT: ${{ needs.stage-frontends.result }}",
        "FRONTEND_RESULT: ${{ needs.promote-frontends.result }}",
    ] {
        assert!(
            gate.contains(binding),
            "missing prerequisite binding: {binding}"
        );
    }
    let selected_frontend = gate
        .split_once("if [ \"$NEEDS_FRONTEND\" = true ]; then")
        .expect("frontend acceptance must follow the selected scope")
        .1
        .split("\n          fi")
        .next()
        .unwrap();
    for result in ["DISCOVERY_RESULT", "STAGE_RESULT", "FRONTEND_RESULT"] {
        assert!(selected_frontend.contains(&format!("test \"${result}\" = success")));
    }
    assert!(!gate.contains("secrets."));
    assert!(!acceptance.contains("continue-on-error:"));
    let verification = steps
        .iter()
        .skip(2)
        .find(|step| {
            step.starts_with("Verify School release while public maintenance remains active\n")
        })
        .expect("private verification must follow the prerequisite gate");
    assert!(verification.contains("if: steps.release-gate.outcome == 'success' && needs.verify-release-ci.outputs.needs_backend == 'true'"));
    assert!(verification.contains("uses: appleboy/ssh-action@"));
    assert!(verification.contains("secrets.SMOKE_PASSWORD"));
    let summary = steps.last().expect("acceptance outcome summary");
    assert!(summary.starts_with("Report bounded release outcome\n"));
    assert!(summary.contains("if: always()"));
    assert!(summary.contains("ACCEPT_RESULT: ${{ job.status }}"));
    assert!(parent.contains("needs.school.result == 'success'"));
    assert!(parent.contains("Verify proxy smoke then leave maintenance"));
    assert!(maintenance.contains("Public release readiness failed; maintenance restored"));
    assert!(maintenance.contains("SMOKE_RELEASE_PROBE_TOKEN"));
    assert!(deploy.contains(".academicCoreCutover.migrationVersion == 45"));
    assert!(deploy.contains(".academicCoreCutover.status == \"cleanupCompleted\""));
    assert!(deploy.contains(".academicCoreCutover.passed == true"));
    assert!(deploy.contains("all(.academicCoreCutover.checks[]; .passed == true)"));
    assert!(!deploy.contains("academic_core_phase_a_reconcile"));
    assert!(!deploy.contains("ACADEMIC_CORE_PHASE_A_RECONCILE"));
    assert!(!deploy.contains("/internal/academic-core/reconcile-all"));
}

#[test]
fn academic_core_smoke_is_private_authenticated_read_only_and_precedes_go_live() {
    let deploy = [
        read_source(repo_root().join(".github/workflows/deploy-school-release.yml")),
        read_source(repo_root().join("scripts/lib/pipeline-remote/school-verify-academic.sh")),
    ]
    .join("\n");
    let release = read_source(repo_root().join(".github/workflows/release.yml"));
    let maintenance = read_source(repo_root().join("scripts/lib/pipeline-remote/maintenance.sh"));
    let smoke = read_source(repo_root().join("scripts/smoke_test.sh"));
    assert!(deploy.contains("academic_core_smoke_subdomain:"));
    assert!(deploy.contains("Validate Academic Core authenticated smoke inputs"));
    assert!(deploy.contains("Run Academic Core authenticated smoke"));
    assert!(deploy.contains("SMOKE_USERNAME: ${{ secrets.SMOKE_USERNAME }}"));
    assert!(deploy.contains("SMOKE_PASSWORD: ${{ secrets.SMOKE_PASSWORD }}"));
    assert!(deploy.contains("SMOKE_API_URL=http://localhost:8081"));
    assert!(deploy.contains("SMOKE_ACADEMIC_CONTEXT=true"));
    assert!(deploy.contains("SMOKE_DIRECT_BACKEND=true"));
    assert!(maintenance.contains("restore_maintenance"));
    assert!(
        release.find("needs.school.result == 'success'").unwrap()
            < release
                .find("Verify proxy smoke then leave maintenance")
                .unwrap(),
        "all School checks must gate opening the public proxy"
    );
    assert!(smoke.contains("SMOKE_DIRECT_BACKEND"));
    assert!(smoke.contains("expect_cors_header"));
    assert!(smoke.contains(r#"if [[ $SMOKE_DIRECT_BACKEND == false ]]; then"#));
    assert!(smoke.contains("if years and not selected_year_ids:"));
    assert!(smoke.contains("if terms and not selected_term_rows:"));
    assert!(smoke.contains(r#"handle.writelines(f"{year_id}\n" for year_id in selected_year_ids)"#));
    assert!(!smoke.contains("if not selected_year_ids or not selected_term_rows:"));

    let academic_start = smoke
        .find("# Academic Core maintenance read-only smoke start")
        .expect("academic smoke start marker");
    let academic_end = smoke
        .find("# Academic Core maintenance read-only smoke end")
        .expect("academic smoke end marker");
    let academic_smoke = &smoke[academic_start..academic_end];

    for path in [
        "/api/academic/context/options",
        "/api/academic/years",
        "/api/academic/terms?academicYearId=",
        "/api/academic/offerings?academicTermId=",
        "/api/academic/assessments/plans?academicTermId=",
        "/api/academic/timetable?academicTermId=",
        "/api/academic/timetable-blocks/workspace?academicYearId=",
        "/api/academic/exam-schedules?academicTermId=",
        "/api/supervision/cycles?academicYearId=",
        "/api/supervision/observations?academicYearId=",
        "/api/admission/rounds?academicYearId=",
        "/api/staff/dashboard?academicYearId=",
    ] {
        assert!(
            academic_smoke.contains(path),
            "missing read-only smoke path: {path}"
        );
    }
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        assert!(
            !academic_smoke.contains(&format!(" {method} ")),
            "academic smoke must not use {method}"
        );
    }
}

#[test]
fn learning_group_teacher_endpoint_accepts_a_typed_put_body() {
    let routes =
        read_source(manifest_dir().join("crates/school-academic-delivery-http/src/delivery.rs"));
    let handlers = read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    );
    let models = read_source(manifest_dir().join("crates/school-academic-delivery/src/models.rs"));

    assert!(routes.contains("\"/learning-groups/{id}/teachers\""));
    assert!(routes.contains("put(handlers::replace_group_teachers)"));
    assert!(handlers.contains("Json(request): Json<ReplaceLearningGroupTeachersRequest>"));
    assert!(models.contains("pub struct ReplaceLearningGroupTeachersRequest"));
    assert!(models.contains("pub teachers: Vec<TeacherAssignmentInput>"));
}

#[test]
fn learning_delivery_handlers_enforce_policy_and_service_boundaries() {
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    ));

    for handler_name in [
        "list_offerings",
        "create_offering",
        "update_offering",
        "update_weekly_period_target",
        "list_groups",
        "create_group",
        "replace_group_teachers",
        "apply_group_roster",
    ] {
        let body = extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(
            body.contains(
                "actor_tenant_context_from_session(&state.auth_runtime, &session).await?"
            ),
            "{handler_name} must load actor and tenant through the shared request context"
        );
        assert!(
            body.contains("learning_offering_access_policy")
                || body.contains("require_group_access"),
            "{handler_name} must authorize through the learning-offering policy"
        );
        for forbidden_db_call in ["sqlx::query", ".execute(", ".fetch_"] {
            assert!(
                !body.contains(forbidden_db_call),
                "{handler_name} must delegate database work to the service layer"
            );
        }
    }
}

#[test]
fn learning_group_team_changes_are_versioned_and_serialized() {
    let service = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/groups.rs"),
    ));

    // The structural extractor masks SQL literals. Use its balanced boundary
    // while inspecting the original block for the required SQL statements.
    let block_with_literals = |marker: &str| {
        let start = service.find(marker).unwrap();
        let length = extract_braced_block(&service, marker, false).len();
        &service[start..start + length]
    };
    let replacement = block_with_literals("pub async fn replace_teachers");
    assert!(
        replacement.contains("require_mutable_group(&group, request.row_version, false)?")
            && replacement.contains("DELETE FROM learning_group_teachers")
            && replacement.contains("INSERT INTO learning_group_teachers")
            && replacement.contains("increment_group_revision(&mut transaction, id).await?"),
        "teaching-team replacement must lock and version the canonical learning group"
    );
    let boundary = replacement.find("require_writable_term(").unwrap();
    let group_lock = replacement.find("lock_offering_then_group(").unwrap();
    let mutation = replacement
        .find("DELETE FROM learning_group_teachers")
        .unwrap();
    assert!(boundary < group_lock && group_lock < mutation);
    let ordered_lock = block_with_literals("async fn lock_offering_then_group");
    assert!(
        ordered_lock
            .find("FROM learning_offerings WHERE id = $1 FOR UPDATE")
            .unwrap()
            < ordered_lock.find("lock_group(transaction, id)").unwrap(),
        "offering locks must precede group locks"
    );
    let group_lock = block_with_literals("async fn lock_group");
    assert!(group_lock.contains("FROM learning_groups WHERE id = $1 FOR UPDATE"));
    assert!(!service.contains("classroom_courses"));
}

#[test]
fn calendar_schema_routes_and_permissions_are_registered() {
    let migration = read_source(manifest_dir().join("migrations/018_school_calendar.sql"));
    let tags_migration = read_source(manifest_dir().join("migrations/026_calendar_event_tags.sql"));
    let backend_registry =
        read_source(manifest_dir().join("crates/school-permissions/src/registry_generated.rs"));
    let frontend_registry = read_source(
        repo_root()
            .join("frontend-school")
            .join("src/lib/permissions/registry.generated.ts"),
    );
    let modules_root = read_source(manifest_dir().join("src/integration_tests.rs"));
    let main_source = read_source(manifest_dir().join("src/main.rs"));
    let app = strip_comments(&application_route_source());

    for required in [
        "CREATE TABLE calendar_categories",
        "CREATE TABLE calendar_events",
        "CREATE TABLE calendar_event_targets",
        "CREATE TABLE calendar_event_reminders",
        "days_before INTEGER NOT NULL",
        "remind_on DATE NOT NULL",
        "CONSTRAINT calendar_event_targets_single_scope CHECK (grade_level_id IS NULL OR class_room_id IS NULL)",
        "CREATE UNIQUE INDEX idx_calendar_event_targets_unique_global",
        "ON calendar_event_targets (event_id, audience_type)",
        "WHERE grade_level_id IS NULL AND class_room_id IS NULL",
        "CREATE UNIQUE INDEX idx_calendar_event_targets_unique_grade",
        "ON calendar_event_targets (event_id, audience_type, grade_level_id)",
        "WHERE grade_level_id IS NOT NULL AND class_room_id IS NULL",
        "CREATE UNIQUE INDEX idx_calendar_event_targets_unique_class",
        "ON calendar_event_targets (event_id, audience_type, class_room_id)",
        "WHERE class_room_id IS NOT NULL AND grade_level_id IS NULL",
        "CREATE TRIGGER update_calendar_event_targets_updated_at",
        "CREATE TRIGGER update_calendar_event_reminders_updated_at",
        "calendar.read.school",
        "calendar.manage.school",
    ] {
        assert!(
            migration.contains(required),
            "calendar migration must contain `{required}`"
        );
    }

    for source in [&backend_registry, &frontend_registry] {
        assert!(source.contains("calendar.read.school"));
        assert!(source.contains("calendar.manage.school"));
    }

    assert!(modules_root.contains("pub mod calendar;"));
    assert!(app.contains("\"/api/calendar\""));
    assert!(app.contains("school_calendar_http::routes::management_routes()"));
    assert!(app.contains("\"/api/me/calendar/events\""));
    assert!(app.contains("\"/api/parent/students/{student_id}/calendar/events\""));
    assert!(app.contains("\"/api/public/calendar/events\""));
    assert!(main_source.contains("process_due_calendar_reminders_for_all_tenants"));

    for required in [
        "CREATE TABLE calendar_tags",
        "CREATE TABLE calendar_event_tags",
        "REFERENCES calendar_events(id) ON DELETE CASCADE",
        "REFERENCES calendar_tags(id) ON DELETE CASCADE",
        "PRIMARY KEY (event_id, tag_id)",
        "idx_calendar_tags_name_unique",
    ] {
        assert!(
            tags_migration.contains(required),
            "calendar tags migration must contain `{required}`"
        );
    }

    assert!(migration.contains("REFERENCES calendar_categories(id) ON DELETE SET NULL"));
}

#[test]
fn calendar_handlers_stay_thin_and_services_own_sql() {
    let models = strip_comments(&read_source(
        workspace_crate_dir("school-calendar").join("src/models.rs"),
    ));
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-calendar-http/src/handlers.rs"),
    ));
    let services = strip_comments(
        &[
            "crates/school-calendar/src/delivery.rs",
            "crates/school-calendar/src/services/categories_and_tags.rs",
            "crates/school-calendar/src/services/events.rs",
            "crates/school-calendar/src/delivery/notifications.rs",
            "crates/school-calendar/src/delivery/reminders.rs",
            "crates/school-calendar/src/services/shared.rs",
            "crates/school-calendar/src/services/visibility.rs",
        ]
        .into_iter()
        .map(|path| read_source(manifest_dir().join(path)))
        .collect::<Vec<_>>()
        .join("\n"),
    );
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-calendar-http/src/routes.rs"),
    ));
    let parent_handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-students-http/src/handlers/parents.rs"),
    ));
    let parent_services = strip_comments(&read_source(
        manifest_dir().join("crates/school-students/src/parents/services.rs"),
    ));

    assert!(handlers
        .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
    assert!(handlers.contains("codes::CALENDAR_READ_SCHOOL"));
    assert!(handlers.contains("codes::CALENDAR_MANAGE_SCHOOL"));
    assert!(!handlers.contains("sqlx::query"));
    assert!(!handlers.contains(".fetch_"));
    assert!(!handlers.contains(".execute("));
    assert!(!handlers.contains(".begin("));
    assert!(!handlers.contains("QueryBuilder"));
    assert!(!handlers.contains("PgPool"));
    assert!(models.contains("pub struct CalendarPublicEvent"));
    assert!(services.contains("Result<Vec<CalendarPublicEvent>, AppError>"));
    assert!(services.contains("school_database::DbSession::new"));
    assert!(services.contains("CalendarEvent"));
    assert!(services.contains("resolve_event_recipient_user_ids"));
    assert!(services.contains("process_due_reminders"));
    assert!(services.contains("DELETE FROM calendar_categories WHERE id = $1"));
    assert!(services.contains("DELETE FROM calendar_tags WHERE id = $1"));
    assert!(services.contains("replace_event_tags"));
    assert!(routes.contains("\"/tags\""));
    assert!(routes.contains("\"/tags/{id}\""));
    assert!(parent_handlers.contains("get_child_calendar_events"));
    assert!(!parent_handlers.contains("sqlx::query"));
    assert!(!parent_handlers.contains(".fetch_"));
    assert!(!parent_handlers.contains(".execute("));
    assert!(!parent_handlers.contains(".begin("));
    assert!(!parent_handlers.contains("QueryBuilder"));
    assert!(!parent_handlers.contains("PgPool"));
    assert!(parent_services.contains("JOIN users u ON u.id = student_parents.student_user_id"));
    assert!(parent_services.contains("u.user_type = 'student'"));
    assert!(parent_services.contains("u.status = 'active'"));
}

#[test]
fn question_bank_authorization_lives_in_policy_and_supports_team_teaching() {
    let policy = strip_comments(&read_source(
        workspace_crate_dir("school-question-bank").join("src/access_policy.rs"),
    ));
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-question-bank-http/src/handlers.rs"),
    ));
    let services = strip_comments(&read_source(
        workspace_crate_dir("school-question-bank").join("src/services.rs"),
    ));

    assert!(handlers.contains("question_bank_access_policy::resolve_access"));
    assert!(services.contains("question_bank_access_policy::require_question_read_access"));
    assert!(services.contains("question_bank_access_policy::require_question_manage_access"));
    assert!(services.contains("question_bank_access_policy::require_subject_create_access"));
    assert!(policy.contains("FROM course_offering_details"));
    assert!(policy.contains("JOIN learning_groups"));
    assert!(policy.contains("JOIN learning_group_teachers"));
    assert!(policy.contains("detail.subject_id = $1"));
    assert!(policy.contains("teacher.teacher_id = $2"));
    assert!(!policy.contains("classroom_course_instructors"));
    assert!(!handlers.contains("actor.has_permission("));
    assert!(!handlers.contains("actor.require_permission("));
    assert!(!services.contains("actor.has_permission("));
    assert!(!services.contains("actor.require_permission("));
}

#[test]
fn question_bank_subject_contract_and_temporary_file_lifecycle_are_explicit() {
    let migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("024_question_bank_subject_contract_and_search.sql"),
    );
    let registry = strip_comments(&read_source(
        workspace_crate_dir("school-file-platform").join("src/purpose_registry.rs"),
    ));
    let repository = strip_comments(&read_source(
        workspace_crate_dir("school-file-platform").join("src/repository.rs"),
    ));
    let cleaner = strip_comments(&read_source(manifest_dir().join("src/services/cleaner.rs")));
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-question-bank-http/src/routes.rs"),
    ));

    assert!(migration.contains("CHECK (subject_id IS NOT NULL) NOT VALID"));
    assert!(migration.contains("academic_question_bank_questions_subject_id_fkey"));
    assert!(migration.contains("ON DELETE RESTRICT"));
    assert!(routes.contains(".route(\"/options\", get(handlers::list_options))"));
    assert!(registry.contains("FilePurpose::QuestionBankImage"));
    assert!(registry.contains("retention_class: RetentionClass::Temporary"));
    assert!(repository.contains("INTERVAL '24 hours'"));
    assert!(cleaner.contains("request_expired_file_deletions"));
    assert!(cleaner.contains("retention_class = 'temporary'"));
}

#[test]
fn question_bank_rich_content_is_versioned_typed_and_searchable() {
    let migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("025_question_bank_rich_document.sql"),
    );
    let models = strip_comments(&read_source(
        workspace_crate_dir("school-question-bank").join("src/models.rs"),
    ));
    let services = strip_comments(&read_source(
        workspace_crate_dir("school-question-bank").join("src/services.rs"),
    ));

    assert!(models.contains("pub struct RichContent"));
    assert!(models.contains("pub schema_version: u16"));
    assert!(models.contains("pub document: RichDocument"));
    assert!(models.contains("pub stem_content: Json<RichContent>"));
    assert!(models.contains("pub content: Json<RichContent>"));
    assert!(!models.contains("serde_json::Value"));
    assert!(migration.contains("ADD COLUMN search_text TEXT NOT NULL"));
    assert!(migration.contains("idx_question_bank_questions_search_trgm"));
    assert!(services.contains("q.search_text ILIKE"));
    assert!(!services.contains("q.stem_content::text ILIKE"));
}

#[test]
fn role_and_organization_system_flags_are_migration_owned() {
    let migration = read_source(
        manifest_dir()
            .join("migrations")
            .join("027_role_organization_system_flags.sql"),
    );
    let normalized = migration.split_whitespace().collect::<Vec<_>>().join(" ");

    assert!(normalized.contains("ALTER TABLE roles ADD COLUMN is_system"));
    assert!(normalized.contains("ALTER TABLE organization_units ADD COLUMN is_system"));
    assert!(normalized.contains("WHERE code = 'ADMIN'"));
    assert!(normalized.contains("WHERE code = 'SCHOOL'"));

    let models = read_source(manifest_dir().join("crates/school-staff/src/models.rs"));
    for response_model in ["pub struct Role {", "pub struct OrganizationUnit {"] {
        let definition = extract_braced_block(&models, response_model, false);
        assert!(
            definition.contains("pub is_system: bool"),
            "{response_model} must expose the protected-record flag"
        );
    }

    for request_model in [
        "pub struct CreateRoleRequest {",
        "pub struct UpdateRoleRequest {",
        "pub struct CreateOrganizationUnitRequest {",
        "pub struct UpdateOrganizationUnitRequest {",
    ] {
        let definition = extract_braced_block(&models, request_model, false);
        assert!(
            !definition.contains("is_system"),
            "{request_model} must not allow clients to change the protected-record flag"
        );
    }
}

#[test]
fn inactive_authorization_sources_are_filtered() {
    let permissions =
        read_source(workspace_crate_dir("school-authorization").join("src/permissions.rs"));
    let normalized_permissions = permissions.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        normalized_permissions.contains("JOIN roles r ON ur.role_id = r.id AND r.is_active = true")
    );
    assert!(normalized_permissions.contains(
        "JOIN organization_units ou ON om.organization_unit_id = ou.id AND ou.is_active = true"
    ));
    assert!(normalized_permissions.contains(
        "LEFT JOIN organization_units delegated_ou ON delegated_ou.id = opd.organization_unit_id"
    ));
    assert!(normalized_permissions
        .contains("opd.organization_unit_id IS NULL OR delegated_ou.is_active = true"));

    let auth = read_source(workspace_crate_dir("school-auth").join("src/services.rs"));
    let normalized_auth = auth.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(normalized_auth.contains("AND r.is_active = true"));

    let user_roles =
        read_source(manifest_dir().join("crates/school-staff/src/services/user_role_service.rs"));
    let normalized_user_roles = user_roles.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(normalized_user_roles.contains(
        "JOIN roles r ON ur.role_id = r.id AND r.is_active = true JOIN role_permissions"
    ));

    let resource_policy = read_source(
        manifest_dir().join("crates/school-authorization/src/resource_access_policy.rs"),
    );
    assert!(
        resource_policy
            .matches("active_unit.is_active = true")
            .count()
            >= 4
    );

    let directory_query = read_source(
        manifest_dir().join("crates/school-staff/src/services/staff_directory_query.rs"),
    );
    assert!(directory_query.contains("active_actor_unit.is_active = true"));
    assert!(directory_query.contains("active_root.is_active = true"));
}

#[test]
fn auto_scheduler_backend_and_schema_are_removed_without_deleting_timetable_entries() {
    let router = academic_transport_routes_source();
    for removed in [
        "/scheduling/auto-schedule",
        "/scheduling/jobs",
        "/instructor-preferences",
        "/instructor-rooms",
        "/timetable/locked-slots",
        "/scheduling/instructors",
        "/scheduling/subjects",
        "/scheduling/settings",
        "/scheduling/classroom-courses",
        "/scheduling/rooms",
        "/scheduling/configuration",
    ] {
        assert!(
            !router.contains(removed),
            "removed auto-scheduler route must not remain: {removed}"
        );
    }

    for removed in [
        "src/modules/academic/handlers/scheduling.rs",
        "src/modules/academic/handlers/scheduling_config.rs",
        "src/modules/academic/models/scheduling.rs",
        "src/modules/academic/models/scheduling_config.rs",
        "src/modules/academic/services/scheduler.rs",
        "src/modules/academic/services/scheduler",
        "src/modules/academic/services/scheduler_data.rs",
        "src/modules/academic/services/scheduling_service.rs",
        "src/modules/academic/services/scheduling_config_service.rs",
        "src/modules/academic/services/scheduling_config_service_tests.rs",
    ] {
        assert!(
            !manifest_dir().join(removed).exists(),
            "removed auto-scheduler module must not remain: {removed}"
        );
    }

    let migration = read_source(manifest_dir().join("migrations/028_remove_auto_scheduler.sql"));
    let normalized = migration
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    assert!(normalized.contains("drop column scheduler_job_id"));
    assert!(normalized.contains("drop table timetable_scheduling_jobs"));
    assert!(!normalized.contains("delete from academic_timetable_entries"));
    assert!(!normalized.contains("truncate academic_timetable_entries"));
    assert!(!normalized.contains("drop table academic_timetable_entries"));
}

#[test]
fn file_platform_blocks_new_provider_coupling_and_locator_responses() {
    let tenant_object_prefix = Regex::new(r#"(?s)format!\s*\(\s*"school-[^"\n]*"#).unwrap();
    let response_struct = Regex::new(
        r"(?s)(?:pub\s+)?struct\s+(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*\{(?P<body>.*?)\n\}",
    )
    .unwrap();
    let response_field =
        Regex::new(r"(?m)^\s*(?:pub\s+)?(?P<name>[A-Za-z_][A-Za-z0-9_]*)\s*:").unwrap();
    let mut violations = BTreeSet::new();

    for file in backend_rs_files() {
        let file_name = relative(&file);
        if file_name == "crates/school-file-platform/src/r2_storage_provider.rs" {
            continue;
        }

        let source = strip_comments(&read_source(&file));
        if source.contains("R2Client") || source.contains("services::r2_client") {
            violations.insert(format!("{file_name}: direct R2 client use"));
        }
        if tenant_object_prefix.is_match(&source) {
            violations.insert(format!("{file_name}: constructs a tenant object prefix"));
        }

        for response in response_struct.captures_iter(&source) {
            let response_name = response.name("name").unwrap().as_str();
            let is_file_response = response_name.ends_with("Response")
                || response_name.ends_with("Data")
                || response_name.ends_with("Dto")
                || matches!(response_name, "QuestionFile" | "ApplicationDocument");
            if !is_file_response {
                continue;
            }

            let body = response.name("body").unwrap().as_str();
            for field in response_field.captures_iter(body) {
                let field_name = field.name("name").unwrap().as_str();
                let is_storage_locator = matches!(
                    field_name,
                    "storage_path" | "thumbnail_path" | "bucket" | "object_key"
                );
                let is_provider_url = field_name == "url" || field_name.ends_with("_url");
                let is_file_platform_delivery_url = file_name
                    == "crates/school-file-platform/src/http_models.rs"
                    && matches!(
                        response_name,
                        "FileDownloadGrantResponse" | "PublicFileDeliveryResponse"
                    )
                    && field_name == "url";
                if (is_storage_locator || is_provider_url) && !is_file_platform_delivery_url {
                    violations.insert(format!("{file_name}: {response_name} exposes {field_name}"));
                }
            }
        }
    }

    assert_eq!(
        violations,
        BTreeSet::new(),
        "business modules must use File Platform IDs without provider coupling or API locators"
    );
}

#[test]
fn auth_http_profile_commands_keep_file_orchestration_in_application() {
    let auth_http = workspace_crate_dir("school-auth-http");
    let manifest = read_source(auth_http.join("Cargo.toml"));
    assert!(!manifest.contains("school-file-platform"));
    let sources = list_files(auth_http.join("src"), |path| {
        path.extension().is_some_and(|extension| extension == "rs")
    })
    .into_iter()
    .map(read_source)
    .collect::<String>();
    assert!(!sources.contains("school_file_platform"));
    assert!(!sources.contains("FilePlatform"));
    assert!(!sources.contains("AppState"));

    let state = strip_comments(&read_source(auth_http.join("src/http/state.rs")));
    assert!(state.contains("pub trait ProfileUpdatePort: Send + Sync"));
    assert!(state.contains("pub profile_updates: Arc<dyn ProfileUpdatePort>"));
    assert!(state.contains("pub auth_runtime: AuthRuntime"));
    let handlers = strip_comments(&read_source(auth_http.join("src/http/handlers.rs")));
    assert!(handlers.contains("current_user_tenant_context_from_session(&session)"));
    assert!(handlers.contains(".update_profile(&pool, user_id, payload)"));

    let adapter = strip_comments(&read_source(
        manifest_dir().join("src/adapters/auth_profile.rs"),
    ));
    assert!(adapter.contains("impl ProfileUpdatePort for ApplicationAuthProfile"));
    assert!(adapter.contains("file_platform: Arc<FilePlatform>"));
    assert!(adapter.contains("\"auth-http.profile_orchestrator.update_profile\""));
    let ordered_steps = [
        "promote_ready_owned_image(&mut transaction, file_id, user_id)",
        "services::update_profile(&mut transaction, user_id, payload)",
        "transaction.commit().await?",
        "services::find_user_by_id(pool, user_id)",
        "request_deletions(self.file_platform.as_ref(), pool, [file_id])",
    ]
    .map(|step| {
        adapter
            .find(step)
            .expect("profile composition step must remain")
    });
    assert!(ordered_steps.windows(2).all(|steps| steps[0] < steps[1]));
    for forbidden in [
        "Cookie",
        "AuthenticatedSession",
        "load_actor_context",
        "get_school_database_url",
    ] {
        assert!(
            !adapter.contains(forbidden),
            "profile composition must use caller context"
        );
    }
    let projection = read_source(manifest_dir().join("src/http_state.rs"));
    assert!(projection.contains("crate::adapters::auth_profile::ApplicationAuthProfile::new("));
    assert!(!auth_http.join("src/http/profile_orchestrator.rs").exists());
}

#[test]
fn file_platform_domain_relationships_own_attachment_and_lifecycle_deletion() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/031_file_platform_domain_references.sql"),
    ));
    assert!(migration.contains("profile_image_file_id UUID REFERENCES files(id)"));
    assert!(migration.contains("image_file_id UUID REFERENCES files(id)"));

    let file_handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-files-http/src/http/handlers.rs"),
    ));
    assert!(
        file_handlers.contains("authorize_school_font_delete_guard"),
        "school-font cleanup must hold its staging authorization through lifecycle deletion"
    );

    for relative_path in [
        "crates/school-administration/src/settings/services.rs",
        "crates/school-admission/src/services/application_service.rs",
        "crates/school-question-bank/src/services.rs",
        "crates/school-file-platform/src/profile_relationships.rs",
        "crates/school-staff/src/services/staff_service.rs",
        "crates/school-staff/src/achievement/services.rs",
    ] {
        let source = strip_comments(&read_source(manifest_dir().join(relative_path)));
        assert!(
            source.contains("retention_class = 'standard'"),
            "{relative_path} must finalize temporary uploads in its relationship transaction"
        );
        assert!(
            !source.contains("DELETE FROM files"),
            "{relative_path} must not bypass File Platform lifecycle deletion"
        );
    }

    for relative_path in [
        "crates/school-administration-http/src/handlers/settings.rs",
        "crates/school-admission-http/src/handlers/applications.rs",
        "crates/school-admission-http/src/handlers/portal.rs",
        "crates/school-admission-http/src/handlers/rounds.rs",
        "crates/school-question-bank-http/src/handlers.rs",
        "src/adapters/auth_profile.rs",
        "crates/school-staff-http/src/http/handlers/staff.rs",
        "crates/school-staff-http/src/achievement/handlers.rs",
    ] {
        let source = strip_comments(&read_source(manifest_dir().join(relative_path)));
        assert!(
            source.contains("request_deletions"),
            "{relative_path} must route detached/replaced files through durable deletion"
        );
    }
}

#[test]
fn file_platform_runtime_uses_only_canonical_schema_columns() {
    for relative_path in [
        "src/services/cleaner.rs",
        "crates/school-file-platform/src/repository.rs",
        "crates/school-administration/src/settings/services.rs",
        "crates/school-admission/src/services/application_service.rs",
        "crates/school-admission/src/services/portal_service.rs",
        "crates/school-question-bank/src/services.rs",
        "crates/school-auth/src/services.rs",
        "crates/school-staff/src/services/staff_service.rs",
        "crates/school-staff/src/achievement/services.rs",
    ] {
        let source = strip_comments(&read_source(manifest_dir().join(relative_path)));
        for legacy_pattern in [
            "is_temporary",
            "profile_image_url",
            "image_path",
            "legacy_file_type",
            "f.original_filename",
            "f.file_size",
            "f.mime_type",
            "files.user_id",
            "SELECT id, user_id, purpose_code",
        ] {
            assert!(
                !source.contains(legacy_pattern),
                "{relative_path} still depends on removed File Platform compatibility field {legacy_pattern}"
            );
        }
    }
}

#[test]
fn file_platform_object_keys_can_only_be_constructed_by_the_purpose_registry() {
    let platform_types =
        read_source(workspace_crate_dir("school-file-contracts").join("src/platform_types.rs"));
    let registry_path = workspace_crate_dir("school-file-platform").join("src/purpose_registry.rs");
    let registry = read_source(&registry_path);

    assert!(
        !platform_types.contains("struct ObjectKey"),
        "platform types must not expose raw object-key construction"
    );
    assert!(
        registry.contains("pub struct ObjectKey(String, StorageClass);"),
        "purpose registry must own the private raw object-key constructor and storage class"
    );

    let storage_provider =
        read_source(workspace_crate_dir("school-file-platform").join("src/storage_provider.rs"));
    assert!(
        !storage_provider.contains("pub storage_class: StorageClass"),
        "stored objects must derive storage class from registry-created object keys"
    );
    assert!(
        storage_provider.contains("self.object_key.storage_class()"),
        "stored objects must retain the storage class carried by their object key"
    );

    for file in backend_rs_files() {
        if file == registry_path {
            continue;
        }
        assert!(
            !read_source(&file).contains("ObjectKey::new"),
            "{} bypasses purpose-registry object-key construction",
            relative(&file)
        );
    }
}

fn image_decoder_boundary_violation(file_name: &str, source: &str) -> Option<&'static str> {
    let mut source = strip_comments(&strip_cfg_test_modules(source));
    if file_name == "crates/school-file-platform/src/share_image.rs" {
        // Only this compile-time asset can bypass upload inspection. Keep the
        // exception bound to its immutable bytes, owner and single decoder call.
        const ASSET: &str =
            "const BACKGROUND: &[u8] = include_bytes!(\"../assets/school-share-background.png\");";
        const DECODE: &str = "image::load_from_memory_with_format(BACKGROUND, ImageFormat::Png)";
        if !source.contains(ASSET) || source.matches(DECODE).count() != 1 {
            return Some("bundled background must retain its exact asset and decoder");
        }
        let structural = lexical_mask(&source, false).structural;
        if Regex::new(r"\bBACKGROUND\b")
            .unwrap()
            .find_iter(&structural)
            .count()
            != 2
        {
            return Some("bundled background must not have alternate or shadow bindings");
        }
        if !source.contains("let inspected = inspect_file(FilePurpose::SchoolLogo, source)?;")
            || !source.contains("ImageProcessor::decode_inspected_image(&inspected)")
            || Regex::new(r"\binspected\b")
                .unwrap()
                .find_iter(&structural)
                .count()
                != 2
        {
            return Some("untrusted crest must retain its inspected payload decoder");
        }
        source = source.replacen(DECODE, "validated_bundled_background()", 1);
    }
    if source.contains("image::load_from_memory") || source.contains("ImageReader") {
        Some("bypasses the validated image decoder boundary")
    } else {
        None
    }
}

#[test]
fn bundled_background_exception_cannot_admit_untrusted_image_decoders() {
    let owner = "crates/school-file-platform/src/share_image.rs";
    let source = read_source(manifest_dir().join(owner));
    assert_eq!(image_decoder_boundary_violation(owner, &source), None);
    for changed in [
        source.replace("school-share-background.png", "untrusted.png"),
        source.replace(
            "load_from_memory_with_format(BACKGROUND,",
            "load_from_memory_with_format(source,",
        ),
        source.replace(
            "let decoded = image::",
            "let BACKGROUND = source; let decoded = image::",
        ),
        format!("{source}\nfn bypass(source: &[u8]) {{ image::load_from_memory(source); }}"),
        format!("{source}\nfn bypass() {{ ImageReader::new(); }}"),
        source.replace(
            "let inspected = inspect_file(FilePurpose::SchoolLogo, source)?;",
            "let inspected = source;",
        ),
    ] {
        assert!(image_decoder_boundary_violation(owner, &changed).is_some());
    }
    assert!(image_decoder_boundary_violation("src/untrusted_images.rs", &source).is_some());
}

#[test]
fn file_platform_derivatives_require_the_validated_payload_boundary() {
    let inspector =
        read_source(workspace_crate_dir("school-file-platform").join("src/file_inspector.rs"));
    let processor =
        read_source(workspace_crate_dir("school-file-platform").join("src/file_processor.rs"));
    let platform_service =
        read_source(workspace_crate_dir("school-file-platform").join("src/platform_service.rs"));

    assert!(
        inspector.contains("pub struct ValidatedFile<'a>"),
        "inspection must bind validation metadata to a borrowed payload"
    );
    assert!(
        processor.contains("pub fn decode_inspected_image(")
            && processor.contains("validated: &ValidatedFile"),
        "derivative decoding must receive the validated payload instead of separate bytes and metadata"
    );
    assert!(
        platform_service.contains("inspect_file(")
            && platform_service.contains("ImageProcessor::decode_inspected_image("),
        "File Platform derivative paths must create and consume a validated payload"
    );

    for file in backend_rs_files() {
        let file_name = relative(&file);
        if file_name == "crates/school-file-platform/src/file_inspector.rs" {
            continue;
        }
        let source = read_source(&file);
        assert!(
            image_decoder_boundary_violation(&file_name, &source).is_none(),
            "{file_name}: {:?}",
            image_decoder_boundary_violation(&file_name, &source)
        );
    }
    assert!(fs::read(
        workspace_crate_dir("school-file-platform").join("assets/school-share-background.png")
    )
    .unwrap()
    .starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn academic_core_one_time_cutover_tools_are_retired_after_cleanup() {
    assert!(!manifest_dir()
        .join("src/bin/preflight_academic_core.rs")
        .exists());
    assert!(!manifest_dir()
        .join("src/modules/academic/cutover_preflight.rs")
        .exists());

    let academic = read_source(manifest_dir().join("src/integration_tests/academic.rs"));
    assert!(academic.contains("#[cfg(test)]\npub mod cutover_test_preflight;"));
    assert!(academic.contains("#[cfg(test)]\npub mod cutover_test_support;"));

    let app = application_route_source();
    let reconciliation = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core/src/reconciliation.rs"),
    ));
    assert!(!app.contains("/internal/academic-core/reconcile-all"));
    assert!(reconciliation.contains("read_academic_core_cleanup_audit"));
    assert!(reconciliation.contains("academic-core-v1-cleanup"));
    assert!(!reconciliation.contains("academic_core_entity_map"));
}

#[test]
fn academic_core_041_migration_uses_stable_identity_and_non_pii_audits() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/041_academic_core_catalog.sql"),
    ));

    assert!(migration.contains("5c33b984-10df-58db-bf80-62dbc4a03d1b"));
    assert!(migration.contains("CREATE OR REPLACE FUNCTION academic_normalize_identity"));
    assert!(migration.contains("CREATE OR REPLACE FUNCTION academic_assert_version_range"));
    assert!(migration.contains("CREATE TABLE academic_core_cutover_audits"));
    assert!(migration.contains("'academic-core-v1'"));
    assert!(migration.contains("sha256("));
    assert!(!migration.contains("national_id"));
    assert!(!migration.contains("DROP TABLE"));
    assert!(!migration.contains("CREATE EXTENSION"));
}

#[test]
fn academic_core_042_migration_enforces_delivery_context_without_pii_audits() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/042_academic_delivery_backfill.sql"),
    ));

    for required in [
        "CREATE TABLE student_academic_years",
        "CREATE TABLE homeroom_placements",
        "CREATE TABLE learning_offerings",
        "CREATE TABLE course_offering_details",
        "CREATE TABLE activity_offering_details",
        "CREATE TABLE learning_groups",
        "CREATE TABLE learning_group_students",
        "CREATE TABLE learning_results",
        "CREATE TABLE academic_core_entity_map",
        "learning_groups_offering_context_fkey",
        "learning_group_homerooms_homeroom_context_fkey",
        "ACADEMIC_CORE_OFFERING_SUBTYPE_MISMATCH",
        "ACADEMIC_CORE_PUBLISHED_OFFERING_IMMUTABLE",
        "5c33b984-10df-58db-bf80-62dbc4a03d1b",
        "'academic-core-v1'",
        "sha256(",
    ] {
        assert!(
            migration.contains(required),
            "migration 042 must retain the delivery invariant: {required}"
        );
    }

    assert!(!migration.contains("national_id"));
    assert!(!migration.contains("DROP TABLE"));
    assert!(!migration.contains("CREATE EXTENSION"));
    assert!(!migration.contains("REAL"));
    assert!(!migration.contains("DOUBLE PRECISION"));
}

#[test]
fn academic_core_043_migration_cuts_over_consumers_and_permissions_without_pii() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/043_academic_consumer_cutover.sql"),
    ));

    for required in [
        "ALTER TABLE academic_assessment_plans RENAME TO course_assessment_plans",
        "course_assessment_plans_offering_context_fkey",
        "academic_timetable_entries_group_context_fkey",
        "CREATE OR REPLACE FUNCTION check_entry_move_no_instructor_conflict",
        "CREATE OR REPLACE FUNCTION check_instructor_no_double_book",
        "ACADEMIC_TIMETABLE_INSTRUCTOR_DOUBLE_BOOKED",
        "academic_exam_schedule_items_plan_offering_context_fkey",
        "supervision_cycles_term_context_fkey",
        "ALTER TABLE permissions ADD COLUMN is_active",
        "academic_context.read.school",
        "learning_offering.manage.assigned",
        "academic_permission_cutover_map",
        "permission-context-delegation:",
        "ACADEMIC_CORE_043_PERMISSION_MAPPING_UNRESOLVED",
        "ACADEMIC_CORE_043_PERMISSION_PRINCIPAL_MISMATCH",
        "'academic-core-v1'",
        "sha256(",
    ] {
        assert!(
            migration.contains(required),
            "migration 043 must retain the consumer cutover invariant: {required}"
        );
    }

    assert!(!migration.contains("national_id"));
    assert!(!migration.contains("DROP TABLE"));
    assert!(!migration.contains("CREATE EXTENSION"));
    assert!(!migration.contains("REAL"));
    assert!(!migration.contains("DOUBLE PRECISION"));
}

#[test]
fn academic_core_044_exposes_the_clean_runtime_contract_and_removes_compatibility_columns() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/044_academic_runtime_contract.sql"),
    ));

    for required in [
        "ALTER COLUMN legacy_term DROP NOT NULL",
        "ALTER COLUMN academic_year_id DROP NOT NULL",
        "subject_groups_row_version_check",
        "ADD COLUMN archived_at TIMESTAMPTZ",
        "study_programs_one_default_per_version",
        "curriculum_course_requirements_program_resource_key",
        "curriculum_activity_requirements_program_resource_key",
        "CREATE TABLE grade_level_progression_sets",
        "ON DELETE SET NULL",
        "DROP COLUMN legacy_classroom_course_id",
        "DROP COLUMN legacy_activity_slot_id",
        "DROP COLUMN legacy_period_id",
    ] {
        assert!(
            migration.contains(required),
            "migration 044 must retain the runtime invariant: {required}"
        );
    }

    assert!(!migration.contains("national_id"));
    assert!(!migration.contains("DROP TABLE"));
    assert!(!migration.contains("REAL"));
    assert!(!migration.contains("DOUBLE PRECISION"));
}

#[test]
fn academic_core_045_fails_closed_then_removes_the_exact_legacy_manifest() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/045_academic_core_legacy_cleanup.sql"),
    ));

    for required in [
        "IN ACCESS EXCLUSIVE MODE",
        "ACADEMIC_CORE_045_RECONCILIATION_MARKER_MISSING",
        "ACADEMIC_CORE_045_RECONCILIATION_MARKER_INVALID",
        "ACADEMIC_CORE_045_MARKER_CHECKSUM_MISMATCH",
        "ACADEMIC_CORE_045_RECONCILIATION_STALE",
        "ACADEMIC_CORE_045_RECONCILIATION_FAILED",
        "ACADEMIC_CORE_045_PERMISSION_RECONCILIATION_FAILED",
        "DELETE FROM role_permissions",
        "DELETE FROM organization_permission_grants",
        "DELETE FROM organization_permission_delegations",
        "DELETE FROM permissions",
        "DROP TABLE activity_group_members",
        "DROP TABLE activity_group_instructors",
        "DROP TABLE activity_groups",
        "DROP TABLE activity_slot_classroom_assignments",
        "DROP TABLE activity_slot_classrooms",
        "DROP TABLE activity_slot_instructors",
        "DROP TABLE activity_slots",
        "DROP TABLE classroom_course_instructors",
        "DROP TABLE classroom_courses",
        "DROP TABLE student_class_enrollments",
        "DROP TABLE IF EXISTS classroom_course_preferred_rooms",
        "DROP TABLE academic_core_entity_map",
        "ALTER TABLE academic_years DROP COLUMN is_active",
        "ALTER TABLE academic_terms DROP COLUMN is_active, DROP COLUMN legacy_term",
        "ALTER TABLE grade_levels DROP COLUMN next_grade_level_id",
        "ALTER TABLE homerooms DROP COLUMN legacy_curriculum_version_id",
        "ALTER TABLE bell_schedule_periods DROP COLUMN academic_year_id",
        "ACADEMIC_CORE_045_CLEANUP_MANIFEST_REMAINS",
        "ACADEMIC_CORE_045_TARGET_MANIFEST_MISSING",
        "academic-core-v1-cleanup",
    ] {
        assert!(
            migration.contains(required),
            "migration 045 must retain the cleanup invariant: {required}"
        );
    }

    assert!(
        migration.find("ACADEMIC_CORE_045_PERMISSION_RECONCILIATION_FAILED")
            < migration.find("DELETE FROM role_permissions"),
        "legacy permission equivalence must be proven before grants are deleted"
    );
    assert!(!migration.contains("national_id"));
    assert!(!migration.contains("CREATE EXTENSION"));
    assert!(!migration.contains("REAL"));
    assert!(!migration.contains("DOUBLE PRECISION"));
    assert!(!migration.contains("DROP TABLE CASCADE"));
}

#[test]
fn academic_runtime_cannot_query_phase_b_legacy_schema() {
    let allowed_test_only_files = BTreeSet::from([
        "crates/school-test-db/src/cutover_test_preflight.rs",
        "crates/school-test-db/src/cutover_test_support.rs",
    ]);
    let forbidden = [
        "student_class_enrollments",
        "classroom_courses",
        "classroom_course_instructors",
        "classroom_course_preferred_rooms",
        "activity_slots",
        "activity_slot_classrooms",
        "activity_slot_classroom_assignments",
        "activity_slot_instructors",
        "activity_groups",
        "activity_group_instructors",
        "activity_group_members",
        "academic_core_entity_map",
        "next_grade_level_id",
        "legacy_curriculum_version_id",
        "legacy_term",
        "academic_semester_id",
        "legacy_classroom_course_id",
        "legacy_activity_slot_id",
        "study_plan_id",
        "class_room_id",
    ];

    let mut violations = Vec::new();
    for path in backend_rs_files() {
        let relative_path = relative(&path);
        if allowed_test_only_files.contains(relative_path.as_str()) {
            continue;
        }
        let source = strip_comments(&read_source(&path));
        for token in forbidden {
            if source.contains(token) {
                violations.push(format!("{relative_path}: legacy runtime token `{token}`"));
            }
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn academic_core_registers_only_clean_replacement_routes() {
    let core_routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-core-http/src/core.rs"),
    ));
    let aggregate_routes = strip_comments(&academic_transport_routes_source());

    for required in [
        "/context/options",
        "/years",
        "/terms",
        "/bell-schedules",
        "/grade-progressions",
        "/catalog/subjects",
        "/catalog/activities",
        "/curricula",
        "/curriculum-levels/{id}/structure",
        "/curriculum-levels/{id}/term-slots",
        "/study-programs/{id}/structure",
        "/homerooms",
        "/student-years",
        "/placements/{id}/transfer",
    ] {
        assert!(
            core_routes.contains(required),
            "missing clean Academic Core route: {required}"
        );
    }

    assert!(aggregate_routes
        .split_whitespace()
        .collect::<String>()
        .contains("crate::core::routes()"));
    assert!(!core_routes.contains("/curriculum-versions/"));
    assert!(core_routes.contains("/curricula/{id}/levels"));
    assert!(core_routes.contains("/curriculum-levels/{id}/copy-program"));
    for removed in [
        "\"/structure\"",
        "\"/levels\"",
        "\"/semesters\"",
        "\"/classrooms\"",
        "\"/enrollments\"",
        "\"/subjects\"",
        "\"/study-plans\"",
        "\"/periods\"",
        "\"/planning/courses\"",
        "\"/planning/classrooms/",
        "\"/activity-slots\"",
        "\"/activities\"",
    ] {
        assert!(
            !aggregate_routes.contains(removed),
            "removed legacy route is still registered: {removed}"
        );
    }
}

#[test]
fn learning_delivery_handlers_are_thin_policy_owned_and_signal_after_mutation() {
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    ));

    assert!(handlers
        .contains("actor_tenant_context_from_session(&state.auth_runtime, &session).await?"));
    assert!(!handlers.contains("sqlx::query"));
    assert!(!handlers.contains(".fetch_"));
    assert!(!handlers.contains(".execute("));
    assert!(!handlers.contains(".begin("));

    let homeroom_workspace = extract_braced_block(
        &handlers,
        "pub async fn get_homeroom_delivery_workspace",
        false,
    );
    assert!(homeroom_workspace.contains("require_learning_offering_list_access"));
    assert!(homeroom_workspace.contains("OfferingAction::Read"));
    assert!(!homeroom_workspace.contains("OfferingAction::Manage"));

    for (handler_name, action) in [
        ("list_offerings", "OfferingAction::Read"),
        ("create_offering", "OfferingAction::Manage"),
        (
            "preview_offerings_from_curriculum",
            "OfferingAction::Manage",
        ),
        ("apply_offerings_from_curriculum", "OfferingAction::Manage"),
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(
            handler.contains("require_learning_offering_list_access"),
            "{handler_name} must use list access"
        );
        assert!(
            handler.contains(action),
            "{handler_name} must require {action}"
        );
    }

    for (handler_name, action) in [
        ("get_offering", "OfferingAction::Read"),
        ("update_offering", "OfferingAction::Manage"),
        ("update_weekly_period_target", "OfferingAction::Manage"),
        ("list_groups", "OfferingAction::Read"),
        ("create_group", "OfferingAction::Manage"),
    ] {
        let signature = if handler_name == "list_groups" {
            "pub async fn list_groups(".to_string()
        } else {
            format!("pub async fn {handler_name}")
        };
        let handler = extract_braced_block(&handlers, &signature, false);
        assert!(
            handler.contains("require_learning_offering_access"),
            "{handler_name} must use resource access"
        );
        assert!(
            handler.contains(action),
            "{handler_name} must require {action}"
        );
    }

    for (handler_name, action) in [
        ("get_group", "OfferingAction::Read"),
        ("update_group", "OfferingAction::Manage"),
        ("list_group_homerooms", "OfferingAction::Read"),
        ("replace_group_homerooms", "OfferingAction::Manage"),
        ("list_group_teachers", "OfferingAction::Read"),
        ("replace_group_teachers", "OfferingAction::Manage"),
        ("preview_group_roster", "OfferingAction::Manage"),
        ("apply_group_roster", "OfferingAction::Manage"),
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(handler.contains("require_learning_group_access"));
        assert!(handler.contains(action));
    }

    for handler_name in [
        "create_offering",
        "apply_offerings_from_curriculum",
        "update_offering",
        "update_weekly_period_target",
        "create_group",
        "update_group",
        "replace_group_homerooms",
        "replace_group_teachers",
        "apply_group_roster",
    ] {
        let handler =
            extract_braced_block(&handlers, &format!("pub async fn {handler_name}"), false);
        assert!(
            handler.contains("signal_delivery_changed") || handler.contains("signal_group_changed"),
            "{handler_name} must emit a bounded delivery invalidation after success"
        );
    }
}

#[test]
fn learning_delivery_registers_the_canonical_offering_group_and_roster_routes() {
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery.rs"),
    ));
    let aggregate_routes = strip_comments(&academic_transport_routes_source());

    for required in [
        "\"/offerings\"",
        "\"/offerings/preview-from-curriculum\"",
        "\"/offerings/apply-from-curriculum\"",
        "\"/offerings/{id}\"",
        "\"/offerings/{id}/weekly-period-target\"",
        "\"/offerings/{id}/deletion-preview\"",
        "\"/offerings/{id}/groups\"",
        "\"/learning-groups/{id}\"",
        "\"/learning-groups/{id}/homerooms\"",
        "\"/learning-groups/{id}/teachers\"",
        "\"/learning-groups/{id}/roster\"",
        "\"/learning-groups/{id}/roster-tracking\"",
        "\"/learning-groups/{id}/deletion-preview\"",
        "\"/delivery/workspace\"",
    ] {
        assert!(
            routes.contains(required),
            "missing delivery route: {required}"
        );
    }
    assert!(aggregate_routes.contains("crate::delivery::routes()"));
    for retired in [
        "/offerings/{id}/publish",
        "/learning-groups/{id}/roster/publish",
    ] {
        assert!(
            !routes.contains(retired),
            "retired publication route: {retired}"
        );
    }
}

#[test]
fn current_delivery_changes_register_authorized_contract_routes() {
    let routes = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery.rs"),
    ));
    let handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    ));
    let deletion = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/deletion.rs"),
    ));
    let command = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/deletion_command.rs"),
    ));

    for required in [
        "\"/delivery/workspace\"",
        "\"/offerings/{id}/weekly-period-target\"",
        "\"/offerings/{id}/deletion-preview\"",
        "\"/learning-groups/{id}/deletion-preview\"",
        "\"/learning-groups/{id}/memberships\"",
        "\"/learning-groups/{id}/memberships/{membershipId}/end\"",
    ] {
        assert!(
            routes.contains(required),
            "missing current route: {required}"
        );
    }
    for retired in ["/term-change-sets", "/delivery-versions", "/publish"] {
        assert!(
            !routes.contains(retired),
            "retired operational route: {retired}"
        );
    }
    let membership_read =
        extract_braced_block(&handlers, "pub async fn list_group_memberships", false);
    assert!(membership_read.contains("OfferingAction::Read"));
    for name in ["add_group_membership", "end_group_membership"] {
        let body = extract_braced_block(&handlers, &format!("pub async fn {name}"), false);
        assert!(body.contains("OfferingAction::Manage"));
        assert!(body.contains("signal_group_changed"));
    }
    for name in ["delete_offering", "delete_group"] {
        let body = extract_braced_block(&handlers, &format!("pub async fn {name}"), false);
        assert!(body.contains("services::deletion::delete("));
        assert!(body.contains("crate::deletion_command::from_session(&state, &session, &context)"));
    }
    let authority = extract_braced_block(&deletion, "pub fn require_school_management", false);
    assert!(authority.contains(
        "has_permission(crate::permission_codes_generated::LEARNING_OFFERING_MANAGE_SCHOOL)"
    ));
    assert!(!authority.contains("MANAGE_ASSIGNED"));
    assert!(command.contains("permission_cache"));
    assert!(command.contains("revalidate_realtime_session"));
    assert!(command.contains("pool_lease: context.tenant.pool.clone()"));
    assert!(command.contains("broadcast_learning_delivery_changed"));
    for forbidden_db_call in ["sqlx::query", ".execute(", ".fetch_"] {
        assert!(
            !handlers.contains(forbidden_db_call),
            "handlers must delegate {forbidden_db_call}"
        );
    }
}

#[test]
fn learning_delivery_contract_is_strictly_tagged_idempotent_and_pii_safe() {
    let models = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/models.rs"),
    ));
    let websockets = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-realtime/src/lib.rs"),
    ));
    let signal = extract_braced_block(&websockets, "LearningDeliveryChanged", false);

    assert!(models.contains("#[serde(tag = \"kind\", rename_all = \"snake_case\")]"));
    assert!(models.contains("Course(CreateCourseOfferingRequest)"));
    assert!(models.contains("Activity(CreateActivityOfferingRequest)"));
    let current_models = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/models/current.rs"),
    ));
    assert!(!models.contains("PublishRosterRequest"));
    for request in [
        "UpdateWeeklyPeriodTargetRequest",
        "DeleteDeliveryResourceRequest",
    ] {
        let body = extract_braced_block(&current_models, &format!("pub struct {request}"), false);
        assert!(body.contains("pub row_version: i64"));
    }
    let deletion_request = extract_braced_block(
        &current_models,
        "pub struct DeleteDeliveryResourceRequest",
        false,
    );
    assert!(deletion_request.contains("pub source_digest: String"));
    assert!(deletion_request.contains("pub academic_year_id: Uuid"));
    assert!(deletion_request.contains("pub academic_term_id: Uuid"));
    assert!(models.contains("pub idempotency_key: Uuid"));

    for required in [
        "academic_term_id: Uuid",
        "learning_offering_id: Uuid",
        "learning_group_id: Option<Uuid>",
        "revision: i64",
    ] {
        assert!(
            signal.contains(required),
            "delivery signal missing {required}"
        );
    }
    for forbidden in ["student", "roster", "national_id", "email", "phone"] {
        assert!(
            !signal.contains(forbidden),
            "delivery signal must not contain {forbidden}"
        );
    }
}

#[test]
fn academic_runtime_contract_supports_delivery_idempotency_without_plaintext_pii() {
    let migration = strip_comments(&read_source(
        manifest_dir().join("migrations/044_academic_runtime_contract.sql"),
    ));

    for required in [
        "learning_offerings_publish_idempotency_key",
        "learning_offering_targets_grade_program_key",
        "roster_source_hash CHAR(64)",
        "learning_groups_roster_publish_idempotency_key",
        "CREATE TABLE learning_delivery_apply_runs",
        "request_hash CHAR(64)",
        "source_hash CHAR(64)",
        "legacyGradingPolicy",
        "legacyAttendanceRequirement",
        "'policyCode', 'legacy_migrated'",
        "'requireTeacherConfirmation', true",
    ] {
        assert!(
            migration.contains(required),
            "delivery invariant missing: {required}"
        );
    }
    for forbidden in ["national_id", "student_name", "email", "phone"] {
        assert!(!migration.contains(forbidden));
    }
}

#[test]
fn converted_academic_consumers_cannot_reintroduce_legacy_runtime_identity() {
    let mut runtime_files = vec![
        manifest_dir().join("src/integration_tests/academic.rs"),
        manifest_dir().join("crates/school-academic-core-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-delivery-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-assessment-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-timetable-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-results-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-lifecycle-http/src/routes.rs"),
        manifest_dir().join("crates/school-academic-assessment-http/src/handlers/assessment.rs"),
        manifest_dir().join("crates/school-academic-assessment-http/src/handlers/exam_schedule.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable-http/src/handlers/timetable_blocks.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable-http/src/handlers/timetable_templates.rs"),
        manifest_dir().join("crates/school-academic-assessment/src/assessment/models.rs"),
        manifest_dir().join("crates/school-academic-assessment/src/exam_schedule/models.rs"),
        manifest_dir().join("crates/school-academic-timetable/src/models/timetable.rs"),
        manifest_dir().join("crates/school-academic-assessment/src/assessment/services.rs"),
        manifest_dir().join("crates/school-academic-timetable/src/services/daily_teaching.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_queries.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_service.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_sync.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_realtime_service.rs"),
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_template_service.rs"),
        manifest_dir().join("crates/school-academic-timetable-http/src/websockets.rs"),
    ];
    runtime_files.extend(list_files(
        manifest_dir().join("crates/school-academic-assessment/src/exam_schedule/services"),
        |path| {
            path.extension().and_then(|extension| extension.to_str()) == Some("rs")
                && path.file_name().and_then(|name| name.to_str()) != Some("tests.rs")
        },
    ));

    let forbidden = [
        "academic_semesters",
        "class_rooms",
        "classroom_courses",
        "student_class_enrollments",
        "activity_catalog",
        "study_plans",
        "study_plan_versions",
        "academic_assessment_plans",
        "academic_semester_id",
        "classroom_course_id",
        "class_room_id",
    ];
    let inferred_context = Regex::new(
        r"(?is)(academic_(?:years|terms)[^;]{0,400}is_active\s*=\s*true|is_active\s*=\s*true[^;]{0,400}academic_(?:years|terms))",
    )
    .unwrap();

    for path in runtime_files {
        let source = strip_comments(&read_source(&path));
        let path = relative(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "converted academic runtime {path} reintroduced `{token}`"
            );
        }
        assert!(
            !inferred_context.is_match(&source),
            "converted academic runtime {path} inferred an active year or term inside SQL"
        );
    }
}

#[test]
fn academic_result_runtime_has_no_legacy_storage_or_wire_boundary() {
    let runtime_files = list_files(manifest_dir().join("src"), |path| {
        path.extension().and_then(|extension| extension.to_str()) == Some("rs")
            && !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains("test"))
    });

    for path in runtime_files {
        let source = strip_comments(&read_source(&path));
        let path = relative(&path);
        for legacy in [
            "learning_results",
            "activity_result_details",
            "CourseGradingPolicy",
            "policyCode",
            "passingScore",
            "scoreEntryEnabled",
        ] {
            assert!(
                !source.contains(legacy),
                "academic result runtime {path} retained legacy boundary `{legacy}`"
            );
        }
    }

    let api_contract = read_source(manifest_dir().join("src/api_contract.rs"));
    assert!(
        !api_contract.contains("        ActivityResult,"),
        "the legacy activity result DTO must not remain registered"
    );
}

#[test]
fn cross_module_academic_consumers_use_only_canonical_runtime_identity() {
    let mut runtime_files = vec![
        manifest_dir().join("src/bin/seed_sandbox.rs"),
        manifest_dir().join("crates/school-admission/src/models/rounds.rs"),
        manifest_dir().join("crates/school-admission/src/services/application_service.rs"),
        manifest_dir().join("crates/school-admission/src/services/portal_service.rs"),
        manifest_dir().join("crates/school-admission/src/services/round_service.rs"),
        manifest_dir().join("crates/school-admission/src/services/selection_service.rs"),
        manifest_dir().join("crates/school-academic-core/src/reconciliation.rs"),
        manifest_dir().join("crates/school-calendar/src/models.rs"),
        manifest_dir().join("crates/school-calendar/src/services/events.rs"),
        manifest_dir().join("crates/school-calendar/src/delivery/notifications.rs"),
        manifest_dir().join("crates/school-calendar/src/services/shared.rs"),
        manifest_dir().join("crates/school-calendar/src/services/visibility.rs"),
        manifest_dir().join("crates/school-administration-http/src/handlers/lookup.rs"),
        manifest_dir().join("crates/school-administration/src/lookup/models.rs"),
        manifest_dir().join("crates/school-administration/src/lookup/services.rs"),
        manifest_dir().join("crates/school-students-http/src/handlers/parents.rs"),
        manifest_dir().join("crates/school-students/src/parents/models.rs"),
        manifest_dir().join("crates/school-students/src/parents/services.rs"),
        workspace_crate_dir("school-question-bank").join("src/models.rs"),
        workspace_crate_dir("school-question-bank").join("src/services.rs"),
        manifest_dir().join("crates/school-staff-http/src/http/handlers/staff.rs"),
        manifest_dir().join("crates/school-staff/src/models.rs"),
        manifest_dir().join("crates/school-staff/src/services/dashboard_service.rs"),
        manifest_dir().join("crates/school-staff/src/services/staff_service.rs"),
        manifest_dir().join("crates/school-students-http/src/handlers.rs"),
        manifest_dir().join("crates/school-students/src/models.rs"),
        manifest_dir().join("crates/school-students/src/services.rs"),
        manifest_dir().join("crates/school-supervision-http/src/handlers.rs"),
        manifest_dir().join("crates/school-supervision/src/models.rs"),
        workspace_crate_dir("school-question-bank").join("src/access_policy.rs"),
        manifest_dir().join("crates/school-students/src/access_policy.rs"),
    ];
    runtime_files.extend(list_files(
        manifest_dir().join("crates/school-supervision/src/services"),
        |path| path.extension().and_then(|extension| extension.to_str()) == Some("rs"),
    ));

    let forbidden = [
        "academic_semesters",
        "class_rooms",
        "classroom_courses",
        "student_class_enrollments",
        "activity_catalog",
        "study_plans",
        "study_plan_versions",
        "academic_assessment_plans",
        "academic_semester_id",
        "classroom_course_id",
        "class_room_id",
        "study_plan_id",
    ];
    let inferred_context = Regex::new(
        r"(?is)(academic_(?:years|terms)[^;]{0,400}is_active\s*=\s*true|is_active\s*=\s*true[^;]{0,400}academic_(?:years|terms))",
    )
    .unwrap();

    let mut violations = Vec::new();
    for path in runtime_files {
        let source = strip_comments(&read_source(&path));
        let path = relative(&path);
        for token in forbidden {
            if source.contains(token) {
                violations.push(format!("{path}: legacy runtime token `{token}`"));
            }
        }
        if inferred_context.is_match(&source) {
            violations.push(format!(
                "{path}: active academic context must be selected by the caller"
            ));
        }
    }

    assert_eq!(violations, Vec::<String>::new());
}

#[test]
fn academic_list_hydration_does_not_issue_one_query_per_response_item() {
    let offerings = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/offerings.rs"),
    ));
    let timetable = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_queries.rs"),
    ));
    let offering_n_plus_one =
        Regex::new(r"(?s)for\s+row\s+in\s+rows\s*\{.{0,200}hydrate(?:_on_connection)?\(\s*[^,]+,\s*row\)\.await").unwrap();
    let timetable_n_plus_one =
        Regex::new(r"(?s)for\s+(?:row|id)\s+in\s+(?:rows|block_ids)\s*\{.{0,240}get_block(?:_on_connection)?\(")
            .unwrap();

    assert!(
        !offering_n_plus_one.is_match(&offerings),
        "learning-offering list hydration must fetch related rows in batches"
    );
    assert!(
        !timetable_n_plus_one.is_match(&timetable),
        "timetable list hydration must fetch instructors in batches"
    );
}

#[test]
fn current_delivery_projections_keep_private_authority_and_public_budgets_distinct() {
    let current = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/current.rs"),
    ));
    let offerings = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/offerings.rs"),
    ));
    let groups = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/groups.rs"),
    ));
    let visible = extract_braced_block(
        &current,
        "pub async fn visible_workspace_on_connection",
        false,
    );
    let complete = extract_braced_block(
        &current,
        "pub async fn complete_workspace_on_connection",
        false,
    );
    assert!(visible.contains("access, WorkspacePurpose::Public"));
    assert!(complete.contains("&all_access()"));
    assert!(complete.contains("WorkspacePurpose::Complete"));
    assert!(current.contains("MAX_COMPLETE_OFFERINGS: usize = 20_000"));
    assert!(current.contains("MAX_COMPLETE_GROUPS: usize = 20_000"));
    assert!(current.contains("MAX_TARGET_RELATIONS: usize = 250_000"));
    assert!(offerings.contains("MAX_TERM_OFFERINGS: usize = 500"));
    assert!(groups.contains("MAX_TERM_GROUPS: usize = 2_000"));
    for (source, limit) in [(&offerings, "offering_limit"), (&groups, "group_limit")] {
        let projection = extract_braced_block(
            source,
            "pub(super) async fn list_for_projection_on_connection",
            false,
        );
        assert!(projection.contains("assigned_offering_ids_for_term_on_connection"));
        assert!(projection.contains(&format!("purpose.{limit}() + 1")));
        assert!(projection.contains(&format!("rows.len() > purpose.{limit}()")));
        assert!(projection.contains("return Err("));
        assert!(projection.contains("hydrate_many(connection, rows).await"));
        assert!(!projection.contains(".truncate("));
    }
    for retired in [
        "academic_delivery_versions",
        "academic_term_change_sets",
        "snapshot_json",
    ] {
        assert!(
            !current.contains(retired),
            "current authority must not read {retired}"
        );
    }
    assert!(current.contains("learning_offering_id=ANY($3)"));
}

#[test]
fn learning_group_collection_hydrators_are_set_based() {
    let groups = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/groups.rs"),
    ));
    let list_n_plus_one =
        Regex::new(r"(?s)for\s+row\s+in\s+rows\s*\{.{0,240}hydrate(?:_on_connection)?\(\s*[^,]+,\s*row\)\.await").unwrap();

    assert!(
        !list_n_plus_one.is_match(&groups),
        "learning-group collection reads must not call the single-row hydrator in a row loop"
    );
    assert!(
        groups
            .matches("hydrate_many(connection, rows).await")
            .count()
            >= 2,
        "nested and term-scoped learning-group lists must share the bulk hydrator"
    );
    assert!(
        groups.matches("learning_group_id = ANY($1)").count() >= 3,
        "learning-group teachers, homerooms, and preferred rooms must load by the parent ID set"
    );
}

#[test]
fn academic_delivery_and_timetable_collection_reads_are_set_based() {
    let offerings = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery/src/services/offerings.rs"),
    ));
    let delivery_handlers = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-delivery-http/src/delivery/handlers.rs"),
    ));
    let timetable = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_block_queries.rs"),
    ));
    let templates = strip_comments(&read_source(
        manifest_dir()
            .join("crates/school-academic-timetable/src/services/timetable_template_service.rs"),
    ));

    let preview = extract_braced_block(
        &offerings,
        "async fn build_curriculum_preview_for_term",
        false,
    );
    assert!(
        preview.contains("load_existing_preview_offerings"),
        "curriculum preview must preload existing course and activity offerings once"
    );
    assert!(
        !Regex::new(r"(?s)for\s+row\s+in\s+rows\s*\{.*?fetch_optional")
            .unwrap()
            .is_match(&preview),
        "curriculum preview must not query an existing offering per requirement"
    );

    let apply_handler = extract_braced_block(
        &delivery_handlers,
        "pub async fn apply_offerings_from_curriculum",
        false,
    );
    assert!(apply_handler.contains("signal_descriptors"));
    assert!(!Regex::new(r"(?s)for\s+offering_id.*?offerings::get")
        .unwrap()
        .is_match(&apply_handler));

    let get_blocks = extract_braced_block(&timetable, "pub(crate) async fn get_blocks", false);
    assert!(timetable.contains("block.id = ANY($1)"));
    assert!(timetable.contains("target.block_id = ANY($1)"));
    assert!(
        !Regex::new(r"(?s)for\s+id\s+in\s+block_ids.*?get_block(?:_on_connection)?\(")
            .unwrap()
            .is_match(&get_blocks)
    );
    let clear_entry = extract_braced_block(&templates, "pub async fn clear_timetable", false);
    assert!(
        Regex::new(r"context\s*\.\s*execute")
            .unwrap()
            .is_match(&clear_entry)
            && clear_entry.contains("MutationScope::WholeTimetable")
    );
    let clear_timetable =
        extract_braced_block(&templates, "async fn clear_timetable_in_permit", false);
    assert!(clear_timetable.contains("remove_blocks_in_transaction("));
    let deletion = strip_comments(&read_source(
        manifest_dir().join("crates/school-academic-timetable/src/services/deletion.rs"),
    ));
    let remove = extract_source_block(
        &deletion,
        "pub(crate) async fn remove_blocks_in_transaction",
        false,
    );
    assert!(remove.contains("get_blocks_on_connection("));
    assert!(remove.contains("detach_timetable_sources"));
    assert!(remove.contains("DELETE FROM academic_timetable_blocks"));
    assert!(
        clear_timetable
            .find("remove_blocks_in_transaction(")
            .unwrap()
            < clear_timetable.find("permit.commit(transaction)").unwrap(),
        "the one batched hydration must precede COMMIT so failure cannot hide committed changes"
    );
    assert!(
        !Regex::new(r"(?s)for\s+id\s+in\s+ids.*?get_block(?:_on_connection)?\(")
            .unwrap()
            .is_match(&clear_timetable)
    );
}

#[test]
fn supervision_collection_hydrators_are_set_based() {
    let templates = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision/src/services/templates.rs"),
    ));
    let observations = strip_comments(&read_source(
        manifest_dir().join("crates/school-supervision/src/services/observations.rs"),
    ));
    let template_list = extract_braced_block(&templates, "pub async fn list_templates", false);
    let observation_list =
        extract_braced_block(&observations, "pub async fn list_observations", false);

    assert!(
        !Regex::new(r"(?s)for\s+row\s+in\s+rows\s*\{.*?get_template(?:_on_connection)?\(")
            .unwrap()
            .is_match(&template_list),
        "supervision template lists must not call the detail hydrator per parent row"
    );
    assert!(
        template_list.contains("hydrate_templates(&mut connection, rows).await"),
        "supervision template lists must share the set-based template hydrator"
    );
    assert!(
        !Regex::new(r"(?s)for\s+row\s+in\s+rows\s*\{.*?(?:observation_from_row|get_observation(?:_with_connection|_on_connection)?)\(")
            .unwrap()
            .is_match(&observation_list),
        "supervision observation lists must not call the detail hydrator per parent row"
    );
    assert!(
        observation_list.contains("hydrate_observations(&mut connection, rows).await"),
        "supervision observation lists must share the set-based observation hydrator"
    );
    for loader in [
        "load_observation_evaluators",
        "load_observation_actions",
        "load_observation_average_ratings",
    ] {
        let body = extract_braced_block(&observations, &format!("async fn {loader}"), false);
        assert!(
            body.contains(".bind(observation_ids)"),
            "{loader} must bind the complete observation batch"
        );
        assert_eq!(
            body.matches(".fetch_all(").count(),
            1,
            "{loader} must use one collection query"
        );
    }
}

#[test]
fn promotion_impact_resolutions_are_forward_only_immutable_receipts() {
    let migration =
        read_source(manifest_dir().join("migrations/078_promotion_impact_resolutions.sql"));
    for required in [
        "CREATE TABLE academic_promotion_impact_resolutions",
        "request_id UUID NOT NULL UNIQUE",
        "source_checksum TEXT NOT NULL",
        "request_checksum TEXT NOT NULL",
        "UNIQUE (item_id, correction_id)",
        "impact_id UUID NOT NULL UNIQUE",
        "academic_promotion_impact_resolutions_immutable",
        "BEFORE UPDATE OR DELETE",
        "ON DELETE RESTRICT",
    ] {
        assert!(
            migration.contains(required),
            "promotion impact receipt migration is missing `{required}`"
        );
    }
    let service = read_source(
        manifest_dir()
            .join("crates/school-academic-lifecycle/src/services/promotion_impact_resolutions.rs"),
    );
    assert!(service.contains("codes::ACADEMIC_PROMOTION_READ_SCHOOL"));
    assert!(service.contains("codes::ACADEMIC_PROMOTION_CORRECT_SCHOOL"));
    assert!(!service.contains("\"academic_promotion.correct.school\""));
    assert!(service.contains("lifecycle_guard::lock_transition"));
    assert!(service.contains("promotion_reconciliation::reconcile_decision"));
}

#[test]
fn admission_bulk_scores_are_atomic_and_round_scoped() {
    let source =
        read_source(manifest_dir().join("crates/school-admission/src/services/score_service.rs"));
    let bulk = source
        .split("pub async fn bulk_update_scores")
        .nth(1)
        .expect("bulk score service must exist")
        .split("#[cfg(test)]")
        .next()
        .expect("bulk score service must have an end");
    for required in [
        "school_tenancy::TenantPool::begin_observed",
        "JOIN admission_applications aa ON aa.id = t.a AND aa.admission_round_id = $5",
        "JOIN admission_exam_subjects aes ON aes.id = t.s AND aes.admission_round_id = $5",
        "rows_affected()",
        "aa.admission_round_id = $2",
        "tx.commit().await",
    ] {
        assert!(
            bulk.contains(required),
            "bulk score write is missing `{required}`"
        );
    }
}

#[test]
fn admission_single_application_scores_are_subject_scoped_and_atomic() {
    let source =
        read_source(manifest_dir().join("crates/school-admission/src/services/score_service.rs"));
    let single = source
        .split("async fn upsert_application_scores")
        .nth(1)
        .expect("single-application score upsert must exist")
        .split("pub async fn get_all_scores")
        .next()
        .expect("single-application score upsert must have an end");
    for required in [
        "JOIN admission_applications aa ON aa.id = t.application_id",
        "aes.admission_round_id = aa.admission_round_id",
        "rows_affected()",
        "AppError::BadRequest",
    ] {
        assert!(
            single.contains(required),
            "single-application score write is missing `{required}`"
        );
    }
    let update = source
        .split("pub async fn update_application_scores")
        .nth(1)
        .expect("single-application score service must exist")
        .split("pub async fn bulk_update_scores")
        .next()
        .expect("single-application score service must have an end");
    assert!(update.contains("NOT EXISTS"));
    assert!(update.contains("tx.commit()"));
    assert!(!update.contains(".await.ok()"));
}

#[test]
fn admission_enrollment_and_room_sort_fail_closed_on_sql_errors() {
    let source = read_source(
        manifest_dir().join("crates/school-admission/src/services/application_service.rs"),
    );
    for function in ["list_enrollment_pending", "sort_room_students"] {
        let segment = connection_work_body(&source, function);
        assert!(!segment.contains(".unwrap_or_default()"));
        assert!(!segment.contains(".unwrap_or(0)"));
        assert!(segment.contains(".map_err("));
    }
}

#[test]
fn personnel_catalog_is_read_only() {
    let router = application_route_source();
    assert!(router.contains("/api/staff/job-positions"));
    assert!(!router.contains("/api/staff/reference-items"));
    let contract = read_source(manifest_dir().join("src/api_contract.rs"));
    for retired in [
        "create_reference_item",
        "update_reference_item",
        "StaffReferenceSummary",
        "CreateReferenceRequest",
    ] {
        assert!(!contract.contains(retired));
    }
}

#[test]
fn completed_personnel_migration_has_no_runtime_owner() {
    let system_services = read_source(manifest_dir().join("src/system/services.rs"));
    assert!(!system_services.contains("personnel_migration_service"));
    assert!(!manifest_dir()
        .join("src/modules/system/services/personnel_migration_service.rs")
        .exists());
    let staff_services = read_source(workspace_crate_dir("school-staff").join("src/services.rs"));
    for helper in [
        "personnel_migration_test_support",
        "personnel_simplification_test_support",
    ] {
        assert!(staff_services.contains(&format!("#[cfg(test)]\nmod {helper};")));
    }
    assert!(!staff_services.contains("personnel_cutover_service"));
    assert!(!staff_services.contains("personnel_simplification_service"));
    for migration in [
        "081_staff_personnel_data.sql",
        "083_staff_personnel_simplification_expand.sql",
        "084_staff_personnel_simplification_cleanup.sql",
    ] {
        assert!(manifest_dir().join("migrations").join(migration).is_file());
    }
}

#[test]
fn academic_routes_expose_staff_level_invigilator_actions() {
    let source = include_str!("../crates/school-academic-assessment-http/src/routes.rs");

    assert!(
        source.contains("/exam-schedules/room-assignments/{assignment_id}/invigilators/{staff_id}")
    );
    assert!(source.contains("assign_assignment_invigilator"));
    assert!(source.contains("remove_assignment_invigilator"));
}

#[test]
fn exam_schedule_handler_uses_staff_level_invigilator_services() {
    let source =
        include_str!("../crates/school-academic-assessment-http/src/handlers/exam_schedule.rs");

    assert!(source.contains("pub async fn assign_assignment_invigilator"));
    assert!(source.contains("pub async fn remove_assignment_invigilator"));
    assert!(source.contains("exam_schedule_service::assign_invigilator_to_assignment"));
    assert!(source.contains("exam_schedule_service::remove_invigilator_from_assignment"));
    assert!(source.contains("Path((assignment_id, staff_id)): Path<(Uuid, Uuid)>"));
}

#[test]
fn database_query_provider_is_connection_bound_and_below_tenancy_and_domains() {
    let manifest = read_source(manifest_dir().join("crates/school-database/Cargo.toml"));
    let dependencies = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("[lints]")
        .next()
        .unwrap();
    let dependency_names: Vec<_> = dependencies
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name.trim()))
        .collect();
    assert_eq!(dependency_names, ["sqlx", "tracing"]);
    let source = read_source(manifest_dir().join("crates/school-database/src/lib.rs"));
    let session = extract_braced_block(&source, "pub struct DbSession", false);
    assert!(session.contains("&'c mut PgConnection"));
    for forbidden in ["PgPool", "TenantPool", "PoolConnection", "Executor"] {
        assert!(!session.contains(forbidden));
    }
    let methods = extract_braced_block(&source, "impl<'c> DbSession", false);
    for forbidden in [".acquire(", ".begin(", "into_inner", "pool:", "executor:"] {
        assert!(!methods.contains(forbidden));
    }
    assert!(methods.contains("impl SqlSafeStr"));
    for wrapper in [
        "pub struct DbQuery<",
        "pub struct DbQueryAs<",
        "pub struct DbScalar<",
    ] {
        assert!(extract_braced_block(&source, wrapper, false).contains("&'s mut PgConnection"));
    }
    let tenancy = read_source(manifest_dir().join("crates/school-tenancy/src/tenant_pool.rs"));
    let guard = extract_braced_block(&tenancy, "pub struct ObservedConnection", false);
    assert!(guard.contains("TenantPoolRetention"));
    let borrow = extract_braced_block(
        &tenancy,
        "impl std::ops::Deref for ObservedConnection",
        false,
    );
    assert!(borrow.contains("type Target = sqlx::PgConnection"));
    let observed_methods = extract_braced_block(&tenancy, "impl ObservedConnection", false);
    for forbidden in ["pub fn detach", "pub fn into_inner", "pub fn leak"] {
        assert!(!observed_methods.contains(forbidden));
    }
    assert!(observed_methods.contains("pub async fn return_to_pool"));
    assert!(observed_methods.contains("pub async fn close"));
}

#[test]
fn notification_inbox_first_has_one_acceptance_owner_and_irreversible_presentation() {
    // SQL contracts are literals; preserve them while using the lexical parser for actual function boundaries.
    let raw_block = |source: &str, marker: &str| {
        let lexical = lexical_mask(source, false);
        let start = lexical.structural.find(marker).unwrap();
        let opening = start + lexical.structural[start..].find('{').unwrap();
        let closing = balanced_delimiter_end(&lexical.structural, opening, b'{', b'}').unwrap();
        strip_comments(&source[start..=closing])
    };
    let dispatch = read_source(manifest_dir().join("crates/school-notifications/src/dispatch.rs"));
    let acceptance = raw_block(&dispatch, "pub async fn create_in_transaction");
    for required in [
        "INSERT INTO notification_receipts",
        "INSERT INTO notifications",
        "INSERT INTO notification_presentations",
        "payload_hash=sha256",
        "notification_identity_conflict",
    ] {
        assert!(
            acceptance.contains(required),
            "missing central acceptance invariant {required}"
        )
    }
    let consume = raw_block(&dispatch, "pub async fn consume");
    for required in [
        "authorize_on_connection",
        "FOR UPDATE OF r,p",
        "presentation_consumed_at=now()",
        "DELETE FROM notification_presentations",
        "tx.commit().await?",
    ] {
        assert!(
            consume.contains(required),
            "missing consume invariant {required}"
        )
    }
    assert!(
        !consume.contains("INSERT INTO notifications"),
        "presentation cannot resurrect an inbox"
    );
    for retired in [
        "notification_dispatch_jobs",
        "next_attempt_at",
        "lease_token",
        "attempts",
    ] {
        assert!(
            !dispatch.contains(retired),
            "retired transport state {retired}"
        )
    }
    let routes = read_source(manifest_dir().join("crates/school-notifications-http/src/routes.rs"));
    assert!(!routes.contains("create_notification"));
    assert!(!routes.contains("subscribe_push"));
    for endpoint in [
        "/notifications/push/config",
        "/notifications/push/devices",
        "/notifications/push/devices/{id}",
    ] {
        assert!(routes.contains(endpoint))
    }
    let devices = read_source(manifest_dir().join("crates/school-notifications/src/devices.rs"));
    for required in [
        "MAX_DEVICES",
        "s.revoked_at IS NULL",
        "s.idle_expires_at>now()",
        "s.absolute_expires_at>now()",
        "version=$3",
        "valid_endpoint",
        "push_device_limit",
    ] {
        assert!(
            devices.contains(required),
            "missing device invariant {required}"
        )
    }
    let publisher =
        read_source(manifest_dir().join("crates/school-notifications/src/publisher.rs"));
    for required in [
        "binding_token",
        "device_version",
        "expires_at",
        "set_ttl",
        "buffer_unordered(4)",
        "version=$3",
    ] {
        assert!(
            publisher.contains(required),
            "missing push invariant {required}"
        )
    }
    assert!(!publisher.contains("rotate_for_attempt"));
    let attendance =
        read_source(manifest_dir().join("crates/school-attendance/src/services/notifications.rs"));
    assert!(attendance.contains("dispatch::create_in_transaction"));
    let calendar =
        read_source(manifest_dir().join("crates/school-calendar/src/delivery/reminders.rs"));
    assert!(calendar.contains("accept_event_in_transaction"));
    let reminders = extract_braced_block(
        &calendar,
        "async fn process_advisory_locked_reminder",
        false,
    );
    assert!(
        reminders.find("accept_event_in_transaction").unwrap()
            < reminders.find("mark_calendar_reminder_sent").unwrap()
    );
    assert!(
        reminders.find("mark_calendar_reminder_sent").unwrap()
            < reminders.rfind("tx.commit().await?").unwrap()
    );
}

// scripts/lib/pipeline-policy.mjs treats src/integration_tests as test-only: edits there select
// verification but neither deploy nor change the release artifact hash. Keep that true.
#[test]
fn integration_test_tree_compiles_only_under_cfg_test() {
    let root = manifest_dir();
    let tree_root = root.join("src/integration_tests.rs");
    // Skip build output, the tree itself and top-level integration test targets without walking them.
    let skipped = [
        root.join("target"),
        root.join("tests"),
        root.join("src/integration_tests"),
    ];
    fn walk(
        root: &Path,
        dir: &Path,
        skipped: &[PathBuf],
        files: &mut Vec<PathBuf>,
        links: &mut Vec<String>,
    ) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if skipped.contains(&path) {
                continue;
            }
            let kind = entry.file_type().unwrap();
            let relative = path.strip_prefix(root).unwrap();
            if kind.is_symlink() {
                // A link could expose the tree under another path; never follow one.
                links.push(relative.to_string_lossy().into_owned());
            } else if kind.is_dir() {
                walk(root, &path, skipped, files, links);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "rs" || extension == "toml")
                || relative
                    .components()
                    .any(|part| part.as_os_str() == ".cargo")
            {
                files.push(path);
            }
        }
    }
    let mut sources = Vec::new();
    let mut links = Vec::new();
    walk(&root, &root, &skipped, &mut sources, &mut links);
    assert!(links.is_empty(), "unexpected symlinks: {links:?}");
    sources.retain(|path| path != &tree_root);
    // Cargo also reads configuration from parent directories.
    let repo_cargo = repo_root().join(".cargo");
    if repo_cargo.is_dir() {
        sources.extend(list_files(&repo_cargo, |_| true));
    }

    let declaration = Regex::new(r"\bmod\s+(?:r#)?integration_tests\b").unwrap();
    let gated = Regex::new(
        r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(?:r#)?integration_tests\s*;",
    )
    .unwrap();
    // Rust reference forms may span lines and nest macro calls up to the end of the item; a
    // quoted `path = "..."` also covers `cfg_attr(..., path = "...")` aliases.
    let rust_reference = Regex::new(
        r#"(?:#\s*\[\s*path\s*=[^\]]*|include(?:_str|_bytes)?\s*!\s*\([^;]*|\bpath\s*=\s*"[^"]*)integration_tests"#,
    )
    .unwrap();
    let manifest_reference =
        Regex::new(r#"\b(?:path|build)\s*=\s*["'][^"'\n]*integration_tests"#).unwrap();
    let test_cfg = Regex::new(r#"--cfg[\s"',=]*test\b|rustc-cfg\s*=\s*test\b"#).unwrap();
    // Blank TOML `#` comments outside basic and literal strings; TOML has no other comment form.
    let toml_uncommented = |source: &str| {
        source
            .lines()
            .map(|line| {
                let mut quote = None;
                let mut escaped = false;
                for (index, character) in line.char_indices() {
                    match quote {
                        Some('"') if escaped => escaped = false,
                        Some('"') if character == '\\' => escaped = true,
                        Some(open) if character == open => quote = None,
                        Some(_) => {}
                        None if character == '"' || character == '\'' => quote = Some(character),
                        None if character == '#' => return &line[..index],
                        None => {}
                    }
                }
                line
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    // Blank Rust comments so commented-out gates or references neither satisfy nor trip the guard.
    let uncommented = |source: &str| {
        let lexical = lexical_mask(source, false);
        source
            .char_indices()
            .map(|(index, character)| {
                if lexical.comments[index] && character != '\n' {
                    ' '
                } else {
                    character
                }
            })
            .collect::<String>()
    };

    let main = root.join("src/main.rs");
    assert!(sources.contains(&main));
    let mut declared = Vec::new();
    for path in &sources {
        let source = read_source(path);
        let name = relative(path);
        if path.extension().is_some_and(|extension| extension == "rs") {
            let structural = lexical_mask(&source, false).structural;
            if declaration.is_match(&structural) {
                assert_eq!(
                    declaration.find_iter(&structural).count(),
                    gated.find_iter(&structural).count(),
                    "every integration_tests declaration in {name} must be cfg(test)"
                );
                declared.push(name.clone());
            }
            let code = uncommented(&source);
            assert!(
                !rust_reference.is_match(&code),
                "{name} references integration_tests"
            );
            assert!(!test_cfg.is_match(&code), "{name} enables cfg(test)");
        } else {
            let settings = toml_uncommented(&source);
            assert!(
                !manifest_reference.is_match(&settings),
                "{name} references integration_tests"
            );
            assert!(!test_cfg.is_match(&settings), "{name} enables cfg(test)");
        }
    }
    assert_eq!(declared, vec!["src/main.rs".to_string()]);
    for path in [
        root.join("Dockerfile"),
        root.join("scripts/build_release.sh"),
    ] {
        let source = read_source(&path);
        assert!(
            !source.contains("integration_tests") && !test_cfg.is_match(&source),
            "{} must not build or copy the integration test tree",
            relative(&path)
        );
    }
}
