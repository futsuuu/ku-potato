#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    File(File),
    Folder(Folder),
}

impl Link {
    pub fn parse(input: &str) -> Option<Self> {
        Self::from_url(&url::Url::parse(input).ok()?)
    }

    pub fn from_url(url: &url::Url) -> Option<Self> {
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let parts: Vec<_> = url.path().trim_matches('/').split('/').collect();
        let file = |id| Fields::parse(url, id).map(|fields| Self::File(File(fields)));
        let folder = |id| Fields::parse(url, id).map(|fields| Self::Folder(Folder(fields)));
        match (url.host_str()?, parts.as_slice()) {
            ("drive.google.com", ["file", "d", id, ..])
            | ("colab.research.google.com", ["drive", id, ..]) => file(Some(*id)),
            ("drive.google.com", ["open" | "uc" | "download"]) => file(None),
            ("docs.google.com", ["document" | "presentation" | "spreadsheets", "d", id, ..])
                if *id != "e" =>
            {
                file(Some(*id))
            }
            (
                "docs.google.com",
                [
                    "document" | "presentation" | "spreadsheets",
                    "u",
                    _,
                    "d",
                    id,
                    ..,
                ],
            ) => file(Some(*id)),
            ("drive.google.com", ["drive", "folders", id] | ["drive", "u", "0", "folders", id]) => {
                folder(Some(*id))
            }
            ("drive.google.com", ["embeddedfolderview"] | ["u", "0", "embeddedfolderview"]) => {
                folder(None)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct File(Fields);

impl File {
    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub(crate) fn resource_key(&self) -> Option<&str> {
        self.0.resource_key.as_deref()
    }

    pub(crate) fn download_url(&self) -> url::Url {
        self.0.request_url(
            "https://drive.google.com/uc",
            &[("export", "download"), ("authuser", "0")],
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Folder(Fields);

impl Folder {
    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub(crate) fn embedded_view_url(&self) -> url::Url {
        self.0
            .request_url("https://drive.google.com/u/0/embeddedfolderview", &[])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Fields {
    id: String,
    resource_key: Option<String>,
}

impl Fields {
    fn parse(url: &url::Url, id: Option<&str>) -> Option<Self> {
        let mut id = id.map(std::borrow::Cow::Borrowed);
        let mut resource_key = None;
        for (name, value) in url.query_pairs() {
            match name.as_ref() {
                "id" if id.is_none() => id = Some(value),
                "resourcekey" if resource_key.is_none() => resource_key = Some(value.into_owned()),
                _ => (),
            }
            if id.is_some() && resource_key.is_some() {
                break;
            }
        }
        let id = id?;
        if id.is_empty()
            || id.len() > 256
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        {
            return None;
        }
        Some(Self {
            id: id.into_owned(),
            resource_key,
        })
    }

    fn request_url(&self, endpoint: &str, parameters: &[(&str, &str)]) -> url::Url {
        let mut url = url::Url::parse(endpoint).unwrap();
        url.query_pairs_mut()
            .append_pair("id", &self.id)
            .extend_pairs(parameters)
            .extend_pairs(self.resource_key.as_deref().map(|key| ("resourcekey", key)));
        url
    }
}

#[test]
fn supported_links_become_canonical_download_destinations() {
    for input in [
        "https://drive.google.com/file/d/abc_123/view",
        "https://drive.google.com/open?id=abc_123",
        "https://drive.google.com/uc?id=abc_123&export=download",
        "https://docs.google.com/document/d/abc_123/edit",
        "https://docs.google.com/presentation/u/0/d/abc_123/edit",
        "https://docs.google.com/spreadsheets/d/abc_123/edit",
        "https://colab.research.google.com/drive/abc_123",
    ] {
        let Some(Link::File(link)) = Link::parse(input) else {
            panic!("expected a file link for {input}");
        };
        assert_eq!(link.id(), "abc_123");
        let url = link.download_url();
        assert_eq!(
            url.as_str(),
            "https://drive.google.com/uc?id=abc_123&export=download&authuser=0"
        );
    }
    let Some(Link::File(link)) =
        Link::parse("https://drive.google.com/file/d/abc/view?id=other&resourcekey=secret%26key")
    else {
        panic!("expected a file link");
    };
    assert_eq!(
        Link::parse("https://docs.google.com/document/d/abc/edit?resourcekey=secret%26key"),
        Some(Link::File(link.clone())),
    );
    assert_eq!(
        Link::parse(
            "https://drive.google.com/open?resourcekey=secret%26key&id=abc&id=other&resourcekey=other"
        ),
        Some(Link::File(link.clone())),
    );
    let url = link.download_url();
    assert!(
        url.query_pairs()
            .any(|(key, value)| key == "resourcekey" && value == "secret&key")
    );
}

#[test]
fn other_links_are_not_fetched() {
    for input in [
        "not a URL",
        "http://drive.google.com/file/d/id/view",
        "https://drive.google.com.evil.example/file/d/id/view",
        "https://drive.google.com:444/file/d/id/view",
        "https://drive.google.com/open?id=../secret",
        "https://docs.google.com/document/d/e/published/view",
        "https://example.com/file",
    ] {
        assert!(Link::parse(input).is_none(), "{input}");
    }
}

#[test]
fn embedded_folder_links_preserve_the_resource_key() {
    let parse = |input| {
        let Some(Link::Folder(folder)) = Link::parse(input) else {
            panic!("expected a folder link for {input}");
        };
        folder
    };
    let expected = parse("https://drive.google.com/drive/folders/root?resourcekey=key#list");
    for input in [
        "https://drive.google.com/drive/u/0/folders/root?resourcekey=key",
        "https://drive.google.com/embeddedfolderview?id=root&resourcekey=key",
        "https://drive.google.com/u/0/embeddedfolderview?id=root&resourcekey=key",
    ] {
        assert_eq!(parse(input), expected);
    }
    assert_eq!(expected.id(), "root");
    assert_eq!(
        expected.embedded_view_url().as_str(),
        "https://drive.google.com/u/0/embeddedfolderview?id=root&resourcekey=key"
    );
}

#[test]
fn unsupported_folder_links_are_rejected() {
    for input in [
        "http://drive.google.com/drive/folders/root",
        "https://drive.google.com.evil.example/drive/folders/root",
        "https://user@drive.google.com/drive/folders/root",
        "https://drive.google.com:444/drive/folders/root",
        "https://drive.google.com/drive/folders/root/other",
        "https://drive.google.com/drive/u/1/folders/root",
        "https://drive.google.com/embeddedfolderview?id=bad%2Fid",
        "https://drive.google.com/embeddedfolderview",
    ] {
        assert!(Link::parse(input).is_none(), "{input}");
    }
}
