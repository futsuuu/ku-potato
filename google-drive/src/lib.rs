//! Google Drive HTTP client. No browser, database or filesystem access.
//!
//! Pass a caller-managed cookie store, which may be empty for public content.
//! Account 0 is used. A Google login redirect is reported as
//! `request::Error::AuthenticationRequired`; this client does not drive login.
//!
//! ```no_run
//! # async fn example() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
//! use futures_util::StreamExt as _;
//!
//! let cookies = std::sync::Arc::new(reqwest::cookie::Jar::default());
//! let client = google_drive::Client::new(cookies)?;
//! let Some(google_drive::link::Link::Folder(folder)) =
//!     google_drive::link::Link::parse("https://drive.google.com/drive/folders/folder_id")
//! else {
//!     panic!("expected a Google Drive folder link");
//! };
//! let listing = client.list_folder(&folder).await?;
//! for entry in listing.entries {
//!     if let Some(google_drive::link::Link::File(link)) =
//!         google_drive::link::Link::from_url(&entry.url)
//!     {
//!         let download = client.download_file(&link).await?;
//!         let stream = download.bytes_stream();
//!         futures_util::pin_mut!(stream);
//!         while let Some(chunk) = stream.next().await {
//!             let bytes = chunk?; // Pass to a caller-owned sink.
//!         }
//!     }
//! }
//! # Ok(())
//! # }
//! ```
pub mod download;
pub mod folder;
pub mod link;
pub mod request;

/// Reusable HTTP client. Cookie scoping, expiry and validation belong to its cookie store.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
}

impl Client {
    /// Uses the supplied store for both outgoing cookies and response cookies.
    /// An empty store is valid: public files do not require authentication.
    ///
    /// ```
    /// let cookies = std::sync::Arc::new(reqwest::cookie::Jar::default());
    /// let client = google_drive::Client::new(cookies)?;
    /// # Ok::<(), reqwest::Error>(())
    /// ```
    pub fn new(
        cookies: std::sync::Arc<impl reqwest::cookie::CookieStore + 'static>,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .cookie_provider(cookies)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(std::time::Duration::from_secs(30))
            .build()?;
        Ok(Self { http })
    }

    /// Returns metadata and a streaming body, without creating a local file.
    pub async fn download_file(
        &self,
        link: &link::File,
    ) -> Result<download::Response, download::Error> {
        download::download_file(&self.http, link).await
    }

    /// Lists the direct children visible in the embedded view for account 0.
    ///
    /// No API key, OAuth token or JavaScript execution is required.
    /// Pagination and completeness are not guaranteed by this endpoint. Do not infer
    /// deletion from missing entries. Shortcuts are not resolved and folders are not traversed.
    pub async fn list_folder(&self, link: &link::Folder) -> Result<folder::Listing, folder::Error> {
        folder::list_folder(&self.http, link).await
    }
}
