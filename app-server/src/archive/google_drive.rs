use sea_orm::ColumnTrait as _;
use sea_orm::EntityTrait as _;
use sea_orm::QueryFilter as _;
use sea_orm::QueryOrder as _;
use sea_orm::QuerySelect as _;

#[cfg(test)]
use sea_orm::ConnectionTrait as _;
#[cfg(test)]
use sea_orm::TransactionTrait as _;

pub async fn update_folder(
    connection: &sea_orm::DatabaseTransaction,
    folder_id: &crate::model::GoogleDriveId,
    listing: ::google_drive::folder::Listing,
) -> Result<(), super::Error> {
    let retrieval_id = uuid::Uuid::new_v4().to_string();
    let mut seen = std::collections::HashSet::new();
    let entries = listing
        .entries
        .into_iter()
        .map(|entry| {
            let entry_id: crate::model::GoogleDriveId = entry.id.try_into()?;
            if !seen.insert(entry_id.clone()) {
                return Err(super::Error::InvalidData(
                    "duplicate Google Drive folder entry",
                ));
            }
            let linked_id = match entry.kind {
                ::google_drive::folder::EntryKind::File => {
                    crate::model::GoogleDriveFileUrl::try_from(entry.url.to_string())?.file_id()
                }
                ::google_drive::folder::EntryKind::Folder => {
                    crate::model::GoogleDriveFolderUrl::try_from(entry.url.to_string())?.folder_id()
                }
            };
            if entry_id != linked_id {
                return Err(super::Error::InvalidData("Google Drive folder entry URL"));
            }
            Ok(super::entity::google_drive_folder_entries::ActiveModel {
                folder_id: sea_orm::ActiveValue::Set(folder_id.as_ref().to_owned()),
                entry_id: sea_orm::ActiveValue::Set(entry_id.as_ref().to_owned()),
                retrieval_id: sea_orm::ActiveValue::Set(retrieval_id.clone()),
                kind: sea_orm::ActiveValue::Set(
                    match entry.kind {
                        ::google_drive::folder::EntryKind::File => "file",
                        ::google_drive::folder::EntryKind::Folder => "folder",
                    }
                    .to_owned(),
                ),
                name: sea_orm::ActiveValue::Set(entry.name),
                url: sea_orm::ActiveValue::Set(entry.url.to_string()),
            })
        })
        .collect::<Result<Vec<_>, super::Error>>()?;
    super::entity::google_drive_folders::Entity::insert(
        super::entity::google_drive_folders::ActiveModel {
            folder_id: sea_orm::ActiveValue::Set(folder_id.as_ref().to_owned()),
            retrieval_id: sea_orm::ActiveValue::Set(retrieval_id),
            retrieved_at: sea_orm::ActiveValue::Set(chrono::Utc::now().timestamp_millis().max(0)),
        },
    )
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(
            super::entity::google_drive_folders::Column::FolderId,
        )
        .update_columns([
            super::entity::google_drive_folders::Column::RetrievalId,
            super::entity::google_drive_folders::Column::RetrievedAt,
        ])
        .to_owned(),
    )
    .exec(connection)
    .await?;
    for entries in entries.chunks(500) {
        super::entity::google_drive_folder_entries::Entity::insert_many(entries.iter().cloned())
            .on_conflict(
                sea_orm::sea_query::OnConflict::columns([
                    super::entity::google_drive_folder_entries::Column::FolderId,
                    super::entity::google_drive_folder_entries::Column::EntryId,
                ])
                .update_columns([
                    super::entity::google_drive_folder_entries::Column::RetrievalId,
                    super::entity::google_drive_folder_entries::Column::Kind,
                    super::entity::google_drive_folder_entries::Column::Name,
                    super::entity::google_drive_folder_entries::Column::Url,
                ])
                .to_owned(),
            )
            .exec_without_returning(connection)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn invalid_listings_preserve_new_and_existing_observations() {
    for existing in [false, true] {
        let connection = open_connection().await;
        let transaction = connection.begin().await.unwrap();
        let folder = folder_id();
        let file = entry("file1", ::google_drive::folder::EntryKind::File);
        if existing {
            update_folder(
                &transaction,
                &folder,
                ::google_drive::folder::Listing {
                    entries: vec![file.clone()],
                },
            )
            .await
            .unwrap();
        }
        let folders_before = super::entity::google_drive_folders::Entity::find()
            .all(&transaction)
            .await
            .unwrap();
        let entries_before = super::entity::google_drive_folder_entries::Entity::find()
            .all(&transaction)
            .await
            .unwrap();
        let mut changed = file.clone();
        changed.name = "Changed".into();
        let mut mismatched = file.clone();
        mismatched.id = "other".into();
        let mut invalid = file;
        invalid.id = "invalid/id".into();
        let mut wrong_kind = entry("child", ::google_drive::folder::EntryKind::Folder);
        wrong_kind.kind = ::google_drive::folder::EntryKind::File;
        for entries in [
            vec![changed.clone(), changed.clone()],
            vec![changed.clone(), mismatched],
            vec![
                changed.clone(),
                entry("new", ::google_drive::folder::EntryKind::File),
                invalid,
            ],
            vec![changed, wrong_kind],
        ] {
            assert!(
                update_folder(
                    &transaction,
                    &folder,
                    ::google_drive::folder::Listing { entries }
                )
                .await
                .is_err()
            );
            assert_eq!(
                super::entity::google_drive_folders::Entity::find()
                    .all(&transaction)
                    .await
                    .unwrap(),
                folders_before
            );
            assert_eq!(
                super::entity::google_drive_folder_entries::Entity::find()
                    .all(&transaction)
                    .await
                    .unwrap(),
                entries_before
            );
        }
    }
}

#[tokio::test]
async fn failed_batches_roll_back_the_folder_and_previous_batches() {
    for existing in [false, true] {
        let connection = open_connection().await;
        let folder = folder_id();
        if existing {
            let transaction = connection.begin().await.unwrap();
            let mut original = entry("file0", ::google_drive::folder::EntryKind::File);
            original.name = "Original".into();
            update_folder(
                &transaction,
                &folder,
                ::google_drive::folder::Listing {
                    entries: vec![original],
                },
            )
            .await
            .unwrap();
            transaction.commit().await.unwrap();
        }
        let folders_before = super::entity::google_drive_folders::Entity::find()
            .all(&connection)
            .await
            .unwrap();
        let entries_before = super::entity::google_drive_folder_entries::Entity::find()
            .all(&connection)
            .await
            .unwrap();
        connection
            .execute_unprepared(
                "CREATE TRIGGER reject_entry BEFORE INSERT ON google_drive_folder_entries
                 WHEN NEW.entry_id = 'file500'
                 BEGIN SELECT RAISE(ABORT, 'rejected entry'); END",
            )
            .await
            .unwrap();
        let transaction = connection.begin().await.unwrap();
        assert!(matches!(
            update_folder(
                &transaction,
                &folder,
                ::google_drive::folder::Listing {
                    entries: (0..501)
                        .map(|index| {
                            entry(
                                &format!("file{index}"),
                                ::google_drive::folder::EntryKind::File,
                            )
                        })
                        .collect(),
                },
            )
            .await,
            Err(super::Error::Database(_))
        ));
        transaction.rollback().await.unwrap();
        assert_eq!(
            super::entity::google_drive_folders::Entity::find()
                .all(&connection)
                .await
                .unwrap(),
            folders_before
        );
        assert_eq!(
            super::entity::google_drive_folder_entries::Entity::find()
                .all(&connection)
                .await
                .unwrap(),
            entries_before
        );
    }
}

pub async fn folder_contents(
    connection: &impl sea_orm::ConnectionTrait,
    folder: &crate::model::GoogleDriveId,
) -> Result<crate::model::GoogleDriveFolderContents, super::Error> {
    let latest = super::entity::google_drive_folders::Entity::find_by_id(folder.as_ref())
        .one(connection)
        .await?
        .ok_or(super::Error::Missing)?;
    let entries = super::entity::google_drive_folder_entries::Entity::find()
        .filter(super::entity::google_drive_folder_entries::Column::FolderId.eq(folder.as_ref()))
        .join(
            sea_orm::JoinType::LeftJoin,
            super::entity::google_drive_folder_entries::Entity::belongs_to(
                super::entity::google_drive_saved_files::Entity,
            )
            .from(super::entity::google_drive_folder_entries::Column::EntryId)
            .to(super::entity::google_drive_saved_files::Column::FileId)
            .into(),
        )
        .order_by_asc(super::entity::google_drive_folder_entries::Column::Name)
        .order_by_asc(super::entity::google_drive_folder_entries::Column::EntryId)
        .select_also(super::entity::google_drive_saved_files::Entity)
        .all(connection)
        .await?;
    Ok(crate::model::GoogleDriveFolderContents {
        folder_id: folder.clone(),
        retrieved_at: super::mapping::timestamp(latest.retrieved_at)?,
        completeness: crate::model::Unknown::Unknown,
        entries: entries
            .into_iter()
            .map(|(entry, saved_file)| {
                let id = entry.entry_id.try_into()?;
                let observed_in_latest_retrieval = entry.retrieval_id == latest.retrieval_id;
                let url = entry.url.try_into()?;
                let name = entry.name;
                match entry.kind.as_str() {
                    "file" => Ok(crate::model::GoogleDriveFolderEntry::File {
                        id,
                        name,
                        url,
                        observed_in_latest_retrieval,
                        saved_file: saved_file.map(TryInto::try_into).transpose()?,
                    }),
                    "folder" => Ok(crate::model::GoogleDriveFolderEntry::Folder {
                        id,
                        name,
                        url,
                        observed_in_latest_retrieval,
                    }),
                    _ => Err(super::Error::InvalidData("Google Drive folder entry kind")),
                }
            })
            .collect::<Result<_, super::Error>>()?,
    })
}

#[tokio::test]
async fn folder_queries_batch_writes_and_keep_reads_constant() {
    for entry_count in [0_usize, 1, 32, 501] {
        let mut connection = open_connection().await;
        let queries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        connection.set_metric_callback({
            let queries = queries.clone();
            move |_| {
                queries.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
        let transaction = connection.begin().await.unwrap();
        let folder = folder_id();
        update_folder(
            &transaction,
            &folder,
            ::google_drive::folder::Listing {
                entries: (0..entry_count)
                    .map(|index| {
                        entry(
                            &format!("file{index}"),
                            ::google_drive::folder::EntryKind::File,
                        )
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            queries.swap(0, std::sync::atomic::Ordering::Relaxed),
            1 + entry_count.div_ceil(500),
        );
        let contents = folder_contents(&transaction, &folder).await.unwrap();
        assert_eq!(queries.load(std::sync::atomic::Ordering::Relaxed), 2);
        assert_eq!(contents.entries.len(), entry_count);
        assert!(contents.entries.iter().all(|entry| matches!(
            entry,
            crate::model::GoogleDriveFolderEntry::File {
                saved_file: None,
                observed_in_latest_retrieval: true,
                ..
            }
        )));
    }
}

#[tokio::test]
async fn listings_keep_only_latest_observations_and_preserve_saved_files() {
    let connection = open_connection().await;
    let transaction = connection.begin().await.unwrap();
    let folder = folder_id();
    assert!(matches!(
        folder_contents(&transaction, &folder).await,
        Err(super::Error::Missing)
    ));
    let file = crate::model::SavedFile {
        content_hash: "a".repeat(64).try_into().unwrap(),
        original_filename: "file.pdf".into(),
        original_size: 10,
    };
    let file_id = "file1".to_owned().try_into().unwrap();
    replace_saved_file(
        &transaction,
        super::Timestamp {
            retrieved_at_millis: 1,
            logical_millis: 1,
            logical_counter: 0,
        },
        &file_id,
        &file,
    )
    .await
    .unwrap();
    let first = entry("file1", ::google_drive::folder::EntryKind::File);
    let child = entry("child", ::google_drive::folder::EntryKind::Folder);
    replace_saved_file(
        &transaction,
        super::Timestamp {
            retrieved_at_millis: 1,
            logical_millis: 1,
            logical_counter: 0,
        },
        &child.id.clone().try_into().unwrap(),
        &file,
    )
    .await
    .unwrap();
    for entries in [
        vec![first.clone(), child.clone()],
        vec![child.clone(), first.clone()],
    ] {
        update_folder(
            &transaction,
            &folder,
            ::google_drive::folder::Listing { entries },
        )
        .await
        .unwrap();
    }
    let folders = super::entity::google_drive_folders::Entity::find()
        .all(&transaction)
        .await
        .unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].folder_id, "root");
    let contents = folder_contents(&transaction, &folder).await.unwrap();
    let encoded = serde_json::to_value(&contents).unwrap();
    assert_eq!(encoded["entries"].as_array().unwrap().len(), 2);
    assert!(
        encoded["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["observedInLatestRetrieval"] == true)
    );
    let mut renamed = child;
    renamed.name = "Renamed".into();
    renamed.url.set_query(Some("resourcekey=new-key"));
    update_folder(
        &transaction,
        &folder,
        ::google_drive::folder::Listing {
            entries: vec![renamed.clone()],
        },
    )
    .await
    .unwrap();
    let latest = super::entity::google_drive_folders::Entity::find_by_id("root")
        .one(&transaction)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(latest.retrieval_id, folders[0].retrieval_id);
    let entries = super::entity::google_drive_folder_entries::Entity::find()
        .all(&transaction)
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
    let observed = entries
        .iter()
        .find(|entry| entry.entry_id == "child")
        .unwrap();
    assert_eq!(observed.retrieval_id, latest.retrieval_id);
    assert_eq!(observed.name, renamed.name);
    assert_eq!(observed.url, renamed.url.as_str());
    let contents = folder_contents(&transaction, &folder).await.unwrap();
    let encoded = serde_json::to_value(&contents).unwrap();
    assert_eq!(encoded["completeness"], "unknown");
    assert_eq!(encoded["entries"][0]["id"], "child");
    assert_eq!(encoded["entries"][0]["name"], "Renamed");
    assert_eq!(encoded["entries"][0]["url"], renamed.url.as_str());
    assert_eq!(encoded["entries"][0]["observedInLatestRetrieval"], true);
    assert!(encoded["entries"][0].get("savedFile").is_none());
    assert_eq!(encoded["entries"][1]["id"], "file1");
    assert_eq!(encoded["entries"][1]["observedInLatestRetrieval"], false);
    assert_eq!(
        encoded["entries"][1]["savedFile"],
        serde_json::to_value(&file).unwrap()
    );
    assert_eq!(encoded["entries"][1]["url"], first.url.as_str());
    update_folder(
        &transaction,
        &folder,
        ::google_drive::folder::Listing { entries: vec![] },
    )
    .await
    .unwrap();
    let contents = folder_contents(&transaction, &folder).await.unwrap();
    assert_eq!(contents.entries.len(), 2);
    let encoded = serde_json::to_value(&contents).unwrap();
    assert!(
        encoded["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| entry["observedInLatestRetrieval"] == false)
    );
    assert!(
        references_content(&transaction, &file.content_hash)
            .await
            .unwrap()
    );
    assert_eq!(
        serde_json::to_value(
            find_saved_file(&transaction, &file_id)
                .await
                .unwrap()
                .unwrap()
        )
        .unwrap(),
        serde_json::to_value(&file).unwrap()
    );
    let empty: crate::model::GoogleDriveId = "empty".to_owned().try_into().unwrap();
    update_folder(
        &transaction,
        &empty,
        ::google_drive::folder::Listing { entries: vec![] },
    )
    .await
    .unwrap();
    assert!(
        folder_contents(&transaction, &empty)
            .await
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(
        super::entity::google_drive_folders::Entity::find()
            .all(&transaction)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        super::entity::google_drive_folder_entries::Entity::find()
            .all(&transaction)
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn entries_are_scoped_to_each_parent_and_sorted_by_name_then_id() {
    let connection = open_connection().await;
    let transaction = connection.begin().await.unwrap();
    let folder = folder_id();
    let mut first = entry("z_file", ::google_drive::folder::EntryKind::File);
    first.name = "Alpha".into();
    update_folder(
        &transaction,
        &folder,
        ::google_drive::folder::Listing {
            entries: vec![
                entry("b_child", ::google_drive::folder::EntryKind::Folder),
                first.clone(),
                entry("a_file", ::google_drive::folder::EntryKind::File),
            ],
        },
    )
    .await
    .unwrap();
    let other: crate::model::GoogleDriveId = "other".to_owned().try_into().unwrap();
    let mut elsewhere = first.clone();
    elsewhere.name = "Other name".into();
    elsewhere.url.set_query(Some("resourcekey=other-key"));
    update_folder(
        &transaction,
        &other,
        ::google_drive::folder::Listing {
            entries: vec![elsewhere],
        },
    )
    .await
    .unwrap();
    let contents = folder_contents(&transaction, &folder).await.unwrap();
    let encoded = serde_json::to_value(contents).unwrap();
    let entries = encoded["entries"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["z_file", "a_file", "b_child"]
    );
    assert_eq!(entries[0]["name"], first.name);
    assert_eq!(entries[0]["url"], first.url.as_str());
    assert!(
        entries
            .iter()
            .all(|entry| entry["observedInLatestRetrieval"] == true)
    );
    let contents = folder_contents(&transaction, &other).await.unwrap();
    let encoded = serde_json::to_value(contents).unwrap();
    assert_eq!(encoded["entries"].as_array().unwrap().len(), 1);
    assert_eq!(encoded["entries"][0]["id"], "z_file");
    assert_eq!(encoded["entries"][0]["name"], "Other name");
}

pub async fn find_saved_file(
    connection: &impl sea_orm::ConnectionTrait,
    file: &crate::model::GoogleDriveId,
) -> Result<Option<crate::model::SavedFile>, super::Error> {
    super::entity::google_drive_saved_files::Entity::find_by_id(file.as_ref())
        .one(connection)
        .await?
        .map(TryInto::try_into)
        .transpose()
}

pub async fn replace_saved_file(
    connection: &sea_orm::DatabaseTransaction,
    timestamp: super::Timestamp,
    id: &crate::model::GoogleDriveId,
    file: &crate::model::SavedFile,
) -> Result<Option<crate::model::SavedFile>, super::Error> {
    let previous = find_saved_file(connection, id).await?;
    super::entity::google_drive_saved_files::Entity::insert(
        super::entity::google_drive_saved_files::ActiveModel {
            file_id: sea_orm::ActiveValue::Set(id.as_ref().to_owned()),
            content_hash: sea_orm::ActiveValue::Set(file.content_hash.as_ref().to_owned()),
            original_filename: sea_orm::ActiveValue::Set(file.original_filename.clone()),
            original_size: sea_orm::ActiveValue::Set(
                i64::try_from(file.original_size)
                    .map_err(|_| super::Error::InvalidData("file size"))?,
            ),
            timestamp_millis: sea_orm::ActiveValue::Set(timestamp.logical_millis),
            timestamp_counter: sea_orm::ActiveValue::Set(timestamp.logical_counter),
        },
    )
    .on_conflict(
        sea_orm::sea_query::OnConflict::column(
            super::entity::google_drive_saved_files::Column::FileId,
        )
        .update_columns([
            super::entity::google_drive_saved_files::Column::ContentHash,
            super::entity::google_drive_saved_files::Column::OriginalFilename,
            super::entity::google_drive_saved_files::Column::OriginalSize,
            super::entity::google_drive_saved_files::Column::TimestampMillis,
            super::entity::google_drive_saved_files::Column::TimestampCounter,
        ])
        .to_owned(),
    )
    .exec(connection)
    .await?;
    Ok(previous)
}

pub async fn references_content(
    connection: &impl sea_orm::ConnectionTrait,
    hash: &crate::model::ContentHash,
) -> Result<bool, super::Error> {
    Ok(super::entity::google_drive_saved_files::Entity::find()
        .filter(super::entity::google_drive_saved_files::Column::ContentHash.eq(hash.as_ref()))
        .one(connection)
        .await?
        .is_some())
}

pub async fn find_resource(
    connection: &impl sea_orm::ConnectionTrait,
    url: &crate::model::WebUrl,
) -> Result<Option<crate::model::GoogleDrive>, super::Error> {
    if let Ok(url) = crate::model::GoogleDriveFileUrl::try_from(url.as_ref().to_string()) {
        let id = url.file_id();
        let saved_file = find_saved_file(connection, &id).await?;
        Ok(Some(crate::model::GoogleDrive::File { id, saved_file }))
    } else if let Ok(url) = crate::model::GoogleDriveFolderUrl::try_from(url.as_ref().to_string()) {
        Ok(Some(crate::model::GoogleDrive::Folder {
            id: url.folder_id(),
        }))
    } else {
        Ok(None)
    }
}

impl TryFrom<super::entity::google_drive_saved_files::Model> for crate::model::SavedFile {
    type Error = super::Error;

    fn try_from(row: super::entity::google_drive_saved_files::Model) -> Result<Self, Self::Error> {
        Ok(Self {
            content_hash: row.content_hash.try_into()?,
            original_filename: row.original_filename,
            original_size: row
                .original_size
                .try_into()
                .map_err(|_| super::Error::InvalidData("stored size"))?,
        })
    }
}

#[cfg(test)]
async fn open_connection() -> sea_orm::DatabaseConnection {
    let mut options = sea_orm::ConnectOptions::new("sqlite::memory:");
    options.max_connections(1).sqlx_logging(false);
    let connection = sea_orm::Database::connect(options).await.unwrap();
    connection
        .execute_unprepared("PRAGMA foreign_keys = ON;")
        .await
        .unwrap();
    connection
        .execute_unprepared(include_str!("schema.sql"))
        .await
        .unwrap();
    connection
}

#[cfg(test)]
fn folder_id() -> crate::model::GoogleDriveId {
    "root".to_owned().try_into().unwrap()
}

#[cfg(test)]
fn entry(id: &str, kind: ::google_drive::folder::EntryKind) -> ::google_drive::folder::Entry {
    let path = match kind {
        ::google_drive::folder::EntryKind::File => format!("file/d/{id}/view"),
        ::google_drive::folder::EntryKind::Folder => format!("drive/folders/{id}"),
    };
    ::google_drive::folder::Entry {
        id: id.to_owned(),
        name: "Same name".to_owned(),
        kind,
        url: url::Url::parse(&format!("https://drive.google.com/{path}?resourcekey=key")).unwrap(),
    }
}

#[tokio::test]
async fn schema_rejects_invalid_ids_kinds_timestamps_duplicates_and_missing_parents() {
    let connection = open_connection().await;
    connection
        .execute_unprepared("INSERT INTO google_drive_folders VALUES ('root', 'r', 1)")
        .await
        .unwrap();
    for statement in [
        "INSERT INTO google_drive_folders VALUES ('invalid/id', 'r', 1)",
        "INSERT INTO google_drive_folders VALUES ('', 'r', 1)",
        "INSERT INTO google_drive_folders VALUES ('other', 'r', -1)",
        "INSERT INTO google_drive_folders VALUES ('root', 'r2', 2)",
        "INSERT INTO google_drive_folder_entries VALUES ('root', 'invalid/id', 'r', 'file', 'Name', 'url')",
        "INSERT INTO google_drive_folder_entries VALUES ('root', '', 'r', 'file', 'Name', 'url')",
        "INSERT INTO google_drive_folder_entries VALUES ('root', 'file1', 'r', 'unknown', 'Name', 'url')",
        "INSERT INTO google_drive_folder_entries VALUES ('missing', 'file1', 'r', 'file', 'Name', 'url')",
    ] {
        assert!(
            connection.execute_unprepared(statement).await.is_err(),
            "{statement}"
        );
    }
    connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'file1', 'r', 'file', 'Same name', 'url')").await.unwrap();
    assert!(connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'file1', 'r2', 'file', 'Other name', 'url')").await.is_err());
    connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'child', 'r', 'folder', 'Same name', 'url')").await.unwrap();
}
