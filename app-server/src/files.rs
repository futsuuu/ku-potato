use sha2::Digest as _;
use std::io::Read as _;
use std::io::Write as _;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No saved data is available")]
    Missing,
    #[error("Invalid saved content: {0}")]
    InvalidContent(&'static str),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("A file storage task failed: {0}")]
    Task(#[from] tokio::task::JoinError),
}

pub struct Source {
    pub temporary_file: tempfile::NamedTempFile,
    pub original_filename: String,
}

pub(crate) struct StagedFile {
    metadata: crate::model::SavedFile,
    compressed: tempfile::NamedTempFile,
}

pub(crate) struct OpenedFile {
    pub metadata: crate::model::SavedFile,
    compressed: std::fs::File,
}

#[derive(Clone)]
pub struct Store {
    root: std::path::PathBuf,
    materialized: std::path::PathBuf,
}

impl Store {
    pub fn new(root: std::path::PathBuf, temporary: &std::path::Path) -> Result<Self, Error> {
        std::fs::create_dir_all(&root)?;
        let parent = temporary.join("ku-potato-opened-resources");
        crate::settings::create_private_directory(&parent)?;
        for entry in std::fs::read_dir(&parent)?.flatten() {
            if entry.file_name().to_string_lossy().starts_with("session-")
                && entry.file_type()?.is_dir()
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        let materialized = tempfile::Builder::new()
            .prefix("session-")
            .tempdir_in(parent)?
            .keep();
        Ok(Self { root, materialized })
    }

    pub(crate) async fn stage_file(&self, source: Source) -> Result<StagedFile, Error> {
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || StagedFile::compress(source, &root)).await?
    }

    pub(crate) async fn publish_file(
        &self,
        staged: StagedFile,
    ) -> Result<crate::model::SavedFile, Error> {
        let target = self
            .root
            .join(format!("{}.zst", staged.metadata.content_hash.as_ref()));
        tokio::task::spawn_blocking(move || {
            staged
                .compressed
                .persist(target)
                .map_err(|error| error.error)?;
            Ok(staged.metadata)
        })
        .await?
    }

    #[cfg(test)]
    pub(crate) async fn save_fixture(
        &self,
        source: Source,
    ) -> Result<crate::model::SavedFile, Error> {
        let staged = self.stage_file(source).await?;
        self.publish_file(staged).await
    }

    pub async fn remove_content(&self, hash: &crate::model::ContentHash) -> Result<(), Error> {
        match tokio::fs::remove_file(self.root.join(format!("{}.zst", hash.as_ref()))).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(crate) async fn open_file(
        &self,
        metadata: crate::model::SavedFile,
    ) -> Result<OpenedFile, Error> {
        let compressed = tokio::fs::File::open(
            self.root
                .join(format!("{}.zst", metadata.content_hash.as_ref())),
        )
        .await
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::Missing
            } else {
                error.into()
            }
        })?
        .into_std()
        .await;
        Ok(OpenedFile {
            metadata,
            compressed,
        })
    }

    pub(crate) async fn materialize(&self, file: OpenedFile) -> Result<std::path::PathBuf, Error> {
        let directory = self.materialized.join(file.metadata.content_hash.as_ref());
        tokio::task::spawn_blocking(move || {
            let filename = safe_filename(&file.metadata.original_filename);
            std::fs::create_dir_all(&directory)?;
            let target = directory.join(filename);
            let mut output = tempfile::NamedTempFile::new_in(&directory)?;
            file.copy_verified(output.as_file_mut())?;
            output.as_file().sync_all()?;
            output.persist(&target).map_err(|error| error.error)?;
            Ok(target)
        })
        .await?
    }

    pub(crate) async fn open_verified(
        &self,
        file: OpenedFile,
        start: u64,
    ) -> Result<tokio::fs::File, Error> {
        use std::io::Seek as _;

        let directory = self.materialized.clone();
        tokio::task::spawn_blocking(move || {
            let mut output = match create_response_file(&directory) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if let Some(parent) = directory.parent() {
                        crate::settings::create_private_directory(parent)?;
                    }
                    crate::settings::create_private_directory(&directory)?;
                    create_response_file(&directory)?
                }
                result => result?,
            };
            file.copy_verified(&mut output)?;
            output.seek(std::io::SeekFrom::Start(start))?;
            Ok(tokio::fs::File::from_std(output))
        })
        .await?
    }
}

fn create_response_file(directory: &std::path::Path) -> std::io::Result<std::fs::File> {
    #[cfg(target_os = "linux")]
    {
        match rustix::fs::open(
            directory,
            rustix::fs::OFlags::RDWR
                | rustix::fs::OFlags::CLOEXEC
                | rustix::fs::OFlags::TMPFILE
                | rustix::fs::OFlags::EXCL,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        ) {
            Ok(file) => return Ok(file.into()),
            Err(
                rustix::io::Errno::OPNOTSUPP | rustix::io::Errno::ISDIR | rustix::io::Errno::NOENT,
            ) => {}
            Err(error) => return Err(error.into()),
        }
    }

    #[cfg(unix)]
    {
        unlink_response_file(tempfile::NamedTempFile::new_in(directory)?)
    }
    #[cfg(not(unix))]
    {
        tempfile::tempfile_in(directory)
    }
}

#[cfg(unix)]
fn unlink_response_file(temporary: tempfile::NamedTempFile) -> std::io::Result<std::fs::File> {
    let (file, path) = temporary.into_parts();
    path.close()?;
    Ok(file)
}

impl StagedFile {
    fn compress(source: Source, root: &std::path::Path) -> Result<Self, Error> {
        let mut input = source.temporary_file.reopen()?;
        let mut output = tempfile::NamedTempFile::new_in(root)?;
        let mut hasher = sha2::Sha256::new();
        let mut encoder = zstd::stream::write::Encoder::new(output.as_file_mut(), 3)?;
        let mut size = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            encoder.write_all(&buffer[..count])?;
            hasher.update(&buffer[..count]);
            size = size
                .checked_add(count as u64)
                .ok_or(Error::InvalidContent("file size overflow"))?;
        }
        encoder.finish()?;
        output.as_file().sync_all()?;
        let digest = hex::encode(hasher.finalize());
        let metadata = crate::model::SavedFile {
            content_hash: digest
                .try_into()
                .map_err(|_| Error::InvalidContent("SHA-256 digest"))?,
            original_filename: source.original_filename,
            original_size: size,
        };
        Ok(Self {
            metadata,
            compressed: output,
        })
    }
}

impl OpenedFile {
    pub(crate) async fn verify(self) -> Result<(), Error> {
        tokio::task::spawn_blocking(move || self.copy_verified(std::io::sink())).await?
    }

    fn copy_verified(self, mut output: impl std::io::Write) -> Result<(), Error> {
        let input = zstd::stream::read::Decoder::new(self.compressed)?;
        let mut input = input.take(self.metadata.original_size.saturating_add(1));
        let mut hasher = sha2::Sha256::new();
        let mut size = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            output.write_all(&buffer[..count])?;
            hasher.update(&buffer[..count]);
            size += count as u64;
        }
        if size != self.metadata.original_size
            || hex::encode(hasher.finalize()) != self.metadata.content_hash.as_ref()
        {
            return Err(Error::InvalidContent("saved content hash or size mismatch"));
        }
        Ok(())
    }
}

pub fn safe_filename(filename: &str) -> String {
    let filename = filename.rsplit(['/', '\\']).next().unwrap_or("");
    let filename: String = filename
        .chars()
        .map(|character| {
            if character.is_control() || "<>:\"|?*".contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    let filename = filename.trim_end_matches([' ', '.']);
    let stem = filename
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if filename.is_empty()
        || [
            "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
            "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
        ]
        .contains(&stem.as_str())
    {
        "resource".into()
    } else {
        let end = filename
            .char_indices()
            .find(|(index, _)| *index >= 180)
            .map_or(filename.len(), |(index, _)| index);
        filename[..end].to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    #[cfg(unix)]
    #[test]
    fn response_file_unlinks_the_named_fallback_before_use() {
        use std::os::unix::fs::MetadataExt as _;

        let directory = tempfile::tempdir().unwrap();
        let temporary = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        let file = super::unlink_response_file(temporary).unwrap();
        assert_eq!(file.metadata().unwrap().nlink(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn response_file_rejects_unlink_failure() {
        let directory = tempfile::tempdir().unwrap();
        let temporary = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
        std::fs::rename(temporary.path(), directory.path().join("original")).unwrap();
        std::fs::create_dir(temporary.path()).unwrap();

        assert!(super::unlink_response_file(temporary).is_err());
    }

    #[tokio::test]
    async fn verified_read_recreates_the_missing_temporary_directory() {
        use tokio::io::AsyncReadExt as _;

        let temporary = tempfile::tempdir().unwrap();
        let store =
            super::Store::new(temporary.path().join("resources"), temporary.path()).unwrap();
        let mut input = tempfile::NamedTempFile::new_in(temporary.path()).unwrap();
        input.write_all(b"saved").unwrap();
        let metadata = store
            .save_fixture(super::Source {
                temporary_file: input,
                original_filename: "file.txt".into(),
            })
            .await
            .unwrap();
        std::fs::remove_dir_all(store.materialized.parent().unwrap()).unwrap();
        let file = store.open_file(metadata).await.unwrap();
        let mut reader = store.open_verified(file, 0).await.unwrap();
        let mut content = Vec::new();
        reader.read_to_end(&mut content).await.unwrap();
        assert_eq!(content, b"saved");
    }

    #[tokio::test]
    async fn content_is_compressed_addressed_verified_and_repaired() {
        let temporary = tempfile::tempdir().unwrap();
        let store =
            super::Store::new(temporary.path().join("resources"), temporary.path()).unwrap();
        let content = b"hello world".repeat(10000);
        let mut input = tempfile::NamedTempFile::new_in(temporary.path()).unwrap();
        input.write_all(&content).unwrap();
        let staged = store
            .stage_file(super::Source {
                temporary_file: input,
                original_filename: "../../lecture.txt".into(),
            })
            .await
            .unwrap();
        assert!(matches!(
            store.open_file(staged.metadata.clone()).await,
            Err(super::Error::Missing)
        ));
        let metadata = store.publish_file(staged).await.unwrap();
        assert_eq!(metadata.original_size, content.len() as u64);
        let file = store.open_file(metadata.clone()).await.unwrap();
        let path = store.materialize(file).await.unwrap();
        assert_eq!(path.file_name().unwrap(), "lecture.txt");
        assert_eq!(std::fs::read(&path).unwrap(), content);
        std::fs::write(&path, b"modified by viewer").unwrap();
        let file = store.open_file(metadata.clone()).await.unwrap();
        assert_eq!(
            std::fs::read(store.materialize(file).await.unwrap()).unwrap(),
            content
        );
        let compressed = temporary
            .path()
            .join("resources")
            .join(format!("{}.zst", metadata.content_hash.as_ref()));
        std::fs::write(&compressed, b"corrupt").unwrap();
        assert!(
            store
                .open_file(metadata.clone())
                .await
                .unwrap()
                .verify()
                .await
                .is_err()
        );
        let mut input = tempfile::NamedTempFile::new_in(temporary.path()).unwrap();
        input.write_all(&content).unwrap();
        let repaired = store
            .save_fixture(super::Source {
                temporary_file: input,
                original_filename: "lecture.txt".into(),
            })
            .await
            .unwrap();
        assert_eq!(repaired.content_hash, metadata.content_hash);
        let file = store.open_file(repaired).await.unwrap();
        assert_eq!(
            std::fs::read(store.materialize(file).await.unwrap()).unwrap(),
            content
        );
    }

    #[tokio::test]
    async fn compressed_content_rejects_incorrect_sizes_and_hashes() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("resources");
        let store = super::Store::new(root.clone(), temporary.path()).unwrap();
        let metadata = crate::model::SavedFile {
            content_hash: hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"hello"))
                .try_into()
                .unwrap(),
            original_filename: "file.txt".into(),
            original_size: 5,
        };
        let path = root.join(format!("{}.zst", metadata.content_hash.as_ref()));
        std::fs::write(
            &path,
            zstd::stream::encode_all(b"hello".as_slice(), 3).unwrap(),
        )
        .unwrap();
        let file = store.open_file(metadata.clone()).await.unwrap();
        assert_eq!(
            std::fs::read(store.materialize(file).await.unwrap()).unwrap(),
            b"hello"
        );
        let mut wrong = metadata.clone();
        wrong.original_size = 4;
        assert!(
            store
                .open_file(wrong)
                .await
                .unwrap()
                .verify()
                .await
                .is_err()
        );
        std::fs::write(
            &path,
            zstd::stream::encode_all(b"jello".as_slice(), 3).unwrap(),
        )
        .unwrap();
        assert!(
            store
                .open_file(metadata)
                .await
                .unwrap()
                .verify()
                .await
                .is_err()
        );
    }

    #[test]
    fn filenames_cannot_escape_the_materialization_directory() {
        for (input, expected) in [
            ("../../file.pdf", "file.pdf"),
            ("C:\\folder\\file.pdf", "file.pdf"),
            ("..", "resource"),
            ("CON.txt", "resource"),
            ("", "resource"),
            ("a\r\nb.txt", "a__b.txt"),
        ] {
            assert_eq!(super::safe_filename(input), expected);
        }
    }
}
