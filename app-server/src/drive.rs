use futures_util::StreamExt as _;
use tokio::io::AsyncWriteExt as _;

mod cookies;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Could not create the Google Drive client: {0}")]
    Client(#[source] reqwest::Error),
    #[error("Invalid cookie domain: {0}")]
    CookieDomain(#[source] url::ParseError),
    #[error("Invalid cookie expiration timestamp")]
    CookieExpiration,
    #[error(transparent)]
    Download(#[from] google_drive::download::Error),
    #[error(transparent)]
    Folder(#[from] google_drive::folder::Error),
    #[error(transparent)]
    Stream(#[from] google_drive::download::StreamError),
    #[error("Could not store downloaded content: {0}")]
    Storage(#[source] std::io::Error),
}

pub fn create_client(
    cookies: Vec<crate::browser::v1::Cookie>,
) -> Result<google_drive::Client, Error> {
    let store = cookies::create_cookie_store(cookies)?;
    google_drive::Client::new(std::sync::Arc::new(store)).map_err(Error::Client)
}

pub async fn find_linked_resource(
    archive: &crate::archive::Store,
    url: &str,
) -> Result<Option<crate::model::GoogleDrive>, crate::archive::Error> {
    let Ok(url) = url::Url::parse(url) else {
        return Ok(None);
    };
    if let Some(link) = google_drive::download::Link::parse(&url) {
        let id = link.id().to_owned().into();
        let saved_file = archive.find_google_drive_saved_file(&id).await?;
        Ok(Some(crate::model::GoogleDrive::File { id, saved_file }))
    } else {
        Ok(
            google_drive::folder::Link::parse(&url).map(|link| crate::model::GoogleDrive::Folder {
                id: link.id().to_owned().into(),
            }),
        )
    }
}

pub async fn download_file(
    client: &google_drive::Client,
    link: &google_drive::download::Link,
    temporary: &std::path::Path,
) -> Result<crate::files::Source, Error> {
    let download = client.download_file(link).await?;
    let filename = download.filename.clone();
    let file = tempfile::NamedTempFile::new_in(temporary).map_err(Error::Storage)?;
    let mut output = tokio::fs::File::from_std(file.reopen().map_err(Error::Storage)?);
    let stream = download.bytes_stream();
    futures_util::pin_mut!(stream);
    while let Some(chunk) = stream.next().await {
        output.write_all(&chunk?).await.map_err(Error::Storage)?;
    }
    output.sync_all().await.map_err(Error::Storage)?;
    Ok(crate::files::Source {
        temporary_file: file,
        original_filename: filename,
    })
}
