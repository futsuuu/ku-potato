mod entity;
mod google_drive;
mod ku_lms;
mod mapping;

use sea_orm::ActiveModelTrait as _;
use sea_orm::ConnectionTrait as _;
use sea_orm::EntityTrait as _;
use sea_orm::TransactionTrait as _;

const SCHEMA: &str = include_str!("../../spec/app-server/schema.sql");

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No saved data is available")]
    Missing,
    #[error(transparent)]
    Database(#[from] sea_orm::DbErr),
    #[error("Invalid archive data: {0}")]
    InvalidData(&'static str),
    #[error("Invalid archive data: {0}")]
    InvalidValue(#[from] crate::model::InvalidValue),
    #[error("Could not encode or decode archive data: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("The database path must be UTF-8")]
    InvalidPath,
}

#[derive(Clone, Debug)]
pub struct ResourceRetrieval {
    pub id: String,
    pub material_id: crate::model::MaterialId,
}

struct Timestamp {
    retrieved_at_millis: i64,
    logical_millis: i64,
    logical_counter: i64,
}

#[derive(Clone)]
pub struct Store {
    connection: sea_orm::DatabaseConnection,
}

impl Store {
    pub async fn open_path(path: &std::path::Path) -> Result<Self, Error> {
        let path = path.to_str().ok_or(Error::InvalidPath)?;
        let path = percent_encoding::utf8_percent_encode(path, percent_encoding::NON_ALPHANUMERIC);
        Self::open(&format!("sqlite://{path}?mode=rwc")).await
    }

    pub async fn open(url: &str) -> Result<Self, Error> {
        let mut options = sea_orm::ConnectOptions::new(url);
        options.max_connections(1).sqlx_logging(false);
        let connection = sea_orm::Database::connect(options).await?;
        connection
            .execute_unprepared(
                "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;",
            )
            .await?;
        connection.execute_unprepared(SCHEMA).await?;
        Ok(Self { connection })
    }

    #[cfg(test)]
    pub(crate) async fn lock_connection(&self) -> sea_orm::DatabaseTransaction {
        self.connection.begin().await.unwrap()
    }

    pub async fn append(
        &self,
        snapshot: crate::model::Snapshot,
    ) -> Result<Option<ResourceRetrieval>, Error> {
        let transaction = self.connection.begin().await?;
        let timestamp = next_timestamp(&transaction).await?;
        let resource_retrieval = ku_lms::append(&transaction, timestamp, snapshot).await?;
        transaction.commit().await?;
        Ok(resource_retrieval)
    }

    pub async fn courses(&self) -> Result<Vec<crate::model::Course>, Error> {
        let transaction = self.connection.begin().await?;
        ku_lms::courses(&transaction).await
    }

    pub async fn course_materials(
        &self,
        course: &crate::model::CourseId,
    ) -> Result<crate::model::CourseMaterials, Error> {
        let transaction = self.connection.begin().await?;
        ku_lms::course_materials(&transaction, course).await
    }

    pub async fn find_course_for_material(
        &self,
        material: &crate::model::MaterialId,
    ) -> Result<Option<crate::model::CourseId>, Error> {
        ku_lms::find_course_for_material(&self.connection, material).await
    }

    pub async fn material_detail(
        &self,
        material: &crate::model::MaterialId,
    ) -> Result<crate::model::Detail, Error> {
        let transaction = self.connection.begin().await?;
        ku_lms::material_detail(&transaction, material).await
    }

    pub async fn saved_file(
        &self,
        material: &crate::model::MaterialId,
        resource: &crate::model::ResourceId,
    ) -> Result<crate::model::SavedFile, Error> {
        ku_lms::saved_file(&self.connection, material, resource).await
    }

    pub async fn google_drive_saved_file(
        &self,
        file: &crate::model::GoogleDriveId,
    ) -> Result<crate::model::SavedFile, Error> {
        self.find_google_drive_saved_file(file)
            .await?
            .ok_or(Error::Missing)
    }

    pub async fn find_google_drive_saved_file(
        &self,
        file: &crate::model::GoogleDriveId,
    ) -> Result<Option<crate::model::SavedFile>, Error> {
        google_drive::find_saved_file(&self.connection, file).await
    }

    pub async fn replace_google_drive_saved_file(
        &self,
        id: &crate::model::GoogleDriveId,
        file: &crate::model::SavedFile,
    ) -> Result<Option<crate::model::SavedFile>, Error> {
        let transaction = self.connection.begin().await?;
        let timestamp = next_timestamp(&transaction).await?;
        let previous = google_drive::replace_saved_file(&transaction, timestamp, id, file).await?;
        transaction.commit().await?;
        Ok(previous)
    }

    pub async fn update_google_drive_folder(
        &self,
        folder: &crate::model::GoogleDriveId,
        listing: ::google_drive::folder::Listing,
    ) -> Result<(), Error> {
        let transaction = self.connection.begin().await?;
        google_drive::update_folder(&transaction, folder, listing).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn google_drive_folder(
        &self,
        folder: &crate::model::GoogleDriveId,
    ) -> Result<crate::model::GoogleDriveFolderContents, Error> {
        let transaction = self.connection.begin().await?;
        google_drive::folder_contents(&transaction, folder).await
    }

    pub async fn references_content(
        &self,
        hash: &crate::model::ContentHash,
    ) -> Result<bool, Error> {
        Ok(ku_lms::references_content(&self.connection, hash).await?
            || google_drive::references_content(&self.connection, hash).await?)
    }

    pub async fn replace_saved_file(
        &self,
        retrieval: ResourceRetrieval,
        resource: &crate::model::ResourceId,
        file: &crate::model::SavedFile,
    ) -> Result<Option<crate::model::SavedFile>, Error> {
        let transaction = self.connection.begin().await?;
        let timestamp = next_timestamp(&transaction).await?;
        let previous =
            ku_lms::replace_saved_file(&transaction, timestamp, retrieval, resource, file).await?;
        transaction.commit().await?;
        Ok(previous)
    }
}

async fn next_timestamp(connection: &sea_orm::DatabaseTransaction) -> Result<Timestamp, Error> {
    let now = chrono::Utc::now().timestamp_millis().max(0);
    let clock = entity::archive_state::Entity::find_by_id(1)
        .one(connection)
        .await?
        .ok_or(Error::InvalidData("archive clock"))?;
    let timestamp = Timestamp {
        retrieved_at_millis: now,
        logical_millis: now.max(clock.clock_millis),
        logical_counter: if now > clock.clock_millis {
            0
        } else {
            clock
                .clock_counter
                .checked_add(1)
                .ok_or(Error::InvalidData("archive clock overflow"))?
        },
    };
    entity::archive_state::ActiveModel {
        singleton: sea_orm::ActiveValue::Set(1),
        clock_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
        clock_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
    }
    .update(connection)
    .await?;
    Ok(timestamp)
}

#[cfg(test)]
mod tests {
    use sea_orm::ConnectionTrait as _;
    use sea_orm::EntityTrait as _;

    fn course(id: &str) -> crate::model::Course {
        crate::model::Course {
            name: id.into(),
            academic_year: 2026.try_into().unwrap(),
            access: crate::model::Access::Available {
                id: id.to_owned().into(),
            },
            schedule: crate::model::Schedule::Scheduled {
                weekday: 1.try_into().unwrap(),
                period: std::num::NonZeroU32::new(2).unwrap(),
            },
            archived: false,
        }
    }

    fn material(id: &str, name: &str) -> crate::model::Material {
        crate::model::Material {
            id: id.to_owned().into(),
            name: name.into(),
            kind: crate::model::MaterialKind::Material {
                status: crate::model::DocumentStatus::Unviewed,
                resource_availability: crate::model::Availability::Available,
            },
            deadline: crate::model::Deadline::Unlisted,
            material_link_available: true,
            retrieved_at: None,
            archived: false,
        }
    }

    fn listing(materials: Vec<crate::model::Material>) -> crate::model::CourseMaterials {
        crate::model::CourseMaterials {
            course_id: "course1".to_owned().into(),
            folders: vec![crate::model::Folder {
                name: "week 1".into(),
                class_date: None,
                description_html: Some("<p>description</p>".into()),
                materials,
            }],
        }
    }

    fn resource(id: &str) -> crate::model::Resource {
        crate::model::Resource {
            id: id.to_owned().into(),
            name: id.into(),
            status: crate::model::ResourceStatus::Viewed,
            content: crate::model::ResourceContent::File {
                url: Some("https://example.com/download".to_owned().into()),
            },
            registered_on: Some(chrono::NaiveDate::from_ymd_opt(2026, 11, 12).unwrap()),
            first_viewed_on: None,
            description: None,
            archived: false,
            saved_file: None,
            google_drive: None,
        }
    }

    fn snapshot(
        materials: Vec<crate::model::Material>,
        resources: Option<Vec<crate::model::Resource>>,
    ) -> crate::model::Snapshot {
        crate::model::Snapshot {
            courses: Some(crate::model::CourseListing {
                academic_year: 2026.try_into().unwrap(),
                entries: vec![course("course1")],
            }),
            materials: Some(listing(materials)),
            contents: resources.map(|resources| crate::model::MaterialContents {
                material_id: "MAT1".to_owned().into(),
                detail: Some(crate::model::MaterialContent::Resources(resources)),
            }),
        }
    }

    #[tokio::test]
    async fn empty_retrievals_are_not_missing_and_history_is_retained() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        assert!(matches!(store.courses().await, Err(super::Error::Missing)));
        store
            .append(snapshot(
                vec![material("MAT1", "original"), material("MAT2", "removed")],
                Some(vec![resource("SRS1"), resource("SRS2")]),
            ))
            .await
            .unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "updated")],
                Some(vec![resource("SRS1")]),
            ))
            .await
            .unwrap();
        let detail = store
            .material_detail(&"MAT1".to_owned().into())
            .await
            .unwrap();
        assert_eq!(detail.material.name, "updated");
        assert!(!detail.resources[0].archived);
        assert!(detail.resources[1].archived);
        let course_id = "course1".to_owned().into();
        let materials = store.course_materials(&course_id).await.unwrap();
        assert!(materials.folders[0].materials[1].archived);
        store
            .append(snapshot(Vec::new(), Some(Vec::new())))
            .await
            .unwrap();
        let detail = store
            .material_detail(&"MAT1".to_owned().into())
            .await
            .unwrap();
        assert!(detail.material.archived);
        assert!(detail.resources.iter().all(|resource| resource.archived));
        store
            .append(crate::model::Snapshot {
                courses: Some(crate::model::CourseListing {
                    academic_year: 2026.try_into().unwrap(),
                    entries: Vec::new(),
                }),
                materials: None,
                contents: None,
            })
            .await
            .unwrap();
        assert!(store.courses().await.unwrap()[0].archived);
        assert_eq!(
            store.course_materials(&course_id).await.unwrap().folders[0].materials[0].name,
            "updated"
        );
        let empty = super::Store::open("sqlite::memory:").await.unwrap();
        empty
            .append(crate::model::Snapshot {
                courses: Some(crate::model::CourseListing {
                    academic_year: 2026.try_into().unwrap(),
                    entries: Vec::new(),
                }),
                materials: Some(listing(Vec::new())),
                contents: None,
            })
            .await
            .unwrap();
        assert!(empty.courses().await.unwrap().is_empty());
        assert!(
            empty.course_materials(&course_id).await.unwrap().folders[0]
                .materials
                .is_empty()
        );
    }

    #[tokio::test]
    async fn material_lookup_handles_history_beyond_the_sqlite_parameter_limit() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .connection
            .execute_unprepared(
                "WITH RECURSIVE history(counter) AS (
                    VALUES(1) UNION ALL SELECT counter + 1 FROM history WHERE counter < 32768
                )
                INSERT INTO lms_course_material_retrievals
                    (id, retrieved_at, timestamp_millis, timestamp_counter, lms_course_id)
                SELECT printf('historical-%d', counter), 0, 0, counter, 'old-course'
                FROM history;
                INSERT INTO lms_course_material_folders (retrieval_id, position, name)
                SELECT id, 0, 'folder' FROM lms_course_material_retrievals;
                INSERT INTO lms_course_materials
                    (retrieval_id, position, folder_position, lms_material_id, name, type, status,
                     material_link_available, publication_deadline_kind, resource_availability)
                SELECT id, 0, 0, 'MAT1', 'old name', 'material', 'viewed', 1, 'unlisted', 'available'
                FROM lms_course_material_retrievals;",
            )
            .await
            .unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "current name")],
                Some(vec![resource("SRS1")]),
            ))
            .await
            .unwrap();
        let material = "MAT1".to_owned().into();
        let course = "course1".to_owned().into();
        assert_eq!(
            store.find_course_for_material(&material).await.unwrap(),
            Some(course)
        );
        let detail = store.material_detail(&material).await.unwrap();
        assert_eq!(detail.material.name, "current name");
        assert_eq!(detail.resources[0].id.as_ref(), "SRS1");
    }

    #[tokio::test]
    async fn material_detail_does_not_load_unrelated_folders() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .append(snapshot(vec![material("MAT2", "history")], None))
            .await
            .unwrap();
        store
            .connection
            .execute_unprepared("UPDATE lms_course_material_folders SET class_date = 'not a date'")
            .await
            .unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "current")],
                Some(vec![resource("SRS1")]),
            ))
            .await
            .unwrap();

        let detail = store
            .material_detail(&"MAT1".to_owned().into())
            .await
            .unwrap();
        assert_eq!(detail.material.name, "current");
        assert!(!detail.material.archived);
        assert!(detail.material.retrieved_at.is_some());
    }

    #[tokio::test]
    async fn listing_and_detail_restore_metadata_from_the_latest_accessible_observation() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "original")],
                Some(Vec::new()),
            ))
            .await
            .unwrap();
        let deadline = "2026-11-12T00:00:00Z".parse().unwrap();
        let mut accessible = material("MAT1", "last accessible name");
        accessible.deadline = crate::model::Deadline::At { at: deadline };
        store
            .append(snapshot(vec![accessible], None))
            .await
            .unwrap();
        let mut unavailable = material("MAT1", "unavailable placeholder");
        unavailable.kind = crate::model::MaterialKind::Material {
            status: crate::model::DocumentStatus::Viewed,
            resource_availability: crate::model::Availability::Unavailable,
        };
        store
            .append(snapshot(vec![unavailable.clone()], None))
            .await
            .unwrap();

        let mut closed = unavailable;
        closed.name = "closed placeholder".into();
        closed.deadline = crate::model::Deadline::Closed;
        closed.material_link_available = false;
        store.append(snapshot(vec![closed], None)).await.unwrap();

        let detail = store
            .material_detail(&"MAT1".to_owned().into())
            .await
            .unwrap();
        let listing = store
            .course_materials(&"course1".to_owned().into())
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&listing.folders[0].materials[0]).unwrap(),
            serde_json::to_value(&detail.material).unwrap()
        );
        assert_eq!(detail.material.name, "last accessible name");
        assert!(matches!(
            detail.material.deadline,
            crate::model::Deadline::At { at } if at == deadline
        ));
        assert!(matches!(
            detail.material.kind,
            crate::model::MaterialKind::Material {
                status: crate::model::DocumentStatus::Viewed,
                resource_availability: crate::model::Availability::Unavailable,
            }
        ));
        assert!(detail.material.archived);
        assert!(!detail.material.material_link_available);
    }

    #[tokio::test]
    async fn failed_snapshots_and_file_references_roll_back_atomically() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "original")],
                Some(Vec::new()),
            ))
            .await
            .unwrap();
        let clock = super::entity::archive_state::Entity::find_by_id(1)
            .one(&store.connection)
            .await
            .unwrap()
            .unwrap();
        assert!(
            store
                .append(snapshot(
                    vec![material("MAT1", "corrupted")],
                    Some(vec![resource("SRS1"), resource("SRS1")])
                ))
                .await
                .is_err()
        );
        assert_eq!(
            store
                .material_detail(&"MAT1".to_owned().into())
                .await
                .unwrap()
                .material
                .name,
            "original"
        );
        assert_eq!(
            super::entity::archive_state::Entity::find_by_id(1)
                .one(&store.connection)
                .await
                .unwrap()
                .unwrap(),
            clock
        );
        let metadata = crate::model::SavedFile {
            content_hash: "0".repeat(64).try_into().unwrap(),
            original_filename: "file.pdf".into(),
            original_size: 10,
        };
        assert!(
            store
                .replace_saved_file(
                    super::ResourceRetrieval {
                        id: "missing".into(),
                        material_id: "MAT1".to_owned().into(),
                    },
                    &"SRS1".to_owned().into(),
                    &metadata
                )
                .await
                .is_err()
        );
        assert!(
            store
                .saved_file(&"MAT1".to_owned().into(), &"SRS1".to_owned().into())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn saved_files_survive_new_empty_retrievals_and_reject_cross_material_references() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        let retrieval = store
            .append(snapshot(
                vec![material("MAT1", "original")],
                Some(vec![resource("SRS1")]),
            ))
            .await
            .unwrap()
            .unwrap();
        let material_id = "MAT1".to_owned().into();
        let resource_id = "SRS1".to_owned().into();
        let file = crate::model::SavedFile {
            content_hash: "0".repeat(64).try_into().unwrap(),
            original_filename: "report.pdf".into(),
            original_size: 100,
        };
        assert!(
            store
                .replace_saved_file(
                    super::ResourceRetrieval {
                        material_id: "MAT2".to_owned().into(),
                        ..retrieval.clone()
                    },
                    &resource_id,
                    &file
                )
                .await
                .is_err()
        );
        assert!(
            store
                .replace_saved_file(retrieval.clone(), &resource_id, &file)
                .await
                .unwrap()
                .is_none()
        );
        assert!(store.references_content(&file.content_hash).await.unwrap());
        let mut updated = file.clone();
        updated.content_hash = "1".repeat(64).try_into().unwrap();
        let previous = store
            .replace_saved_file(retrieval, &resource_id, &updated)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(previous.content_hash, file.content_hash);
        assert!(!store.references_content(&file.content_hash).await.unwrap());
        assert!(
            store
                .references_content(&updated.content_hash)
                .await
                .unwrap()
        );
        store
            .append(snapshot(
                vec![material("MAT1", "original")],
                Some(Vec::new()),
            ))
            .await
            .unwrap();
        let detail = store.material_detail(&material_id).await.unwrap();
        assert!(detail.resources[0].archived);
        assert_eq!(
            detail.resources[0]
                .saved_file
                .as_ref()
                .unwrap()
                .content_hash,
            updated.content_hash
        );
        assert_eq!(
            store
                .saved_file(&material_id, &resource_id)
                .await
                .unwrap()
                .content_hash,
            updated.content_hash
        );
    }

    #[tokio::test]
    async fn google_drive_files_are_independent_and_shared_by_file_id() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        let id: crate::model::GoogleDriveId = "drive_file-1".to_owned().into();
        let file = crate::model::SavedFile {
            content_hash: "a".repeat(64).try_into().unwrap(),
            original_filename: "drive.pdf".into(),
            original_size: 10,
        };
        assert!(
            store
                .replace_google_drive_saved_file(&id, &file)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store
                .google_drive_saved_file(&id)
                .await
                .unwrap()
                .content_hash,
            file.content_hash
        );
        let mut resources = vec![resource("SRS1")];
        for (resource_id, url) in [
            ("SRS2", "https://drive.google.com/file/d/drive_file-1/view"),
            (
                "SRS3",
                "https://docs.google.com/document/d/drive_file-1/edit",
            ),
            ("SRS4", "https://drive.google.com/file/d/other/view"),
            ("SRS5", "https://example.com/file"),
            ("SRS6", "https://drive.google.com/drive/folders/child"),
        ] {
            let mut resource = resource(resource_id);
            resource.content = crate::model::ResourceContent::External {
                url: url.to_owned().into(),
            };
            resources.push(resource);
        }
        let retrieval = store
            .append(snapshot(
                vec![material("MAT1", "material")],
                Some(resources),
            ))
            .await
            .unwrap()
            .unwrap();
        let material_id = retrieval.material_id.clone();
        let lms_id = "SRS1".to_owned().into();
        store
            .replace_saved_file(retrieval.clone(), &lms_id, &file)
            .await
            .unwrap();
        for resource_id in ["SRS2", "SRS4", "SRS5"] {
            let resource_id = resource_id.to_owned().into();
            assert!(matches!(
                store.saved_file(&material_id, &resource_id).await,
                Err(super::Error::Missing)
            ));
        }
        let detail = store.material_detail(&material_id).await.unwrap();
        assert!(detail.resources[0].saved_file.is_some());
        assert!(detail.resources[0].google_drive.is_none());
        assert!(
            detail.resources[1..].iter().all(|resource| {
                resource.saved_file.is_none() && resource.google_drive.is_none()
            })
        );
        let mut updated = file.clone();
        updated.content_hash = "b".repeat(64).try_into().unwrap();
        let previous = store
            .replace_google_drive_saved_file(&id, &updated)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(previous.content_hash, file.content_hash);
        assert!(store.references_content(&file.content_hash).await.unwrap());
        store
            .replace_saved_file(retrieval, &lms_id, &updated)
            .await
            .unwrap();
        assert!(!store.references_content(&file.content_hash).await.unwrap());
        assert!(
            store
                .references_content(&updated.content_hash)
                .await
                .unwrap()
        );
        store
            .append(snapshot(
                vec![material("MAT1", "material")],
                Some(Vec::new()),
            ))
            .await
            .unwrap();
        let detail = store.material_detail(&material_id).await.unwrap();
        assert!(detail.resources[1].archived);
    }

    #[tokio::test]
    async fn logical_clock_orders_retrievals_after_wall_clock_moves_backward() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .connection
            .execute_unprepared(
                "UPDATE archive_state SET clock_millis = 9000000000000, clock_counter = 10",
            )
            .await
            .unwrap();
        store
            .append(snapshot(vec![material("MAT1", "first")], Some(Vec::new())))
            .await
            .unwrap();
        store
            .append(snapshot(vec![material("MAT1", "second")], Some(Vec::new())))
            .await
            .unwrap();
        assert_eq!(
            store
                .material_detail(&"MAT1".to_owned().into())
                .await
                .unwrap()
                .material
                .name,
            "second"
        );
        let clock = super::entity::archive_state::Entity::find_by_id(1)
            .one(&store.connection)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(clock.clock_millis, 9000000000000);
        assert_eq!(clock.clock_counter, 12);
    }

    #[tokio::test]
    async fn nullable_fields_match_their_material_and_resource_kinds() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store
            .append(snapshot(
                vec![material("MAT1", "material")],
                Some(vec![resource("SRS1")]),
            ))
            .await
            .unwrap();
        for statement in [
            "UPDATE lms_course_materials SET resource_availability = NULL",
            "UPDATE lms_course_materials SET resource_availability = ''",
            "UPDATE lms_course_materials SET type = 'report'",
            "UPDATE lms_material_resources SET type = 'external', url = NULL",
        ] {
            assert!(
                store
                    .connection
                    .execute_unprepared(statement)
                    .await
                    .is_err(),
                "{statement}"
            );
        }
        for statement in [
            "UPDATE lms_course_materials SET type = 'report', resource_availability = NULL",
            "UPDATE lms_material_resources SET type = 'external'",
            "UPDATE lms_material_resources SET type = 'file', url = NULL",
        ] {
            store
                .connection
                .execute_unprepared(statement)
                .await
                .unwrap();
        }
    }

    #[tokio::test]
    async fn material_detail_constraints_reject_invalid_values_and_orphans() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        store.connection.execute_unprepared(
            "INSERT INTO lms_test_overviews (id, retrieved_at, timestamp_millis, timestamp_counter, lms_material_id, status) VALUES ('test', 0, 0, 0, 'TST1', 'unknown');
             INSERT INTO lms_questionnaires (id, retrieved_at, timestamp_millis, timestamp_counter, lms_material_id, status, correction_mode) VALUES ('questionnaire', 0, 0, 0, 'QUE1', 'unanswered', 'unknown');
             INSERT INTO lms_questionnaire_questions (retrieval_id, position, prompt, required, kind) VALUES ('questionnaire', 0, 'First', 0, 'unknown');",
        ).await.unwrap();
        for statement in [
            "UPDATE lms_test_overviews SET status = 'unanswered'",
            "UPDATE lms_test_overviews SET opens_at = 2, closes_at = 1",
            "UPDATE lms_test_overviews SET remaining_attempts = -1",
            "UPDATE lms_test_overviews SET question_count = 1.5",
            "UPDATE lms_test_overviews SET time_limit_minutes = 4294967296",
            "UPDATE lms_test_overviews SET maximum_score = 1e999",
            "UPDATE lms_questionnaires SET anonymous = 2",
            "UPDATE lms_questionnaires SET correction_mode = 'limited'",
            "UPDATE lms_questionnaires SET correction_limit = 1",
            "UPDATE lms_questionnaire_questions SET kind = 'other'",
            "UPDATE lms_questionnaire_questions SET retrieval_id = 'missing'",
            "INSERT INTO lms_questionnaire_question_choices VALUES ('questionnaire', 1, 0, 'Orphan')",
        ] {
            assert!(
                store
                    .connection
                    .execute_unprepared(statement)
                    .await
                    .is_err(),
                "{statement}"
            );
        }
    }

    #[tokio::test]
    async fn report_constraints_and_all_statuses_round_trip() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        let statuses = [
            crate::model::ReportStatus::Unviewed,
            crate::model::ReportStatus::Unsubmitted,
            crate::model::ReportStatus::Submitted,
            crate::model::ReportStatus::ResubmissionRequired,
            crate::model::ReportStatus::Evaluated,
            crate::model::ReportStatus::Unknown,
        ];
        for status in statuses {
            let mut material = material("REP1", "report");
            material.kind = crate::model::MaterialKind::Report { status };
            let report = crate::model::Report {
                prompt_html: Some("<p>report</p>".into()),
                status,
                submission: crate::model::SubmissionPeriod::At(
                    crate::model::SubmissionWindow::new(
                        Some("2026-11-01T00:00:00Z".parse().unwrap()),
                        Some("2026-11-12T00:00:00Z".parse().unwrap()),
                    )
                    .unwrap(),
                ),
                correction: crate::model::Correction::Limited { limit: 3 },
                max_total_file_bytes: Some(1024),
                text_answer_allowed: Some(true),
                file_answer_allowed: Some(false),
                retrieved_at: None,
            };
            store
                .append(crate::model::Snapshot {
                    courses: Some(crate::model::CourseListing {
                        academic_year: 2026.try_into().unwrap(),
                        entries: vec![course("course1")],
                    }),
                    materials: Some(listing(vec![material])),
                    contents: Some(crate::model::MaterialContents {
                        material_id: "REP1".to_owned().into(),
                        detail: Some(crate::model::MaterialContent::Report(report)),
                    }),
                })
                .await
                .unwrap();
            let detail = store
                .material_detail(&"REP1".to_owned().into())
                .await
                .unwrap();
            assert!(!detail.content_archived);
            let report = detail.report.unwrap();
            assert_eq!(report.status, status);
            assert!(matches!(
                report.correction,
                crate::model::Correction::Limited { limit: 3 }
            ));
            assert_eq!(report.file_answer_allowed, Some(false));
            assert_eq!(report.max_total_file_bytes, Some(1024));
            assert!(report.retrieved_at.is_some());
        }
        let history = super::entity::lms_report_details::Entity::find()
            .all(&store.connection)
            .await
            .unwrap();
        assert_eq!(history.len(), statuses.len());

        store.append(snapshot(Vec::new(), None)).await.unwrap();
        let detail = store
            .material_detail(&"REP1".to_owned().into())
            .await
            .unwrap();
        assert!(detail.material.archived);
        assert!(detail.material.material_link_available);
        assert!(detail.content_archived);
        assert_eq!(
            detail.report.unwrap().status,
            crate::model::ReportStatus::Unknown
        );
    }

    #[tokio::test]
    async fn database_paths_preserve_reserved_characters() {
        let temporary = tempfile::tempdir().unwrap();
        let filename = if cfg!(windows) {
            "archive #% 日本語.sqlite"
        } else {
            "archive #?% 日本語.sqlite"
        };
        let path = temporary.path().join(filename);
        let store = super::Store::open_path(&path).await.unwrap();
        store
            .append(snapshot(vec![material("MAT1", "original")], None))
            .await
            .unwrap();
        store.connection.close().await.unwrap();
        assert!(path.is_file());
        assert_eq!(
            super::Store::open_path(&path)
                .await
                .unwrap()
                .courses()
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn current_duplicate_folder_names_are_preserved_without_empty_history_folders() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        let mut initial = listing(Vec::new());
        initial.folders[0].name = "removed empty folder".into();
        store
            .append(crate::model::Snapshot {
                courses: Some(crate::model::CourseListing {
                    academic_year: 2026.try_into().unwrap(),
                    entries: vec![course("course1")],
                }),
                materials: Some(initial),
                contents: None,
            })
            .await
            .unwrap();
        let mut current = listing(vec![material("MAT1", "first")]);
        let mut duplicate = current.folders[0].clone();
        duplicate.materials = vec![material("MAT2", "second")];
        current.folders.push(duplicate);
        store
            .append(crate::model::Snapshot {
                courses: None,
                materials: Some(current),
                contents: None,
            })
            .await
            .unwrap();
        let result = store
            .course_materials(&"course1".to_owned().into())
            .await
            .unwrap();
        assert_eq!(result.folders.len(), 2);
        assert_eq!(result.folders[0].materials[0].name, "first");
        assert_eq!(result.folders[1].materials[0].name, "second");
    }

    async fn entity_matches_schema<E: sea_orm::EntityTrait>(
        connection: &sea_orm::DatabaseConnection,
        entity: E,
    ) {
        let generated = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let statement =
            sea_orm::Schema::new(sea_orm::DbBackend::Sqlite).create_table_from_entity(entity);
        generated.execute(&statement).await.unwrap();
        let name = sea_orm::EntityName::table_name(&entity);
        let statement = sea_orm::Statement::from_string(
            sea_orm::DbBackend::Sqlite,
            format!("PRAGMA table_info(\"{name}\")"),
        );
        let columns = connection.query_all_raw(statement.clone()).await.unwrap();
        let expected = generated.query_all_raw(statement).await.unwrap();
        assert_eq!(columns.len(), expected.len(), "{name}");
        for (column, expected) in columns.iter().zip(&expected) {
            assert_eq!(
                column.try_get::<String>("", "name").unwrap(),
                expected.try_get::<String>("", "name").unwrap(),
                "{name}"
            );
            assert_eq!(
                column.try_get::<i64>("", "notnull").unwrap(),
                expected.try_get::<i64>("", "notnull").unwrap(),
                "{name}"
            );
            assert_eq!(
                column.try_get::<i64>("", "pk").unwrap(),
                expected.try_get::<i64>("", "pk").unwrap(),
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn table_names_distinguish_lms_data_from_shared_and_google_drive_data() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        let names = store
            .connection
            .query_all_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Sqlite,
                "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
            ))
            .await
            .unwrap()
            .into_iter()
            .map(|row| row.try_get::<String>("", "name").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [
                "archive_state",
                "google_drive_folder_entries",
                "google_drive_folders",
                "google_drive_saved_files",
                "lms_course_material_folders",
                "lms_course_material_retrievals",
                "lms_course_materials",
                "lms_course_retrievals",
                "lms_courses",
                "lms_material_resource_retrievals",
                "lms_material_resources",
                "lms_questionnaire_question_choices",
                "lms_questionnaire_questions",
                "lms_questionnaires",
                "lms_report_details",
                "lms_saved_files",
                "lms_test_overviews",
            ]
        );
    }

    #[tokio::test]
    async fn every_entity_matches_schema_columns_nullability_and_composite_keys() {
        let store = super::Store::open("sqlite::memory:").await.unwrap();
        entity_matches_schema(&store.connection, super::entity::archive_state::Entity).await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_course_retrievals::Entity,
        )
        .await;
        entity_matches_schema(&store.connection, super::entity::lms_courses::Entity).await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_course_material_retrievals::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_course_material_folders::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_course_materials::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_material_resource_retrievals::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_material_resources::Entity,
        )
        .await;
        entity_matches_schema(&store.connection, super::entity::lms_report_details::Entity).await;
        entity_matches_schema(&store.connection, super::entity::lms_test_overviews::Entity).await;
        entity_matches_schema(&store.connection, super::entity::lms_questionnaires::Entity).await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_questionnaire_questions::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::lms_questionnaire_question_choices::Entity,
        )
        .await;
        entity_matches_schema(&store.connection, super::entity::lms_saved_files::Entity).await;
        entity_matches_schema(
            &store.connection,
            super::entity::google_drive_folders::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::google_drive_folder_entries::Entity,
        )
        .await;
        entity_matches_schema(
            &store.connection,
            super::entity::google_drive_saved_files::Entity,
        )
        .await;
    }
}
