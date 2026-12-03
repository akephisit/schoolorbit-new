use serde::{Deserialize, Serialize};
#[cfg(feature = "api-docs")]
use utoipa::ToSchema;
use uuid::Uuid;

/// Minimal pending-work evidence returned by an academic provider to Lifecycle.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PendingTermWork {
    pub id: Uuid,
    pub revision: String,
    pub blocks_closure: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "api-docs", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TermPreparationModule {
    Delivery,
    Assessments,
    Timetable,
    Exams,
    Supervision,
}

impl TermPreparationModule {
    pub const ALL: [Self; 5] = [
        Self::Delivery,
        Self::Assessments,
        Self::Timetable,
        Self::Exams,
        Self::Supervision,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Delivery => "delivery",
            Self::Assessments => "assessments",
            Self::Timetable => "timetable",
            Self::Exams => "exams",
            Self::Supervision => "supervision",
        }
    }

    pub fn label_th(self) -> &'static str {
        match self {
            Self::Delivery => "รายการเปิดสอนและกลุ่มเรียน",
            Self::Assessments => "โครงสร้างคะแนน",
            Self::Timetable => "แบบร่างตารางสอน",
            Self::Exams => "แบบร่างตารางสอบ",
            Self::Supervision => "แบบร่างรอบนิเทศ",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "api-docs", derive(ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TermPreparationMappingKind {
    LearningOffering,
    LearningGroup,
    Teacher,
    Homeroom,
    Room,
    BellPeriod,
    AssessmentPlan,
}

impl TermPreparationMappingKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LearningOffering => "learning_offering",
            Self::LearningGroup => "learning_group",
            Self::Teacher => "teacher",
            Self::Homeroom => "homeroom",
            Self::Room => "room",
            Self::BellPeriod => "bell_period",
            Self::AssessmentPlan => "assessment_plan",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "api-docs", derive(ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TermPreparationContext {
    pub source_term_id: Uuid,
    pub source_year_id: Uuid,
    pub source_label: String,
    pub source_status: String,
    pub target_term_id: Uuid,
    pub target_year_id: Uuid,
    pub target_label: String,
    pub target_status: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SupervisionPreparationRubric {
    pub root_id: Uuid,
    pub source_id: Uuid,
    pub source_updated_at: chrono::DateTime<chrono::Utc>,
    pub target_id: Option<Uuid>,
    pub target_updated_at: Option<chrono::DateTime<chrono::Utc>>,
    pub target_has_grading_evidence: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[cfg_attr(feature = "api-docs", derive(ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TermPreparationModuleOutcome {
    pub module: TermPreparationModule,
    pub created_count: usize,
    pub target_ids: Vec<Uuid>,
}

/// Composes the roster provider inside a placement write's transaction.
/// Core never reads or writes another domain's membership tables.
#[async_trait::async_trait]
pub trait PlacementRosterPort: Send + Sync {
    async fn reconcile(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        actor_user_id: Uuid,
        student_year_ids: &[Uuid],
    ) -> Result<(), school_errors::AppError>;
}
