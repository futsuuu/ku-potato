use sea_orm::ColumnTrait as _;
use sea_orm::EntityTrait as _;
use sea_orm::QueryFilter as _;
use sea_orm::QueryOrder as _;
use sea_orm::TransactionTrait as _;

impl super::Store {
    pub async fn update_google_drive_folder(
        &self,
        folder_id: &crate::model::GoogleDriveId,
        listing: google_drive::folder::Listing,
    ) -> Result<(), super::Error> {
        let transaction = self.connection.begin().await?;
        let retrieval_id = uuid::Uuid::new_v4().to_string();
        super::entity::google_drive_folders::Entity::insert(
            super::entity::google_drive_folders::ActiveModel {
                folder_id: sea_orm::ActiveValue::Set(folder_id.as_ref().to_owned()),
                retrieval_id: sea_orm::ActiveValue::Set(retrieval_id.clone()),
                retrieved_at: sea_orm::ActiveValue::Set(
                    chrono::Utc::now().timestamp_millis().max(0),
                ),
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
        .exec(&transaction)
        .await?;
        let mut seen = std::collections::HashSet::new();
        for entry in listing.entries {
            let entry_id: crate::model::GoogleDriveId = entry.id.try_into()?;
            if !seen.insert(entry_id.clone()) {
                return Err(super::Error::InvalidData(
                    "duplicate Google Drive folder entry",
                ));
            }
            let linked_id = match entry.kind {
                google_drive::folder::EntryKind::File => {
                    crate::model::GoogleDriveFileUrl::try_from(entry.url.to_string())?.file_id()
                }
                google_drive::folder::EntryKind::Folder => {
                    crate::model::GoogleDriveFolderUrl::try_from(entry.url.to_string())?.folder_id()
                }
            };
            if entry_id != linked_id {
                return Err(super::Error::InvalidData("Google Drive folder entry URL"));
            }
            super::entity::google_drive_folder_entries::Entity::insert(
                super::entity::google_drive_folder_entries::ActiveModel {
                    folder_id: sea_orm::ActiveValue::Set(folder_id.as_ref().to_owned()),
                    entry_id: sea_orm::ActiveValue::Set(entry_id.as_ref().to_owned()),
                    retrieval_id: sea_orm::ActiveValue::Set(retrieval_id.clone()),
                    kind: sea_orm::ActiveValue::Set(
                        match entry.kind {
                            google_drive::folder::EntryKind::File => "file",
                            google_drive::folder::EntryKind::Folder => "folder",
                        }
                        .to_owned(),
                    ),
                    name: sea_orm::ActiveValue::Set(entry.name),
                    url: sea_orm::ActiveValue::Set(entry.url.to_string()),
                },
            )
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
            .exec(&transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn google_drive_folder(
        &self,
        folder: &crate::model::GoogleDriveId,
    ) -> Result<crate::model::GoogleDriveFolderContents, super::Error> {
        let transaction = self.connection.begin().await?;
        let latest = super::entity::google_drive_folders::Entity::find_by_id(folder.as_ref())
            .one(&transaction)
            .await?
            .ok_or(super::Error::Missing)?;
        let entries = super::entity::google_drive_folder_entries::Entity::find()
            .filter(
                super::entity::google_drive_folder_entries::Column::FolderId.eq(folder.as_ref()),
            )
            .order_by_asc(super::entity::google_drive_folder_entries::Column::Name)
            .order_by_asc(super::entity::google_drive_folder_entries::Column::EntryId)
            .all(&transaction)
            .await?;
        let mut contents = crate::model::GoogleDriveFolderContents {
            folder_id: folder.clone(),
            retrieved_at: super::mapping::timestamp(latest.retrieved_at)?,
            completeness: crate::model::Unknown::Unknown,
            entries: Vec::new(),
        };
        for entry in entries {
            let id: crate::model::GoogleDriveId = entry.entry_id.try_into()?;
            let observed_in_latest_retrieval = entry.retrieval_id == latest.retrieval_id;
            let url = entry.url.try_into()?;
            let name = entry.name;
            let entry = match entry.kind.as_str() {
                "file" => {
                    let saved_file =
                        super::entity::google_drive_saved_files::Entity::find_by_id(id.as_ref())
                            .one(&transaction)
                            .await?
                            .map(TryInto::try_into)
                            .transpose()?;
                    crate::model::GoogleDriveFolderEntry::File {
                        id,
                        name,
                        url,
                        observed_in_latest_retrieval,
                        saved_file,
                    }
                }
                "folder" => crate::model::GoogleDriveFolderEntry::Folder {
                    id,
                    name,
                    url,
                    observed_in_latest_retrieval,
                },
                _ => return Err(super::Error::InvalidData("Google Drive folder entry kind")),
            };
            contents.entries.push(entry);
        }
        Ok(contents)
    }
}

#[cfg(test)]
mod tests {
    use sea_orm::ConnectionTrait as _;
    use sea_orm::EntityTrait as _;

    #[tokio::test]
    async fn schema_rejects_invalid_ids_kinds_timestamps_duplicates_and_missing_parents() {
        let store = super::super::Store::open("sqlite::memory:").await.unwrap();
        store
            .connection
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
                store
                    .connection
                    .execute_unprepared(statement)
                    .await
                    .is_err(),
                "{statement}"
            );
        }
        store.connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'file1', 'r', 'file', 'Same name', 'url')").await.unwrap();
        assert!(store.connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'file1', 'r2', 'file', 'Other name', 'url')").await.is_err());
        store.connection.execute_unprepared("INSERT INTO google_drive_folder_entries VALUES ('root', 'child', 'r', 'folder', 'Same name', 'url')").await.unwrap();
    }

    fn folder_id() -> crate::model::GoogleDriveId {
        "root".to_owned().try_into().unwrap()
    }

    fn entry(id: &str, kind: google_drive::folder::EntryKind) -> google_drive::folder::Entry {
        let path = match kind {
            google_drive::folder::EntryKind::File => format!("file/d/{id}/view"),
            google_drive::folder::EntryKind::Folder => format!("drive/folders/{id}"),
        };
        google_drive::folder::Entry {
            id: id.to_owned(),
            name: "Same name".to_owned(),
            kind,
            url: url::Url::parse(&format!("https://drive.google.com/{path}?resourcekey=key"))
                .unwrap(),
        }
    }

    #[tokio::test]
    async fn listings_keep_only_latest_observations_and_preserve_saved_files() {
        let store = super::super::Store::open("sqlite::memory:").await.unwrap();
        let folder = folder_id();
        assert!(matches!(
            store.google_drive_folder(&folder).await,
            Err(super::super::Error::Missing)
        ));
        let file = crate::model::SavedFile {
            content_hash: "a".repeat(64).try_into().unwrap(),
            original_filename: "file.pdf".into(),
            original_size: 10,
        };
        let file_id = "file1".to_owned().try_into().unwrap();
        store
            .replace_google_drive_saved_file(&file_id, &file)
            .await
            .unwrap();
        let first = entry("file1", google_drive::folder::EntryKind::File);
        let child = entry("child", google_drive::folder::EntryKind::Folder);
        for entries in [
            vec![first.clone(), child.clone()],
            vec![child.clone(), first.clone()],
        ] {
            store
                .update_google_drive_folder(&folder, google_drive::folder::Listing { entries })
                .await
                .unwrap();
        }
        let folders = super::super::entity::google_drive_folders::Entity::find()
            .all(&store.connection)
            .await
            .unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].folder_id, "root");
        let contents = store.google_drive_folder(&folder).await.unwrap();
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
        store
            .update_google_drive_folder(
                &folder,
                google_drive::folder::Listing {
                    entries: vec![renamed.clone()],
                },
            )
            .await
            .unwrap();
        let latest = super::super::entity::google_drive_folders::Entity::find_by_id("root")
            .one(&store.connection)
            .await
            .unwrap()
            .unwrap();
        assert_ne!(latest.retrieval_id, folders[0].retrieval_id);
        let entries = super::super::entity::google_drive_folder_entries::Entity::find()
            .all(&store.connection)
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
        let contents = store.google_drive_folder(&folder).await.unwrap();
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
        store
            .update_google_drive_folder(&folder, google_drive::folder::Listing { entries: vec![] })
            .await
            .unwrap();
        let contents = store.google_drive_folder(&folder).await.unwrap();
        assert_eq!(contents.entries.len(), 2);
        let encoded = serde_json::to_value(&contents).unwrap();
        assert!(
            encoded["entries"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry["observedInLatestRetrieval"] == false)
        );
        assert!(store.references_content(&file.content_hash).await.unwrap());
        assert_eq!(
            serde_json::to_value(store.google_drive_saved_file(&file_id).await.unwrap()).unwrap(),
            serde_json::to_value(&file).unwrap()
        );
        let empty: crate::model::GoogleDriveId = "empty".to_owned().try_into().unwrap();
        store
            .update_google_drive_folder(&empty, google_drive::folder::Listing { entries: vec![] })
            .await
            .unwrap();
        assert!(
            store
                .google_drive_folder(&empty)
                .await
                .unwrap()
                .entries
                .is_empty()
        );
        assert_eq!(
            super::super::entity::google_drive_folders::Entity::find()
                .all(&store.connection)
                .await
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            super::super::entity::google_drive_folder_entries::Entity::find()
                .all(&store.connection)
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn entries_are_scoped_to_each_parent_and_sorted_by_name_then_id() {
        let store = super::super::Store::open("sqlite::memory:").await.unwrap();
        let folder = folder_id();
        let mut first = entry("z_file", google_drive::folder::EntryKind::File);
        first.name = "Alpha".into();
        store
            .update_google_drive_folder(
                &folder,
                google_drive::folder::Listing {
                    entries: vec![
                        entry("b_child", google_drive::folder::EntryKind::Folder),
                        first.clone(),
                        entry("a_file", google_drive::folder::EntryKind::File),
                    ],
                },
            )
            .await
            .unwrap();
        let other: crate::model::GoogleDriveId = "other".to_owned().try_into().unwrap();
        let mut elsewhere = first.clone();
        elsewhere.name = "Other name".into();
        elsewhere.url.set_query(Some("resourcekey=other-key"));
        store
            .update_google_drive_folder(
                &other,
                google_drive::folder::Listing {
                    entries: vec![elsewhere],
                },
            )
            .await
            .unwrap();
        let contents = store.google_drive_folder(&folder).await.unwrap();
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
        let contents = store.google_drive_folder(&other).await.unwrap();
        let encoded = serde_json::to_value(contents).unwrap();
        assert_eq!(encoded["entries"].as_array().unwrap().len(), 1);
        assert_eq!(encoded["entries"][0]["id"], "z_file");
        assert_eq!(encoded["entries"][0]["name"], "Other name");
    }

    #[tokio::test]
    async fn invalid_listings_roll_back_new_and_existing_observations() {
        for existing in [false, true] {
            let store = super::super::Store::open("sqlite::memory:").await.unwrap();
            let folder = folder_id();
            let file = entry("file1", google_drive::folder::EntryKind::File);
            if existing {
                store
                    .update_google_drive_folder(
                        &folder,
                        google_drive::folder::Listing {
                            entries: vec![file.clone()],
                        },
                    )
                    .await
                    .unwrap();
            }
            let folders_before = super::super::entity::google_drive_folders::Entity::find()
                .all(&store.connection)
                .await
                .unwrap();
            let entries_before = super::super::entity::google_drive_folder_entries::Entity::find()
                .all(&store.connection)
                .await
                .unwrap();
            let mut changed = file.clone();
            changed.name = "Changed".into();
            let mut mismatched = file.clone();
            mismatched.id = "other".into();
            let mut invalid = file;
            invalid.id = "invalid/id".into();
            let mut wrong_kind = entry("child", google_drive::folder::EntryKind::Folder);
            wrong_kind.kind = google_drive::folder::EntryKind::File;
            for entries in [
                vec![changed.clone(), changed.clone()],
                vec![changed.clone(), mismatched],
                vec![
                    changed.clone(),
                    entry("new", google_drive::folder::EntryKind::File),
                    invalid,
                ],
                vec![changed, wrong_kind],
            ] {
                assert!(
                    store
                        .update_google_drive_folder(
                            &folder,
                            google_drive::folder::Listing { entries }
                        )
                        .await
                        .is_err()
                );
                assert_eq!(
                    super::super::entity::google_drive_folders::Entity::find()
                        .all(&store.connection)
                        .await
                        .unwrap(),
                    folders_before
                );
                assert_eq!(
                    super::super::entity::google_drive_folder_entries::Entity::find()
                        .all(&store.connection)
                        .await
                        .unwrap(),
                    entries_before
                );
            }
        }
    }
}
