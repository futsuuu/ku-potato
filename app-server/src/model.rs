#[derive(Debug, thiserror::Error)]
#[error("Invalid {field}")]
pub struct InvalidValue {
    pub field: &'static str,
}

macro_rules! opaque_id {
    ($name:ident) => {
        #[derive(
            utoipa::ToSchema,
            Clone,
            Debug,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            serde::Serialize,
            serde::Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(String);

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self(value)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

opaque_id!(CourseId);
opaque_id!(MaterialId);
opaque_id!(ResourceId);
opaque_id!(GoogleDriveId);

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String")]
#[schema(min_length = 64, max_length = 64, pattern = "^[0-9a-f]{64}$")]
pub struct ContentHash(String);

impl TryFrom<String> for ContentHash {
    type Error = InvalidValue;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(InvalidValue {
                field: "SHA-256 digest",
            });
        }
        Ok(Self(value))
    }
}

impl AsRef<str> for ContentHash {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(
    utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "i32")]
#[schema(minimum = 1, maximum = 9999)]
pub struct AcademicYear(u16);

impl TryFrom<i32> for AcademicYear {
    type Error = InvalidValue;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        if !(1..=9999).contains(&value) {
            return Err(InvalidValue {
                field: "academic year",
            });
        }
        Ok(Self(value as u16))
    }
}

impl From<AcademicYear> for i64 {
    fn from(value: AcademicYear) -> Self {
        value.0.into()
    }
}

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct WebUrl(String);

impl From<String> for WebUrl {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for WebUrl {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "availability", rename_all = "kebab-case")]
pub enum Access {
    Available {
        #[serde(rename = "lmsCourseId")]
        id: CourseId,
    },
    Unavailable,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u8")]
#[schema(minimum = 1, maximum = 7)]
pub struct Weekday(u8);

impl TryFrom<u8> for Weekday {
    type Error = InvalidValue;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if !(1..=7).contains(&value) {
            return Err(InvalidValue { field: "weekday" });
        }
        Ok(Self(value))
    }
}

impl From<Weekday> for i64 {
    fn from(value: Weekday) -> Self {
        value.0.into()
    }
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Schedule {
    Scheduled {
        weekday: Weekday,
        #[schema(value_type = u32, minimum = 1)]
        period: std::num::NonZeroU32,
    },
    Other,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub name: String,
    pub academic_year: AcademicYear,
    #[serde(flatten)]
    pub access: Access,
    #[serde(flatten)]
    pub schedule: Schedule,
    #[serde(default)]
    pub archived: bool,
}

impl Course {
    pub fn id(&self) -> Option<&CourseId> {
        match &self.access {
            Access::Available { id } => Some(id),
            Access::Unavailable => None,
        }
    }
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Availability {
    Available,
    Unavailable,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DocumentStatus {
    Unviewed,
    Viewed,
    PartiallyViewed,
    Unknown,
}

#[derive(
    utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ReportStatus {
    Unviewed,
    Unsubmitted,
    Submitted,
    ResubmissionRequired,
    Evaluated,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestStatus {
    NotStarted,
    InProgress,
    Completed,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuestionnaireStatus {
    Unanswered,
    Answered,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BoardStatus {
    Unposted,
    Evaluated,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FeedbackStatus {
    Unevaluated,
    Evaluated,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum MaterialKind {
    Material {
        status: DocumentStatus,
        #[serde(rename = "resourceAvailability")]
        resource_availability: Availability,
    },
    Report {
        status: ReportStatus,
    },
    Test {
        status: TestStatus,
    },
    Questionnaire {
        status: QuestionnaireStatus,
    },
    ELearning {
        status: TestStatus,
    },
    Board {
        status: BoardStatus,
    },
    Feedback {
        status: FeedbackStatus,
    },
    Unknown {
        status: Unknown,
    },
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unknown {
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "publicationDeadlineKind", rename_all = "kebab-case")]
pub enum Deadline {
    At {
        #[serde(rename = "publicationDeadlineAt")]
        at: chrono::DateTime<chrono::Utc>,
    },
    Unlisted,
    Closed,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Material {
    #[serde(rename = "lmsMaterialId")]
    pub id: MaterialId,
    pub name: String,
    #[serde(flatten)]
    pub kind: MaterialKind,
    #[serde(flatten)]
    pub deadline: Deadline,
    pub material_link_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieved_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub archived: bool,
}

impl Material {
    pub fn inaccessible(&self) -> bool {
        matches!(self.deadline, Deadline::Closed)
            || matches!(
                self.kind,
                MaterialKind::Material {
                    resource_availability: Availability::Unavailable,
                    ..
                }
            )
    }
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_date: Option<chrono::NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_html: Option<String>,
    pub materials: Vec<Material>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CourseMaterials {
    #[serde(rename = "lmsCourseId")]
    pub course_id: CourseId,
    pub folders: Vec<Folder>,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResourceStatus {
    Unviewed,
    Viewed,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ResourceContent {
    File {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<WebUrl>,
    },
    External {
        url: WebUrl,
    },
    Unknown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<WebUrl>,
    },
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    pub content_hash: ContentHash,
    pub original_filename: String,
    pub original_size: u64,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    #[serde(rename = "lmsResourceId")]
    pub id: ResourceId,
    pub name: String,
    pub status: ResourceStatus,
    #[serde(flatten)]
    pub content: ResourceContent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registered_on: Option<chrono::NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_viewed_on: Option<chrono::NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_file: Option<SavedFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_drive: Option<GoogleDrive>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[schema(example = json!({ "kind": "file", "id": "drive_file-123" }))]
pub enum GoogleDrive {
    File {
        id: GoogleDriveId,
        #[serde(rename = "savedFile", default, skip_serializing_if = "Option::is_none")]
        saved_file: Option<SavedFile>,
    },
    #[schema(max_properties = 2)]
    Folder { id: GoogleDriveId },
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[schema(
    description = "Observed direct children, without recursive listing or file download. Completeness is unknown. Entries are sorted by last observed name, then ID; Google Drive folders have no intrinsic entry order. observedInLatestRetrieval=false means unobserved, not deleted or inaccessible.",
    example = json!({
        "folderId": "root",
        "retrievedAt": "2026-04-01T00:00:00Z",
        "completeness": "unknown",
        "entries": [{
            "kind": "folder", "id": "child", "name": "Child folder",
            "url": "https://drive.google.com/drive/folders/child?resourcekey=key",
            "observedInLatestRetrieval": true
        }]
    })
)]
pub struct GoogleDriveFolderContents {
    pub folder_id: GoogleDriveId,
    pub retrieved_at: chrono::DateTime<chrono::Utc>,
    pub completeness: Unknown,
    pub entries: Vec<GoogleDriveFolderEntry>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[schema(example = json!({
    "kind": "file", "id": "file_123", "name": "Handout.pdf",
    "url": "https://drive.google.com/file/d/file_123/view?resourcekey=key",
    "observedInLatestRetrieval": false
}))]
pub enum GoogleDriveFolderEntry {
    File {
        id: GoogleDriveId,
        name: String,
        url: WebUrl,
        #[serde(rename = "observedInLatestRetrieval")]
        observed_in_latest_retrieval: bool,
        #[serde(rename = "savedFile", skip_serializing_if = "Option::is_none")]
        saved_file: Option<SavedFile>,
    },
    #[schema(max_properties = 5)]
    Folder {
        id: GoogleDriveId,
        name: String,
        url: WebUrl,
        #[serde(rename = "observedInLatestRetrieval")]
        observed_in_latest_retrieval: bool,
    },
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleDriveDownload {
    pub file: SavedFile,
    pub download_url: String,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "correctionMode", rename_all = "kebab-case")]
pub enum Correction {
    Unknown,
    NotAllowed,
    Unlimited,
    Limited {
        #[serde(rename = "correctionLimit")]
        limit: u64,
    },
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(tag = "submissionPeriodKind", rename_all = "kebab-case")]
pub enum SubmissionPeriod {
    At(SubmissionWindow),
    Unlisted,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "SubmissionWindowInput")]
pub struct SubmissionWindow {
    #[serde(rename = "submissionStartsAt", skip_serializing_if = "Option::is_none")]
    starts_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(rename = "submissionDueAt", skip_serializing_if = "Option::is_none")]
    due_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmissionWindowInput {
    submission_starts_at: Option<chrono::DateTime<chrono::Utc>>,
    submission_due_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl SubmissionWindow {
    pub fn starts_at(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.starts_at
    }

    pub fn due_at(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        self.due_at
    }

    pub fn new(
        starts_at: Option<chrono::DateTime<chrono::Utc>>,
        due_at: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Self, InvalidValue> {
        if starts_at.is_none() && due_at.is_none() {
            return Err(InvalidValue {
                field: "submission window",
            });
        }
        Ok(Self { starts_at, due_at })
    }
}

impl TryFrom<SubmissionWindowInput> for SubmissionWindow {
    type Error = InvalidValue;
    fn try_from(value: SubmissionWindowInput) -> Result<Self, Self::Error> {
        Self::new(value.submission_starts_at, value.submission_due_at)
    }
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_html: Option<String>,
    pub status: ReportStatus,
    #[serde(flatten)]
    pub submission: SubmissionPeriod,
    #[serde(flatten)]
    pub correction: Correction,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_answer_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_answer_allowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_total_file_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieved_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[schema(description = "Read-only test overview. Does not include test questions or answers.")]
pub struct TestOverview {
    pub status: TestStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum_score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closes_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub results_available_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submission_due_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_attempts: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precautions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retrieved_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuestionnaireQuestionKind {
    SingleChoice,
    MultipleChoice,
    FreeResponse,
    Unknown,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionnaireQuestion {
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub required: bool,
    pub kind: QuestionnaireQuestionKind,
    pub choices: Vec<String>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[schema(
    description = "Read-only questionnaire details. Questions and choices are ordered as displayed by the LMS. Does not include submitted or draft answers."
)]
pub struct Questionnaire {
    pub status: QuestionnaireStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opens_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closes_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub results_available_at: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anonymous: Option<bool>,
    #[serde(flatten)]
    pub correction: Correction,
    pub questions: Vec<QuestionnaireQuestion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retrieved_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub course: Course,
    pub material: Material,
    pub resources: Vec<Resource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_overview: Option<TestOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questionnaire: Option<Questionnaire>,
}

pub struct CourseListing {
    pub academic_year: AcademicYear,
    pub entries: Vec<Course>,
}

pub struct Snapshot {
    pub courses: Option<CourseListing>,
    pub materials: Option<CourseMaterials>,
    pub contents: Option<MaterialContents>,
}

pub struct MaterialContents {
    pub material_id: MaterialId,
    pub detail: Option<MaterialContent>,
}

pub enum MaterialContent {
    Resources(Vec<Resource>),
    Report(Report),
    TestOverview(TestOverview),
    Questionnaire(Questionnaire),
}

#[derive(utoipa::ToSchema, Clone, Debug, serde::Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Download {
    File {
        file: SavedFile,
        #[serde(rename = "downloadUrl")]
        download_url: String,
    },
    External {
        url: WebUrl,
    },
}

#[derive(
    utoipa::ToSchema, Clone, Copy, Debug, Default, serde::Deserialize, PartialEq, Eq, Hash,
)]
#[schema(
    description = "auto reads saved data or starts synchronization; false reads only; true starts synchronization."
)]
pub enum SyncPolicy {
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "true")]
    Always,
    #[serde(rename = "false")]
    Never,
}

#[derive(utoipa::ToSchema, Clone, Copy, Debug, Default, serde::Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum Authentication {
    #[default]
    Unknown,
    Authenticated,
    Unauthenticated,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    #[serde(rename = "lmsCourseId")]
    pub course_id: CourseId,
    pub folder_name: String,
    pub material: Material,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct CourseFailure {
    #[serde(rename = "lmsCourseId")]
    pub course_id: CourseId,
    pub error: crate::error::Public,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct Assignments {
    pub assignments: Vec<Assignment>,
    pub failures: Vec<CourseFailure>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct Registration {
    pub registered: bool,
}

#[cfg(test)]
mod tests {
    #[test]
    fn identifiers_round_trip_without_interpreting_their_contents() {
        for value in ["", "講義/資料?% #", &"x".repeat(300)] {
            let json = serde_json::json!(value);
            assert_eq!(
                serde_json::from_value::<super::CourseId>(json.clone())
                    .unwrap()
                    .as_ref(),
                value
            );
            assert_eq!(
                serde_json::from_value::<super::MaterialId>(json.clone())
                    .unwrap()
                    .as_ref(),
                value
            );
            assert_eq!(
                serde_json::from_value::<super::ResourceId>(json.clone())
                    .unwrap()
                    .as_ref(),
                value
            );
            assert_eq!(
                serde_json::from_value::<super::GoogleDriveId>(json)
                    .unwrap()
                    .as_ref(),
                value
            );
        }
    }

    #[test]
    fn content_hashes_and_academic_years_have_local_constraints() {
        assert!(super::ContentHash::try_from("a".repeat(64)).is_ok());
        for value in [
            "../hash".to_owned(),
            "A".repeat(64),
            "g".repeat(64),
            "0".repeat(63),
        ] {
            assert!(super::ContentHash::try_from(value).is_err());
        }
        for value in [0, -1, 10000] {
            assert!(super::AcademicYear::try_from(value).is_err());
        }
        for value in [1, 9999] {
            assert!(super::AcademicYear::try_from(value).is_ok());
        }
    }

    #[test]
    fn google_drive_folders_cannot_have_saved_files() {
        assert!(
            serde_json::from_value::<super::GoogleDrive>(serde_json::json!({
                "kind": "folder", "id": "root"
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<super::GoogleDrive>(serde_json::json!({
                "kind": "folder", "id": "root", "savedFile": null
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<super::GoogleDrive>(serde_json::json!({
                "id": "root"
            }))
            .is_err()
        );
    }

    #[test]
    fn material_statuses_cannot_cross_material_kinds() {
        let cases = [
            (
                "material",
                vec!["unviewed", "viewed", "partially-viewed", "unknown"],
            ),
            (
                "report",
                vec![
                    "unviewed",
                    "unsubmitted",
                    "submitted",
                    "resubmission-required",
                    "evaluated",
                    "unknown",
                ],
            ),
            (
                "test",
                vec!["not-started", "in-progress", "completed", "unknown"],
            ),
            (
                "e-learning",
                vec!["not-started", "in-progress", "completed", "unknown"],
            ),
            ("questionnaire", vec!["unanswered", "answered", "unknown"]),
            ("board", vec!["unposted", "evaluated", "unknown"]),
            ("feedback", vec!["unevaluated", "evaluated", "unknown"]),
            ("unknown", vec!["unknown"]),
        ];
        let statuses: std::collections::HashSet<_> = cases
            .iter()
            .flat_map(|(_, statuses)| statuses.iter().copied())
            .collect();
        for (kind, allowed) in cases {
            for status in &statuses {
                let parsed = serde_json::from_value::<super::MaterialKind>(serde_json::json!({
                    "type": kind,
                    "status": status,
                    "resourceAvailability": "available"
                }));
                assert_eq!(parsed.is_ok(), allowed.contains(status), "{kind} {status}");
                if let Ok(parsed) = parsed {
                    let encoded = serde_json::to_value(parsed).unwrap();
                    assert_eq!(encoded["type"], kind);
                    assert_eq!(encoded["status"], *status);
                }
            }
        }
    }

    #[test]
    fn submission_windows_require_at_least_one_bound() {
        let start = chrono::DateTime::from_timestamp(100, 0).unwrap();
        let due = chrono::DateTime::from_timestamp(200, 0).unwrap();
        assert!(super::SubmissionWindow::new(None, None).is_err());
        for (starts_at, due_at) in [
            (Some(start), None),
            (None, Some(due)),
            (Some(start), Some(start)),
            (Some(start), Some(due)),
        ] {
            let window = super::SubmissionWindow::new(starts_at, due_at).unwrap();
            assert_eq!(window.starts_at(), starts_at);
            assert_eq!(window.due_at(), due_at);
        }
        assert!(serde_json::from_value::<super::SubmissionWindow>(serde_json::json!({})).is_err());
    }

    #[test]
    fn source_urls_preserve_the_spelling_supplied_by_the_source() {
        let value = "https://EXAMPLE.com:443/file?key=a%2fb";
        let url = serde_json::from_value::<super::WebUrl>(serde_json::json!(value)).unwrap();
        assert_eq!(url.as_ref(), value);
        assert_eq!(serde_json::to_value(url).unwrap(), value);
    }
}
