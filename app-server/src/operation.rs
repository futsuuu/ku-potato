mod session;

use futures_util::StreamExt as _;
use tracing::Instrument as _;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Archive(#[from] crate::archive::Error),
    #[error(transparent)]
    BrowserWorker(#[from] crate::browser_worker::Error),
    #[error("The browser worker could not establish a KU-LMS session after SSO cookie refresh")]
    LmsSessionUnavailable,
    #[error(transparent)]
    UserBrowser(#[from] crate::user_browser::Error),
    #[error(transparent)]
    Drive(#[from] crate::drive::Error),
    #[error(transparent)]
    Files(#[from] crate::files::Error),
    #[error("The operation was cancelled because the server is shutting down")]
    Cancelled,
    #[error("The operation timed out")]
    Timeout,
    #[error("Invalid operation snapshot: {0}")]
    InvalidSnapshot(&'static str),
    #[error("Could not encode the operation result: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("A background task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Request {
    Login {
        provider: crate::user_browser::Provider,
        interactive: bool,
    },
    CheckAuthentication(crate::user_browser::Provider),
    RegisterWebAuthnCredential {
        interactive: bool,
    },
    DeleteWebAuthnCredential,
    Courses(crate::model::SyncPolicy),
    Materials {
        course: crate::model::CourseId,
        policy: crate::model::SyncPolicy,
    },
    Assignments {
        courses: Vec<crate::model::CourseId>,
        policy: crate::model::SyncPolicy,
    },
    Detail {
        material: crate::model::MaterialId,
        policy: crate::model::SyncPolicy,
    },
    Download {
        material: crate::model::MaterialId,
        resource: crate::model::ResourceId,
    },
    DownloadGoogleDrive {
        link: google_drive::link::File,
    },
    ListGoogleDriveFolder {
        link: google_drive::link::Folder,
        policy: crate::model::SyncPolicy,
    },
}

enum FileTarget {
    Lms {
        retrieval: crate::archive::ResourceRetrieval,
        resource: crate::model::ResourceId,
    },
    GoogleDrive {
        file: crate::model::GoogleDriveId,
    },
}

struct FilePublication<'a> {
    _guard: tokio::sync::MutexGuard<'a, ()>,
    staged: crate::files::StagedFile,
}

enum Execution<'a> {
    Complete(serde_json::Value),
    Publish {
        target: FileTarget,
        publication: FilePublication<'a>,
    },
}

pub(crate) enum SavedFileLookup<'a> {
    Lms {
        material: &'a crate::model::MaterialId,
        resource: &'a crate::model::ResourceId,
    },
    GoogleDrive(&'a crate::model::GoogleDriveId),
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum OpenSavedFileError {
    #[error(transparent)]
    Archive(#[from] crate::archive::Error),
    #[error(transparent)]
    Files(#[from] crate::files::Error),
}

impl Request {
    fn allows_interaction(&self) -> bool {
        matches!(
            self,
            Self::Login {
                interactive: true,
                ..
            } | Self::RegisterWebAuthnCredential { interactive: true }
        )
    }

    fn changes_authentication(&self) -> bool {
        matches!(
            self,
            Self::Login { .. }
                | Self::CheckAuthentication(_)
                | Self::RegisterWebAuthnCredential { .. }
                | Self::DeleteWebAuthnCredential
        )
    }

    fn policy(&self) -> crate::model::SyncPolicy {
        match self {
            Self::Courses(policy)
            | Self::Materials { policy, .. }
            | Self::Assignments { policy, .. }
            | Self::Detail { policy, .. }
            | Self::ListGoogleDriveFolder { policy, .. } => *policy,
            _ => crate::model::SyncPolicy::Always,
        }
    }

    fn require_synchronization(&mut self) {
        match self {
            Self::Courses(policy)
            | Self::Materials { policy, .. }
            | Self::Assignments { policy, .. }
            | Self::Detail { policy, .. }
            | Self::ListGoogleDriveFolder { policy, .. } => {
                *policy = crate::model::SyncPolicy::Always
            }
            _ => (),
        }
    }
}

fn encode_path_segment(value: &str) -> percent_encoding::PercentEncode<'_> {
    const PATH_SEGMENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'~');
    percent_encoding::utf8_percent_encode(value, PATH_SEGMENT)
}

struct CourseSynchronization {
    position: usize,
    course: crate::model::CourseId,
    result: Result<crate::model::CourseMaterials, Error>,
}

#[derive(Clone, Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    Waiting,
    Authenticating,
    Registering,
    FetchingCourses,
    FetchingMaterials,
    FetchingMaterialDetail,
    FetchingResources,
    Downloading,
    Saving,
    Completed,
}

#[derive(Clone, Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: Stage,
    pub completed: usize,
    pub total: usize,
    #[serde(rename = "lmsCourseId", skip_serializing_if = "Option::is_none")]
    pub course: Option<crate::model::CourseId>,
}

#[derive(Clone, Debug)]
pub enum Update {
    Running(Progress),
    Finished(Result<serde_json::Value, crate::error::Public>),
}

enum Archived {
    Complete(serde_json::Value),
    Preview(serde_json::Value),
}

pub struct Observation {
    pub preview: Option<serde_json::Value>,
    pub updates: tokio::sync::watch::Receiver<Update>,
}

impl Observation {
    fn finished(result: Result<serde_json::Value, crate::error::Public>) -> Self {
        Self {
            preview: None,
            updates: tokio::sync::watch::channel(Update::Finished(result)).1,
        }
    }
}

fn needs_detail_sync(detail: &crate::model::Detail) -> bool {
    if detail.material.archived || !detail.material.material_link_available {
        return false;
    }
    // Extend this list as browser-worker implements detail retrieval for more material kinds.
    match detail.material.kind {
        crate::model::MaterialKind::Material { .. } => detail.material.retrieved_at.is_none(),
        crate::model::MaterialKind::Report { .. } => detail.report.is_none(),
        crate::model::MaterialKind::Test { .. } => detail.test_overview.is_none(),
        crate::model::MaterialKind::Questionnaire { .. } => detail.questionnaire.is_none(),
        _ => false,
    }
}

#[derive(Default)]
struct AuthenticationCache {
    kogakuin_sso: crate::model::Authentication,
    google: crate::model::Authentication,
}

pub struct Options {
    pub temporary_directory: std::path::PathBuf,
    pub job_timeout: std::time::Duration,
    pub course_concurrency: std::num::NonZeroUsize,
}

pub struct Coordinator {
    pub archive: crate::archive::Store,
    pub files: crate::files::Store,
    browser_worker: crate::browser_worker::Client,
    pub(crate) user_browser: crate::user_browser::Client,
    options: Options,
    active: tokio::sync::Mutex<
        std::collections::HashMap<Request, tokio::sync::watch::Receiver<Update>>,
    >,
    authentication: tokio::sync::RwLock<AuthenticationCache>,
    authentication_gate: tokio::sync::RwLock<()>,
    session_refresh: tokio::sync::Mutex<()>,
    file_persistence: tokio::sync::Mutex<()>,
    tasks: tokio_util::task::TaskTracker,
    stop: tokio_util::sync::CancellationToken,
}

impl Coordinator {
    pub fn new(
        archive: crate::archive::Store,
        files: crate::files::Store,
        browser_worker: crate::browser_worker::Client,
        user_browser: crate::user_browser::Client,
        options: Options,
    ) -> Self {
        Self {
            archive,
            files,
            browser_worker,
            user_browser,
            options,
            active: Default::default(),
            authentication: Default::default(),
            authentication_gate: Default::default(),
            session_refresh: Default::default(),
            file_persistence: Default::default(),
            tasks: Default::default(),
            stop: Default::default(),
        }
    }

    pub async fn cached_authentication(
        &self,
        provider: crate::user_browser::Provider,
    ) -> crate::model::Authentication {
        let authentication = self.authentication.read().await;
        match provider {
            crate::user_browser::Provider::KogakuinSso => authentication.kogakuin_sso,
            crate::user_browser::Provider::Google => authentication.google,
        }
    }

    async fn set_authentication(
        &self,
        provider: crate::user_browser::Provider,
        state: crate::model::Authentication,
    ) {
        let mut authentication = self.authentication.write().await;
        match provider {
            crate::user_browser::Provider::KogakuinSso => authentication.kogakuin_sso = state,
            crate::user_browser::Provider::Google => authentication.google = state,
        }
    }
}

#[tokio::test]
async fn cached_authentication_keeps_each_provider_independent() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    for provider in [
        crate::user_browser::Provider::KogakuinSso,
        crate::user_browser::Provider::Google,
    ] {
        assert!(matches!(
            operations.cached_authentication(provider).await,
            crate::model::Authentication::Unknown
        ));
    }
    for (provider, other) in [
        (
            crate::user_browser::Provider::KogakuinSso,
            crate::user_browser::Provider::Google,
        ),
        (
            crate::user_browser::Provider::Google,
            crate::user_browser::Provider::KogakuinSso,
        ),
    ] {
        operations
            .set_authentication(other, crate::model::Authentication::Authenticated)
            .await;
        operations
            .set_authentication(provider, crate::model::Authentication::Unauthenticated)
            .await;
        assert!(matches!(
            operations.cached_authentication(provider).await,
            crate::model::Authentication::Unauthenticated
        ));
        assert!(matches!(
            operations.cached_authentication(other).await,
            crate::model::Authentication::Authenticated
        ));
    }
    operations.shutdown().await;
}

impl Coordinator {
    pub async fn observe_or_start(
        self: &std::sync::Arc<Self>,
        mut request: Request,
    ) -> Observation {
        if let Request::Assignments { courses, .. } = &mut request {
            let mut seen = std::collections::HashSet::new();
            courses.retain(|id| seen.insert(id.clone()));
        }
        let preview = if request.policy() == crate::model::SyncPolicy::Always {
            None
        } else {
            match self.load_from_archive(&request).await {
                Ok(Archived::Complete(value)) => return Observation::finished(Ok(value)),
                Ok(Archived::Preview(value)) => Some(value),
                Err(Error::Archive(crate::archive::Error::Missing))
                    if request.policy() == crate::model::SyncPolicy::Auto =>
                {
                    None
                }
                Err(error) => {
                    if !matches!(error, Error::Archive(crate::archive::Error::Missing)) {
                        tracing::warn!(error = %error, "could not load saved operation result");
                    }
                    return Observation::finished(Err(crate::error::Public::from(&error)));
                }
            }
        };
        request.require_synchronization();
        Observation {
            preview,
            updates: self.synchronize(request).await,
        }
    }

    async fn synchronize(
        self: &std::sync::Arc<Self>,
        request: Request,
    ) -> tokio::sync::watch::Receiver<Update> {
        let mut active = self.active.lock().await;
        if let Some(receiver) = active.get(&request) {
            return receiver.clone();
        }
        let (sender, receiver) = tokio::sync::watch::channel(Update::Running(Progress {
            stage: Stage::Waiting,
            completed: 0,
            total: 0,
            course: None,
        }));
        active.insert(request.clone(), receiver.clone());
        let operations = self.clone();
        self.tasks.spawn(
            async move {
                let timeout = if request.allows_interaction() {
                    std::time::Duration::from_secs(600)
                } else {
                    operations.options.job_timeout
                };
                let result = operations.run_operation(&request, &sender, timeout).await;
                if let Err(error) = &result {
                    if crate::error::Public::from(error).reason == crate::error::Reason::Cancelled {
                        tracing::info!("operation cancelled");
                    } else {
                        tracing::Span::current().record("otel.status_code", "ERROR");
                        tracing::warn!(error = %error, "operation failed");
                    }
                    if let Error::UserBrowser(crate::user_browser::Error::AuthenticationRequired(
                        provider,
                    )) = error
                    {
                        operations
                            .set_authentication(
                                *provider,
                                crate::model::Authentication::Unauthenticated,
                            )
                            .await;
                    }
                }
                sender.send_replace(Update::Finished(
                    result.map_err(|error| crate::error::Public::from(&error)),
                ));
                operations.active.lock().await.remove(&request);
            }
            .instrument(tracing::info_span!(
                "operation.execute",
                otel.status_code = tracing::field::Empty
            )),
        );
        receiver
    }

    pub async fn shutdown(&self) {
        self.stop.cancel();
        self.tasks.close();
        self.tasks.wait().await;
    }

    pub(crate) async fn open_saved_file(
        &self,
        lookup: SavedFileLookup<'_>,
    ) -> Result<crate::files::OpenedFile, OpenSavedFileError> {
        let _guard = self.file_persistence.lock().await;
        let metadata = match lookup {
            SavedFileLookup::Lms { material, resource } => {
                self.archive.saved_file(material, resource).await?
            }
            SavedFileLookup::GoogleDrive(file) => {
                self.archive.google_drive_saved_file(file).await?
            }
        };
        Ok(self.files.open_file(metadata).await?)
    }

    async fn prepare_file_publication(
        &self,
        source: crate::files::Source,
    ) -> Result<FilePublication<'_>, Error> {
        let files = self.files.clone();
        let staged = self
            .tasks
            .spawn(async move { files.stage_file(source).await })
            .await??;
        Ok(FilePublication {
            _guard: self.file_persistence.lock().await,
            staged,
        })
    }

    async fn publish_saved_file(
        &self,
        target: &FileTarget,
        publication: FilePublication<'_>,
    ) -> Result<crate::model::SavedFile, Error> {
        let file = self.files.publish_file(publication.staged).await?;
        let result = match target {
            FileTarget::Lms {
                retrieval,
                resource,
            } => {
                self.archive
                    .replace_saved_file(retrieval.clone(), resource, &file)
                    .await
            }
            FileTarget::GoogleDrive { file: id } => {
                self.archive
                    .replace_google_drive_saved_file(id, &file)
                    .await
            }
        };
        match result {
            Ok(previous) => {
                if let Some(previous) = previous
                    && previous.content_hash != file.content_hash
                {
                    self.remove_unreferenced_content(&previous.content_hash)
                        .await;
                }
                Ok(file)
            }
            Err(error) => {
                self.remove_unreferenced_content(&file.content_hash).await;
                Err(error.into())
            }
        }
    }

    #[cfg(test)]
    async fn save_file(
        &self,
        target: FileTarget,
        source: crate::files::Source,
    ) -> Result<crate::model::SavedFile, Error> {
        let publication = self.prepare_file_publication(source).await?;
        self.publish_saved_file(&target, publication).await
    }
}

#[tokio::test]
async fn shutdown_cancels_pending_work_instead_of_reporting_a_timeout() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let guard = operations.authentication_gate.write().await;
    let mut observation = operations
        .observe_or_start(Request::Login {
            provider: crate::user_browser::Provider::Google,
            interactive: true,
        })
        .await
        .updates;
    operations.shutdown().await;
    observation.changed().await.unwrap();
    let Update::Finished(Err(error)) = observation.borrow().clone() else {
        panic!("shutdown did not terminate pending work");
    };
    assert_eq!(error.reason, crate::error::Reason::Cancelled);
    assert_eq!(
        error.message,
        "The operation was cancelled because the server is shutting down"
    );
    drop(guard);
}

#[tokio::test]
async fn file_replacement_removes_only_content_without_remaining_references() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let retrieval = resource_retrieval(&operations).await;
    let save = |resource: &str, content: &[u8]| {
        operations.save_file(
            FileTarget::Lms {
                retrieval: retrieval.clone(),
                resource: resource.to_owned().into(),
            },
            source(content),
        )
    };
    let original = save("SRS1", b"original").await.unwrap();
    let same = save("SRS1", b"original").await.unwrap();
    assert_eq!(original.content_hash, same.content_hash);
    materialize_saved_content(&operations.files, original.clone())
        .await
        .unwrap();
    save("SRS2", b"original").await.unwrap();
    let updated = save("SRS1", b"updated").await.unwrap();
    assert_ne!(original.content_hash, updated.content_hash);
    materialize_saved_content(&operations.files, original.clone())
        .await
        .unwrap();
    let (first, second) = tokio::join!(save("SRS1", b"final"), save("SRS2", b"updated"));
    let first = first.unwrap();
    let second = second.unwrap();
    assert!(matches!(
        materialize_saved_content(&operations.files, original.clone()).await,
        Err(crate::files::Error::Missing)
    ));
    assert_eq!(
        std::fs::read(
            materialize_saved_content(&operations.files, second)
                .await
                .unwrap()
        )
        .unwrap(),
        b"updated"
    );
    assert_eq!(
        std::fs::read(
            materialize_saved_content(&operations.files, first)
                .await
                .unwrap()
        )
        .unwrap(),
        b"final"
    );
    assert!(
        !operations
            .archive
            .references_content(&original.content_hash)
            .await
            .unwrap()
    );
    operations.shutdown().await;
}

#[tokio::test]
async fn read_handles_remain_valid_after_both_sources_replace_shared_content() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let retrieval = resource_retrieval(&operations).await;
    let resource: crate::model::ResourceId = "SRS1".to_owned().into();
    let drive_id: crate::model::GoogleDriveId = "drive_file".to_owned().into();
    let save_lms = |content: &[u8]| {
        operations.save_file(
            FileTarget::Lms {
                retrieval: retrieval.clone(),
                resource: resource.clone(),
            },
            source(content),
        )
    };
    let save_drive = |content: &[u8]| {
        operations.save_file(
            FileTarget::GoogleDrive {
                file: drive_id.clone(),
            },
            source(content),
        )
    };
    let original = save_lms(b"shared").await.unwrap();
    let drive = save_drive(b"shared").await.unwrap();
    assert_eq!(original.content_hash, drive.content_hash);
    let old_lms = operations
        .open_saved_file(SavedFileLookup::Lms {
            material: &retrieval.material_id,
            resource: &resource,
        })
        .await
        .unwrap();
    save_lms(b"lms update").await.unwrap();
    let old_drive = operations
        .open_saved_file(SavedFileLookup::GoogleDrive(&drive_id))
        .await
        .unwrap();
    let updated = save_drive(b"drive update").await.unwrap();
    assert!(matches!(
        operations.files.open_file(original).await,
        Err(crate::files::Error::Missing)
    ));
    for opened in [old_lms, old_drive] {
        assert_eq!(
            std::fs::read(operations.files.materialize(opened).await.unwrap()).unwrap(),
            b"shared"
        );
    }
    let current = operations
        .open_saved_file(SavedFileLookup::GoogleDrive(&drive_id))
        .await
        .unwrap();
    assert_eq!(current.metadata.content_hash, updated.content_hash);
    operations.shutdown().await;
}

#[tokio::test]
async fn lms_downloads_return_drive_links_without_google_authentication() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    fixture
        .service
        .google_authentication_required
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let operations = fixture.operations().await;
    let mut updates = operations
        .observe_or_start(Request::Download {
            material: "MAT1".to_owned().into(),
            resource: "SRS1".to_owned().into(),
        })
        .await
        .updates;
    updates
        .wait_for(|update| matches!(update, Update::Finished(_)))
        .await
        .unwrap();
    let Update::Finished(Ok(result)) = updates.borrow().clone() else {
        panic!("Expected an external link")
    };
    assert_eq!(result["type"], "external");
    assert_eq!(
        result["url"],
        "https://drive.google.com/file/d/example/view"
    );
    assert!(matches!(
        operations
            .archive
            .saved_file(&"MAT1".to_owned().into(), &"SRS1".to_owned().into())
            .await,
        Err(crate::archive::Error::Missing)
    ));
    operations.shutdown().await;
}

#[tokio::test]
async fn failed_file_replacements_discard_new_content_but_keep_shared_content() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let retrieval = resource_retrieval(&operations).await;
    let save = |retrieval: crate::archive::ResourceRetrieval, content: &[u8]| {
        operations.save_file(
            FileTarget::Lms {
                retrieval,
                resource: "SRS1".to_owned().into(),
            },
            source(content),
        )
    };
    let missing = crate::archive::ResourceRetrieval {
        id: "missing".into(),
        ..retrieval.clone()
    };
    let original = save(retrieval, b"original").await.unwrap();
    assert!(save(missing.clone(), b"orphan").await.is_err());
    assert!(save(missing, b"original").await.is_err());
    let saved = operations
        .archive
        .saved_file(&"MAT1".to_owned().into(), &"SRS1".to_owned().into())
        .await
        .unwrap();
    assert_eq!(saved.content_hash, original.content_hash);
    assert_eq!(
        std::fs::read(
            materialize_saved_content(&operations.files, saved)
                .await
                .unwrap()
        )
        .unwrap(),
        b"original"
    );
    assert_eq!(
        std::fs::read_dir(fixture.temporary.path().join("resources"))
            .unwrap()
            .count(),
        1
    );
    operations.shutdown().await;
}

#[tokio::test]
async fn canceled_save_does_not_publish_staged_content() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let operations = fixture.operations().await;
    let file: crate::model::GoogleDriveId = "drive_file".to_owned().into();
    let root = fixture.temporary.path().join("resources");
    let guard = operations.file_persistence.lock().await;
    let mut saving = Box::pin(operations.save_file(
        FileTarget::GoogleDrive { file: file.clone() },
        source(b"old"),
    ));
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::select! {
            result = &mut saving => panic!("publication completed while locked: {result:?}"),
            () = async {
                while std::fs::read_dir(&root).unwrap().count() == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            } => (),
        }
    })
    .await
    .expect("the file should stage while publication is locked");
    drop(saving);
    drop(guard);
    operations.shutdown().await;
    assert!(matches!(
        operations.archive.google_drive_saved_file(&file).await,
        Err(crate::archive::Error::Missing)
    ));
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
}

#[tokio::test]
async fn download_waits_for_publication_past_the_job_timeout() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    let root = fixture.temporary.path().join("resources");
    let job_timeout = std::time::Duration::from_secs(1);
    let mut operations = fixture.operations().await;
    std::sync::Arc::get_mut(&mut operations)
        .unwrap()
        .options
        .job_timeout = job_timeout;
    let material: crate::model::MaterialId = "MAT1".to_owned().into();
    let resource: crate::model::ResourceId = "SRS1".to_owned().into();
    let guard = operations.file_persistence.lock().await;
    let mut updates = operations
        .observe_or_start(Request::Download {
            material: material.clone(),
            resource: resource.clone(),
        })
        .await
        .updates;
    updates
        .wait_for(|update| {
            matches!(
                update,
                Update::Running(Progress {
                    stage: Stage::Saving,
                    ..
                }) | Update::Finished(_)
            )
        })
        .await
        .unwrap();
    assert!(matches!(*updates.borrow(), Update::Running(_)));
    let connection = operations.archive.lock_connection().await;
    drop(guard);

    tokio::time::timeout(job_timeout, async {
        while !std::fs::read_dir(&root).unwrap().any(|entry| {
            entry
                .unwrap()
                .path()
                .extension()
                .is_some_and(|ext| ext == "zst")
        }) {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("publication should begin while the database writer is locked");
    assert!(
        tokio::time::timeout(
            job_timeout,
            updates.wait_for(|update| matches!(update, Update::Finished(_)))
        )
        .await
        .is_err(),
        "publication is still blocked: {:?}",
        *updates.borrow()
    );
    connection.rollback().await.unwrap();
    let finished = updates
        .wait_for(|update| matches!(update, Update::Finished(_)))
        .await
        .unwrap()
        .clone();
    assert!(matches!(finished, Update::Finished(Ok(_))), "{finished:?}");
    let file = operations
        .archive
        .saved_file(&material, &resource)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(
            materialize_saved_content(&operations.files, file)
                .await
                .unwrap()
        )
        .unwrap(),
        b"hello"
    );
    operations.shutdown().await;
}

#[cfg(test)]
async fn materialize_saved_content(
    files: &crate::files::Store,
    metadata: crate::model::SavedFile,
) -> Result<std::path::PathBuf, crate::files::Error> {
    files.materialize(files.open_file(metadata).await?).await
}

#[cfg(test)]
fn source(content: &[u8]) -> crate::files::Source {
    use std::io::Write as _;
    let mut source = tempfile::NamedTempFile::new().unwrap();
    source.write_all(content).unwrap();
    crate::files::Source {
        temporary_file: source,
        original_filename: "file.txt".into(),
    }
}

#[cfg(test)]
async fn resource_retrieval(operations: &Coordinator) -> crate::archive::ResourceRetrieval {
    let mut snapshot = operations
        .browser_worker
        .fetch_material_contents(&"MAT1".to_owned().into(), None)
        .await
        .unwrap();
    let Some(crate::model::MaterialContent::Resources(resources)) =
        &mut snapshot.contents.as_mut().unwrap().detail
    else {
        panic!("expected resource list in fixture");
    };
    let mut second = resources[0].clone();
    second.id = "SRS2".to_owned().into();
    resources.push(second);
    operations.archive.append(snapshot).await.unwrap().unwrap()
}

impl Coordinator {
    async fn remove_unreferenced_content(&self, hash: &crate::model::ContentHash) {
        let result = async {
            if !self.archive.references_content(hash).await? {
                self.files.remove_content(hash).await?;
            }
            Ok::<_, Error>(())
        }
        .await;
        if let Err(error) = result {
            tracing::warn!(
                error = %error,
                content_hash = hash.as_ref(),
                "could not remove unreferenced content"
            );
        }
    }

    async fn run_operation(
        &self,
        request: &Request,
        sender: &tokio::sync::watch::Sender<Update>,
        timeout: std::time::Duration,
    ) -> Result<serde_json::Value, Error> {
        let execution = tokio::select! {
            _ = self.stop.cancelled() => Err(Error::Cancelled),
            result = tokio::time::timeout(timeout, self.execute_locked(request, sender)) => {
                result.unwrap_or(Err(Error::Timeout))
            }
        }?;
        match execution {
            Execution::Complete(value) => Ok(value),
            Execution::Publish {
                target,
                publication,
            } => {
                let file = self
                    .publish_saved_file(&target, publication)
                    .instrument(tracing::info_span!("operation.save_file"))
                    .await?;
                match target {
                    FileTarget::Lms {
                        retrieval,
                        resource,
                    } => Ok(serde_json::to_value(crate::model::Download::File {
                        file,
                        download_url: format!(
                            "/materials/{}/resources/{}/file",
                            encode_path_segment(retrieval.material_id.as_ref()),
                            encode_path_segment(resource.as_ref())
                        ),
                    })?),
                    FileTarget::GoogleDrive { file: id } => {
                        Ok(serde_json::to_value(crate::model::GoogleDriveDownload {
                            file,
                            download_url: format!(
                                "/google-drive/files/{}/file",
                                encode_path_segment(id.as_ref())
                            ),
                        })?)
                    }
                }
            }
        }
    }

    async fn execute_locked(
        &self,
        request: &Request,
        sender: &tokio::sync::watch::Sender<Update>,
    ) -> Result<Execution<'_>, Error> {
        if request.changes_authentication() {
            let _guard = self.authentication_gate.write().await;
            self.execute(request, sender).await
        } else {
            let _guard = self.authentication_gate.read().await;
            self.execute(request, sender).await
        }
    }

    async fn load_from_archive(&self, request: &Request) -> Result<Archived, Error> {
        let value = match request {
            Request::Courses(_) => serde_json::to_value(self.archive.courses().await?)?,
            Request::ListGoogleDriveFolder { link, .. } => {
                let folder_id = link.id().to_owned().into();
                serde_json::to_value(self.archive.google_drive_folder(&folder_id).await?)?
            }
            Request::Materials { course, .. } => {
                serde_json::to_value(self.archive.course_materials(course).await?)?
            }
            Request::Detail { material, policy } => {
                let detail = self.load_material_detail(material).await?;
                if *policy == crate::model::SyncPolicy::Auto && needs_detail_sync(&detail) {
                    return Ok(Archived::Preview(serde_json::to_value(detail)?));
                }
                serde_json::to_value(detail)?
            }
            Request::Assignments { courses, policy } => {
                let courses = if courses.is_empty() {
                    self.archive
                        .courses()
                        .await?
                        .into_iter()
                        .filter_map(|course| course.id().cloned())
                        .collect()
                } else {
                    courses.clone()
                };
                let mut listings = Vec::new();
                let mut failures = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for course in courses {
                    if !seen.insert(course.clone()) {
                        continue;
                    }
                    match self.archive.course_materials(&course).await {
                        Ok(materials) => listings.push(materials),
                        Err(crate::archive::Error::Missing)
                            if *policy == crate::model::SyncPolicy::Auto =>
                        {
                            return Err(Error::Archive(crate::archive::Error::Missing));
                        }
                        Err(error) => {
                            tracing::warn!(
                                error = %error,
                                course_id = course.as_ref(),
                                "could not read saved course materials"
                            );
                            failures.push(crate::model::CourseFailure {
                                course_id: course,
                                error: crate::error::Public::from(&error),
                            });
                        }
                    }
                }
                serde_json::to_value(collect_assignments(listings, failures))?
            }
            _ => return Err(Error::Archive(crate::archive::Error::Missing)),
        };
        Ok(Archived::Complete(value))
    }

    async fn load_material_detail(
        &self,
        material: &crate::model::MaterialId,
    ) -> Result<crate::model::Detail, crate::archive::Error> {
        let mut detail = self.archive.material_detail(material).await?;
        for resource in &mut detail.resources {
            let crate::model::ResourceContent::External { url } = &resource.content else {
                continue;
            };
            resource.google_drive = match google_drive::link::Link::parse(url.as_ref()) {
                Some(google_drive::link::Link::File(link)) => {
                    let id = link.id().to_owned().into();
                    let saved_file = self.archive.find_google_drive_saved_file(&id).await?;
                    Some(crate::model::GoogleDrive::File { id, saved_file })
                }
                Some(google_drive::link::Link::Folder(link)) => {
                    Some(crate::model::GoogleDrive::Folder {
                        id: link.id().to_owned().into(),
                    })
                }
                None => None,
            };
        }
        Ok(detail)
    }

    async fn synchronize_materials(
        &self,
        course: &crate::model::CourseId,
    ) -> Result<crate::model::CourseMaterials, Error> {
        self.archive
            .append(
                self.with_lms_session(|| self.browser_worker.fetch_course_materials(course))
                    .await?,
            )
            .await?;
        Ok(self.archive.course_materials(course).await?)
    }

    async fn execute(
        &self,
        request: &Request,
        sender: &tokio::sync::watch::Sender<Update>,
    ) -> Result<Execution<'_>, Error> {
        let result = match request {
            Request::Login {
                provider,
                interactive,
            } => {
                report_stage(sender, Stage::Authenticating);
                self.user_browser.login(*provider, *interactive).await?;
                self.set_authentication(*provider, crate::model::Authentication::Authenticated)
                    .await;
                serde_json::to_value(crate::model::Authentication::Authenticated)?
            }
            Request::CheckAuthentication(provider) => {
                report_stage(sender, Stage::Authenticating);
                let state = self.user_browser.authentication_status(*provider).await?;
                self.set_authentication(*provider, state).await;
                serde_json::to_value(state)?
            }
            Request::RegisterWebAuthnCredential { interactive } => {
                report_stage(sender, Stage::Registering);
                self.user_browser
                    .register_web_authn_credential(*interactive)
                    .await?;
                serde_json::to_value(crate::model::Registration { registered: true })?
            }
            Request::DeleteWebAuthnCredential => {
                self.user_browser.delete_web_authn_credential().await?;
                serde_json::to_value(crate::model::Registration { registered: false })?
            }
            Request::Courses(_) => {
                report_stage(sender, Stage::FetchingCourses);
                self.archive
                    .append(
                        self.with_lms_session(|| self.browser_worker.fetch_courses())
                            .await?,
                    )
                    .await?;
                serde_json::to_value(self.archive.courses().await?)?
            }
            Request::Materials { course, .. } => {
                report_stage(sender, Stage::FetchingMaterials);
                serde_json::to_value(self.synchronize_materials(course).await?)?
            }
            Request::Assignments { courses, .. } => {
                let courses = if courses.is_empty() {
                    report_stage(sender, Stage::FetchingCourses);
                    let snapshot = self
                        .with_lms_session(|| self.browser_worker.fetch_courses())
                        .await?;
                    let courses = snapshot
                        .courses
                        .as_ref()
                        .ok_or(Error::InvalidSnapshot("course listing"))?
                        .entries
                        .iter()
                        .filter_map(|course| course.id().cloned())
                        .collect();
                    self.archive.append(snapshot).await?;
                    courses
                } else {
                    courses.clone()
                };
                let mut seen = std::collections::HashSet::new();
                let courses: Vec<_> = courses
                    .into_iter()
                    .filter(|course| seen.insert(course.clone()))
                    .collect();
                let total = courses.len();
                let mut pending = futures_util::stream::iter(courses.into_iter().enumerate().map(
                    |(position, course)| async move {
                        let result = self.synchronize_materials(&course).await;
                        CourseSynchronization {
                            position,
                            course,
                            result,
                        }
                    },
                ))
                .buffer_unordered(self.options.course_concurrency.get());
                let mut outcomes = Vec::new();
                while let Some(CourseSynchronization {
                    position,
                    course,
                    result,
                }) = pending.next().await
                {
                    let result = match result {
                        Err(error)
                            if crate::error::Public::from(&error).reason
                                == crate::error::Reason::AuthenticationRequired =>
                        {
                            return Err(error);
                        }
                        result => result,
                    };
                    sender.send_replace(Update::Running(Progress {
                        stage: Stage::FetchingMaterials,
                        completed: outcomes.len() + 1,
                        total,
                        course: Some(course.clone()),
                    }));
                    outcomes.push(CourseSynchronization {
                        position,
                        course,
                        result,
                    });
                }
                outcomes.sort_by_key(|outcome| outcome.position);
                let mut listings = Vec::new();
                let mut failures = Vec::new();
                for CourseSynchronization { course, result, .. } in outcomes {
                    match result {
                        Ok(materials) => listings.push(materials),
                        Err(error) => {
                            tracing::warn!(
                                error = %error,
                                course_id = course.as_ref(),
                                "could not synchronize course materials"
                            );
                            failures.push(crate::model::CourseFailure {
                                course_id: course,
                                error: crate::error::Public::from(&error),
                            });
                        }
                    }
                }
                serde_json::to_value(collect_assignments(listings, failures))?
            }
            Request::Detail { material, .. } => {
                report_stage(sender, Stage::FetchingMaterialDetail);
                let preferred = self.archive.find_course_for_material(material).await?;
                self.archive
                    .append(
                        self.with_lms_session(|| {
                            self.browser_worker
                                .fetch_material_contents(material, preferred.as_ref())
                        })
                        .await?,
                    )
                    .await?;
                serde_json::to_value(self.load_material_detail(material).await?)?
            }
            Request::Download { material, resource } => {
                report_stage(sender, Stage::Downloading);
                let preferred = self.archive.find_course_for_material(material).await?;
                let crate::browser_worker::Download { snapshot, outcome } = self
                    .with_lms_session(|| {
                        self.browser_worker.download_resource(
                            material,
                            resource,
                            preferred.as_ref(),
                            &self.options.temporary_directory,
                        )
                    })
                    .await?;
                let retrieval = self.archive.append(snapshot).await?;
                let source = match outcome? {
                    crate::browser_worker::DownloadOutcome::File(source) => source,
                    crate::browser_worker::DownloadOutcome::ExternalUrl(url) => {
                        return Ok(Execution::Complete(serde_json::to_value(
                            crate::model::Download::External { url },
                        )?));
                    }
                };
                report_stage(sender, Stage::Saving);
                let retrieval =
                    retrieval.ok_or(Error::InvalidSnapshot("file without resource retrieval"))?;
                return Ok(Execution::Publish {
                    target: FileTarget::Lms {
                        retrieval,
                        resource: resource.clone(),
                    },
                    publication: self.prepare_file_publication(source).await?,
                });
            }
            Request::ListGoogleDriveFolder { link, .. } => {
                let folder_id = link.id().to_owned().into();
                report_stage(sender, Stage::FetchingResources);
                let client =
                    crate::drive::create_client(self.user_browser.google_cookies().await?)?;
                let listing = client
                    .list_folder(link)
                    .await
                    .map_err(crate::drive::Error::Folder)?;
                report_stage(sender, Stage::Saving);
                self.archive
                    .update_google_drive_folder(&folder_id, listing)
                    .await?;
                serde_json::to_value(self.archive.google_drive_folder(&folder_id).await?)?
            }
            Request::DownloadGoogleDrive { link } => {
                report_stage(sender, Stage::Downloading);
                let client =
                    crate::drive::create_client(self.user_browser.google_cookies().await?)?;
                let source =
                    crate::drive::download_file(&client, link, &self.options.temporary_directory)
                        .await?;
                report_stage(sender, Stage::Saving);
                return Ok(Execution::Publish {
                    target: FileTarget::GoogleDrive {
                        file: link.id().to_owned().into(),
                    },
                    publication: self.prepare_file_publication(source).await?,
                });
            }
        };
        Ok(Execution::Complete(result))
    }
}

#[tokio::test]
async fn google_download_authentication_failure_does_not_invalidate_kogakuin_sso() {
    let fixture = crate::rpc::tests::Fixture::new().await;
    fixture
        .service
        .google_authentication_required
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let operations = fixture.operations().await;
    for provider in [
        crate::user_browser::Provider::KogakuinSso,
        crate::user_browser::Provider::Google,
    ] {
        operations
            .set_authentication(provider, crate::model::Authentication::Authenticated)
            .await;
    }
    let Some(google_drive::link::Link::File(link)) =
        google_drive::link::Link::parse("https://drive.google.com/file/d/example/view")
    else {
        panic!("expected a file link");
    };
    let mut updates = operations
        .observe_or_start(Request::DownloadGoogleDrive { link })
        .await
        .updates;
    updates
        .wait_for(|update| matches!(update, Update::Finished(_)))
        .await
        .unwrap();
    assert!(matches!(
        &*updates.borrow(),
        Update::Finished(Err(error))
            if error.reason == crate::error::Reason::AuthenticationRequired
    ));
    assert!(matches!(
        operations
            .cached_authentication(crate::user_browser::Provider::KogakuinSso)
            .await,
        crate::model::Authentication::Authenticated
    ));
    assert!(matches!(
        operations
            .cached_authentication(crate::user_browser::Provider::Google)
            .await,
        crate::model::Authentication::Unauthenticated
    ));
    operations.shutdown().await;
}

fn report_stage(sender: &tokio::sync::watch::Sender<Update>, stage: Stage) {
    sender.send_replace(Update::Running(Progress {
        stage,
        completed: 0,
        total: 0,
        course: None,
    }));
}

fn collect_assignments(
    listings: Vec<crate::model::CourseMaterials>,
    failures: Vec<crate::model::CourseFailure>,
) -> crate::model::Assignments {
    let mut assignments = Vec::new();
    for listing in listings {
        for folder in listing.folders {
            for material in folder.materials {
                if !matches!(material.kind, crate::model::MaterialKind::Material { .. }) {
                    assignments.push(crate::model::Assignment {
                        course_id: listing.course_id.clone(),
                        folder_name: folder.name.clone(),
                        material,
                    });
                }
            }
        }
    }
    crate::model::Assignments {
        assignments,
        failures,
    }
}
