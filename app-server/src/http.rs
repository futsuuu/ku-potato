pub mod error;
mod saved_file;

use axum::response::IntoResponse as _;

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("{0}")]
    InvalidInput(String),
    #[error(transparent)]
    InvalidValue(#[from] crate::model::InvalidValue),
    #[error("Request body exceeds the size limit")]
    BodyTooLarge,
    #[error("Only local clients are accepted")]
    Forbidden,
    #[error("API endpoint not found")]
    NotFound,
    #[error("Could not read the saved WebAuthn credential state: {0}")]
    WebAuthnState(#[source] crate::user_browser::Error),
    #[error(transparent)]
    Archive(#[from] crate::archive::Error),
    #[error(transparent)]
    Files(#[from] crate::files::Error),
    #[error("Could not build a response header: {0}")]
    Header(#[from] axum::http::header::InvalidHeaderValue),
}

impl From<crate::operation::OpenSavedFileError> for Error {
    fn from(error: crate::operation::OpenSavedFileError) -> Self {
        match error {
            crate::operation::OpenSavedFileError::Archive(error) => Self::Archive(error),
            crate::operation::OpenSavedFileError::Files(error) => Self::Files(error),
        }
    }
}

impl axum::response::IntoResponse for Error {
    fn into_response(self) -> axum::response::Response {
        let public = error::Details::from(&self);
        let status = public.reason.status_code();
        if status.is_server_error() {
            tracing::error!(error = %self, "HTTP operation failed");
        }
        (status, axum::Json(ErrorBody { error: public })).into_response()
    }
}

impl From<axum::extract::rejection::JsonRejection> for Error {
    fn from(error: axum::extract::rejection::JsonRejection) -> Self {
        if error.status() == axum::http::StatusCode::PAYLOAD_TOO_LARGE {
            Self::BodyTooLarge
        } else {
            Self::InvalidInput(error.body_text())
        }
    }
}

#[derive(Clone)]
struct State {
    operations: std::sync::Arc<crate::operation::Coordinator>,
    authority: std::net::SocketAddr,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct Data<T> {
    pub data: T,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    pub error: error::Details,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
#[schema(example = json!({
    "error": {
        "reason": "cancelled",
        "message": "The browser operation was cancelled"
    }
}))]
pub struct OperationErrorBody {
    pub error: crate::error::Public,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OperationState {
    Running,
    Succeeded,
    Blocked,
    Cancelled,
    Failed,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct OperationStatus {
    pub status: OperationState,
    #[schema(value_type = u32, minimum = 1)]
    pub attempt: std::num::NonZeroU32,
    pub progress: crate::operation::Progress,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(tag = "event", content = "data", rename_all = "kebab-case")]
pub enum StreamEvent<T> {
    Status(OperationStatus),
    Result(Data<T>),
    Error(OperationErrorBody),
}

#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum StreamEventWithPreview<T> {
    Operation(StreamEvent<T>),
    Preview {
        #[schema(inline)]
        event: PreviewEvent,
        data: Data<T>,
    },
}

#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PreviewEvent {
    Preview,
}

impl<T: serde::Serialize> StreamEvent<T> {
    fn into_sse(self) -> Result<axum::response::sse::Event, axum::Error> {
        let event = axum::response::sse::Event::default();
        match self {
            Self::Status(status) => event.event("status").json_data(status),
            Self::Result(result) => event.event("result").json_data(result),
            Self::Error(error) => event.event("error").json_data(error),
        }
    }
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct Health {
    status: &'static str,
    service: &'static str,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
struct ResourcePath {
    #[schema(value_type = String)]
    path: std::path::PathBuf,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceIdentifiers {
    material_id: crate::model::MaterialId,
    resource_id: crate::model::ResourceId,
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({ "url": "https://drive.google.com/file/d/drive_file-123/view" }))]
struct GoogleDriveDownloadInput {
    /// Must be a supported Google Drive file link.
    url: String,
}

#[derive(serde::Deserialize, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct GoogleDriveFolderInput {
    /// Must be a supported Google Drive folder link.
    #[param(
        inline,
        example = "https://drive.google.com/drive/folders/folder_123?resourcekey=key"
    )]
    url: String,
    #[serde(default)]
    #[param(inline)]
    sync: crate::model::SyncPolicy,
}

struct Binary;

impl utoipa::PartialSchema for Binary {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .format(Some(utoipa::openapi::schema::SchemaFormat::KnownFormat(
                utoipa::openapi::schema::KnownFormat::Binary,
            )))
            .into()
    }
}

impl utoipa::ToSchema for Binary {}

#[derive(Default, serde::Deserialize, utoipa::ToSchema)]
#[serde(default, deny_unknown_fields)]
#[schema(
    description = "Set interactive to allow manual authentication in a visible browser on the server machine."
)]
struct AuthenticationInput {
    interactive: bool,
}

#[derive(Default, serde::Deserialize, utoipa::IntoParams)]
#[serde(default, deny_unknown_fields)]
#[into_params(parameter_in = Query)]
struct Synchronization {
    #[param(inline)]
    sync: crate::model::SyncPolicy,
}

const STREAM_DESCRIPTION: &str = "Valid requests return HTTP 200 with an SSE stream. The server sends zero or more running status events and one final status event (succeeded, blocked, cancelled, or failed). Exactly one result or error event follows the final status, then the stream closes. Operation outcomes do not change the HTTP status: authentication-required is blocked, cancelled is cancelled, and other errors are failed. HTTP errors describe request rejection before streaming. Disconnecting detaches observation; execution continues. Repeat the request to observe equivalent active work.";
const DOWNLOAD_STREAM_RESPONSE_DESCRIPTION: &str = "The job timeout applies until saved-file publication begins. Once publication begins, the stream waits for the save result.";

#[derive(utoipa::OpenApi)]
#[openapi(info(
    title = "KU-POTATO HTTP API",
    description = "Single-account loopback API. Feature endpoints stream typed results, operation status, and progress using SSE. Replay the feature request to retry."
))]
struct Documentation;

fn routes() -> utoipa_axum::router::OpenApiRouter<State> {
    utoipa_axum::router::OpenApiRouter::with_openapi(<Documentation as utoipa::OpenApi>::openapi())
        .routes(utoipa_axum::routes!(health))
        .routes(utoipa_axum::routes!(cached_kogakuin_sso))
        .routes(utoipa_axum::routes!(cached_google))
        .routes(utoipa_axum::routes!(login))
        .routes(utoipa_axum::routes!(check))
        .routes(utoipa_axum::routes!(google_login))
        .routes(utoipa_axum::routes!(google_check))
        .routes(utoipa_axum::routes!(
            registration,
            register,
            delete_registration
        ))
        .routes(utoipa_axum::routes!(courses))
        .routes(utoipa_axum::routes!(materials))
        .routes(utoipa_axum::routes!(assignments))
        .routes(utoipa_axum::routes!(detail))
        .routes(utoipa_axum::routes!(download))
        .routes(utoipa_axum::routes!(prepare))
        .routes(utoipa_axum::routes!(file, head_file))
        .routes(utoipa_axum::routes!(google_drive_list_folder))
        .routes(utoipa_axum::routes!(google_drive_download))
        .routes(utoipa_axum::routes!(google_drive_prepare))
        .routes(utoipa_axum::routes!(
            google_drive_file,
            google_drive_head_file
        ))
        .routes(utoipa_axum::routes!(specification))
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    routes().into_openapi()
}

pub fn router(
    operations: std::sync::Arc<crate::operation::Coordinator>,
    authority: std::net::SocketAddr,
) -> axum::Router {
    let state = State {
        operations,
        authority,
    };
    let (router, _) = routes().split_for_parts();
    router
        .fallback(|| async { Error::NotFound })
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            local_only,
        ))
        .layer(axum::middleware::from_fn(crate::telemetry::observe_http))
        .with_state(state)
}

fn desktop_origin(origin: &str) -> bool {
    matches!(
        origin,
        "http://wails.localhost"
            | "http://wails.localhost:9245"
            | "http://wails.localhost:34115"
            | "wails://localhost"
            | "wails://localhost:9245"
            | "wails://wails"
            | "wails://wails:34115"
            | "wails://wails.localhost:34115"
    )
}

async fn local_only(
    axum::extract::State(state): axum::extract::State<State>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let host = request
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let authority = host.parse::<axum::http::uri::Authority>().ok();
    let local = authority.as_ref().is_some_and(|authority| {
        authority.port_u16() == Some(state.authority.port())
            && (authority.host() == "localhost"
                || authority
                    .host()
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback()))
    });
    let origin = request
        .headers()
        .get(axum::http::header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let trusted = origin.as_deref().is_some_and(desktop_origin);
    let same_origin = origin
        .as_deref()
        .is_none_or(|origin| origin == format!("http://{host}"));
    let cross_site = request
        .headers()
        .get("Sec-Fetch-Site")
        .is_some_and(|value| value == "cross-site");
    let mut response = if !local || !trusted && (!same_origin || cross_site) {
        Error::Forbidden.into_response()
    } else if trusted && request.method() == axum::http::Method::OPTIONS {
        let method = request
            .headers()
            .get("Access-Control-Request-Method")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        let headers = request
            .headers()
            .get("Access-Control-Request-Headers")
            .and_then(|value| value.to_str().ok())
            .unwrap_or("");
        const ALLOWED_HEADERS: &str = "Content-Type, Range, If-Range, If-Match, If-None-Match";
        if !matches!(method, "GET" | "POST" | "DELETE" | "HEAD")
            || headers.split(',').map(str::trim).any(|header| {
                !header.is_empty()
                    && !ALLOWED_HEADERS
                        .split(", ")
                        .any(|allowed| header.eq_ignore_ascii_case(allowed))
            })
        {
            Error::Forbidden.into_response()
        } else {
            (
                axum::http::StatusCode::NO_CONTENT,
                [
                    ("Access-Control-Allow-Methods", "GET, POST, DELETE, HEAD"),
                    ("Access-Control-Allow-Headers", ALLOWED_HEADERS),
                ],
            )
                .into_response()
        }
    } else {
        next.run(request).await
    };
    if response.status() == axum::http::StatusCode::BAD_REQUEST
        && !response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .is_some_and(|value| value == "application/json")
    {
        response = Error::InvalidInput("Invalid request parameters".into()).into_response();
    }
    response.headers_mut().insert(
        "X-Content-Type-Options",
        axum::http::HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    if trusted
        && let Some(origin) =
            origin.and_then(|origin| origin.parse::<axum::http::HeaderValue>().ok())
    {
        response
            .headers_mut()
            .insert("Access-Control-Allow-Origin", origin);
        response.headers_mut().append(
            axum::http::header::VARY,
            axum::http::HeaderValue::from_static("Origin"),
        );
        response.headers_mut().insert(
            "Access-Control-Expose-Headers",
            axum::http::HeaderValue::from_static(
                "Accept-Ranges, Content-Disposition, Content-Range, ETag",
            ),
        );
    }
    response
}

#[utoipa::path(
    get,
    path = "/healthz",
    operation_id = "health",
    summary = "Check HTTP process",
    description = "Reports HTTP process availability without starting browser work.",
    responses(
        (status = 200, body = Health),
        (status = 403, body = ErrorBody)
    )
)]
async fn health() -> axum::Json<Health> {
    axum::Json(Health {
        status: "ok",
        service: "ku-potato-server",
    })
}

#[utoipa::path(
    get,
    path = "/openapi.json",
    summary = "Read the generated OpenAPI document",
    description = "Generated from the same Rust routes and schemas used by this server.",
    responses(
        (status = 200, body = serde_json::Value),
        (status = 403, body = ErrorBody)
    )
)]
async fn specification() -> axum::Json<utoipa::openapi::OpenApi> {
    axum::Json(openapi())
}

#[utoipa::path(
    get,
    path = "/auth",
    operation_id = "getCachedAuthenticationState",
    summary = "Read cached Kogakuin SSO authentication state",
    description = "Returns the last observed Kogakuin SSO authentication state without starting an authentication check.",
    responses(
        (status = 200, body = Data<crate::model::Authentication>),
        (status = 403, body = ErrorBody)
    )
)]
async fn cached_kogakuin_sso(
    axum::extract::State(state): axum::extract::State<State>,
) -> axum::Json<Data<crate::model::Authentication>> {
    axum::Json(Data {
        data: state
            .operations
            .cached_authentication(crate::user_browser::Provider::KogakuinSso)
            .await,
    })
}

#[utoipa::path(
    get,
    path = "/auth/google",
    operation_id = "getCachedGoogleAuthenticationState",
    summary = "Read cached Google authentication state",
    description = "Returns the last observed Google authentication state without starting an authentication check.",
    responses(
        (status = 200, body = Data<crate::model::Authentication>),
        (status = 403, body = ErrorBody)
    )
)]
async fn cached_google(
    axum::extract::State(state): axum::extract::State<State>,
) -> axum::Json<Data<crate::model::Authentication>> {
    axum::Json(Data {
        data: state
            .operations
            .cached_authentication(crate::user_browser::Provider::Google)
            .await,
    })
}

#[utoipa::path(
    get,
    path = "/auth/webauthn",
    operation_id = "getWebAuthn",
    summary = "Read saved WebAuthn credential state",
    description = "Reports whether a saved virtual WebAuthn credential is registered.",
    responses(
        (status = 200, body = Data<crate::model::Registration>),
        (status = 403, body = ErrorBody),
        (
            status = 502,
            description = "The user browser failed to read credential state.",
            body = ErrorBody
        ),
        (status = 503, description = "The user browser service is unavailable.", body = ErrorBody),
        (status = 504, description = "The credential state request timed out.", body = ErrorBody)
    )
)]
async fn registration(
    axum::extract::State(state): axum::extract::State<State>,
) -> Result<axum::Json<Data<crate::model::Registration>>, Error> {
    Ok(axum::Json(Data {
        data: crate::model::Registration {
            registered: state
                .operations
                .user_browser
                .is_web_authn_credential_registered()
                .await
                .map_err(Error::WebAuthnState)?,
        },
    }))
}

#[utoipa::path(
    post,
    path = "/auth/login",
    operation_id = "login",
    request_body = AuthenticationInput,
    summary = "Log in to Kogakuin SSO",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Authentication>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 413, body = ErrorBody)
    )
)]
async fn login(
    axum::extract::State(state): axum::extract::State<State>,
    input: Result<axum::Json<AuthenticationInput>, axum::extract::rejection::JsonRejection>,
) -> Result<axum::response::Response, Error> {
    let axum::Json(input) = input?;
    Ok(stream_operation(
        state.operations,
        crate::operation::Request::Login {
            provider: crate::user_browser::Provider::KogakuinSso,
            interactive: input.interactive,
        },
    )
    .await)
}

#[utoipa::path(
    post,
    path = "/auth/google/login",
    operation_id = "googleLogin",
    request_body = AuthenticationInput,
    summary = "Log in to Google and save the session",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Authentication>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 413, body = ErrorBody)
    )
)]
async fn google_login(
    axum::extract::State(state): axum::extract::State<State>,
    input: Result<axum::Json<AuthenticationInput>, axum::extract::rejection::JsonRejection>,
) -> Result<axum::response::Response, Error> {
    let axum::Json(input) = input?;
    Ok(stream_operation(
        state.operations,
        crate::operation::Request::Login {
            provider: crate::user_browser::Provider::Google,
            interactive: input.interactive,
        },
    )
    .await)
}

#[utoipa::path(
    post,
    path = "/auth/check",
    operation_id = "checkAuthentication",
    summary = "Check Kogakuin SSO authentication",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Authentication>],
            content_type = "text/event-stream"
        ),
        (status = 403, body = ErrorBody)
    )
)]
async fn check(
    axum::extract::State(state): axum::extract::State<State>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::CheckAuthentication(crate::user_browser::Provider::KogakuinSso),
    )
    .await
}

#[utoipa::path(
    post,
    path = "/auth/google/check",
    operation_id = "checkGoogleAuthentication",
    summary = "Check the saved Google session",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Authentication>],
            content_type = "text/event-stream"
        ),
        (status = 403, body = ErrorBody)
    )
)]
async fn google_check(
    axum::extract::State(state): axum::extract::State<State>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::CheckAuthentication(crate::user_browser::Provider::Google),
    )
    .await
}

#[utoipa::path(
    post,
    path = "/auth/webauthn",
    operation_id = "registerWebAuthn",
    request_body = AuthenticationInput,
    summary = "Register virtual WebAuthn credential",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Registration>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 413, body = ErrorBody)
    )
)]
async fn register(
    axum::extract::State(state): axum::extract::State<State>,
    input: Result<axum::Json<AuthenticationInput>, axum::extract::rejection::JsonRejection>,
) -> Result<axum::response::Response, Error> {
    let axum::Json(input) = input?;
    Ok(stream_operation(
        state.operations,
        crate::operation::Request::RegisterWebAuthnCredential {
            interactive: input.interactive,
        },
    )
    .await)
}

#[utoipa::path(
    delete,
    path = "/auth/webauthn",
    operation_id = "deleteWebAuthn",
    summary = "Delete saved WebAuthn credential",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Registration>],
            content_type = "text/event-stream"
        ),
        (status = 403, body = ErrorBody)
    )
)]
async fn delete_registration(
    axum::extract::State(state): axum::extract::State<State>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::DeleteWebAuthnCredential,
    )
    .await
}

#[utoipa::path(
    get,
    path = "/courses",
    operation_id = "listCourses",
    params(Synchronization),
    summary = "Read or synchronize courses",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<Vec<crate::model::Course>>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn courses(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Query(input): axum::extract::Query<Synchronization>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::Courses(input.sync),
    )
    .await
}

#[utoipa::path(
    get,
    path = "/courses/{courseId}/materials",
    operation_id = "listMaterials",
    params(
        ("courseId" = crate::model::CourseId, Path),
        Synchronization
    ),
    summary = "Read or synchronize course materials",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::CourseMaterials>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn materials(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(course): axum::extract::Path<crate::model::CourseId>,
    axum::extract::Query(input): axum::extract::Query<Synchronization>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::Materials {
            course,
            policy: input.sync,
        },
    )
    .await
}

fn parse_assignment_query(raw: Option<&str>) -> Result<crate::operation::Request, Error> {
    let mut policy = None;
    let mut courses = Vec::new();
    for (name, value) in url::form_urlencoded::parse(raw.unwrap_or("").as_bytes()) {
        match name.as_ref() {
            "sync" if policy.is_none() => {
                policy = Some(
                    serde_json::from_value(serde_json::Value::String(value.into_owned())).map_err(
                        |_| Error::InvalidInput("sync must be auto, true, or false".into()),
                    )?,
                );
            }
            "sync" => {
                return Err(Error::InvalidInput("sync must not be repeated".into()));
            }
            "courseId" if courses.len() < 500 => courses.push(value.into_owned().into()),
            "courseId" => return Err(Error::InvalidInput("Too many courses".into())),
            _ => (),
        }
    }
    Ok(crate::operation::Request::Assignments {
        courses,
        policy: policy.unwrap_or_default(),
    })
}

#[utoipa::path(
    get,
    path = "/assignments",
    operation_id = "listAssignments",
    params(
        Synchronization,
        (
            "courseId" = Option<Vec<crate::model::CourseId>>,
            Query,
            style = Form,
            explode = true,
            max_items = 500,
            description = "Repeat to select courses; omission uses the courses selected by the synchronization policy."
        )
    ),
    summary = "Read or synchronize assignments",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::Assignments>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn assignments(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<axum::response::Response, Error> {
    let request = parse_assignment_query(raw.as_deref())?;
    Ok(stream_operation(state.operations, request).await)
}

#[utoipa::path(
    get,
    path = "/materials/{materialId}",
    operation_id = "getMaterial",
    params(
        ("materialId" = crate::model::MaterialId, Path),
        Synchronization
    ),
    summary = "Read or synchronize material details",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            description = "When sync=auto fetches missing details for a supported, linked, non-archived material with a saved listing, the first event is a single preview of that listing. Synchronization may already be in progress or complete when the preview is sent.",
            body = [StreamEventWithPreview<crate::model::Detail>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn detail(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(material): axum::extract::Path<crate::model::MaterialId>,
    axum::extract::Query(input): axum::extract::Query<Synchronization>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::Detail {
            material,
            policy: input.sync,
        },
    )
    .await
}

#[utoipa::path(
    post,
    path = "/materials/{materialId}/resources/{resourceId}/download",
    operation_id = "downloadResource",
    params(
        ("materialId" = crate::model::MaterialId, Path),
        ("resourceId" = crate::model::ResourceId, Path)
    ),
    summary = "Acquire and save an LMS file or return an external link",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            description = DOWNLOAD_STREAM_RESPONSE_DESCRIPTION,
            body = [StreamEvent<crate::model::Download>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn download(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(ResourceIdentifiers {
        material_id: material,
        resource_id: resource,
    }): axum::extract::Path<ResourceIdentifiers>,
) -> axum::response::Response {
    stream_operation(
        state.operations,
        crate::operation::Request::Download { material, resource },
    )
    .await
}

async fn stream_operation(
    operations: std::sync::Arc<crate::operation::Coordinator>,
    request: crate::operation::Request,
) -> axum::response::Response {
    let crate::operation::Observation {
        preview,
        mut updates,
    } = operations.observe_or_start(request).await;
    let stream = async_stream::stream! {
        if let Some(data) = preview {
            yield axum::response::sse::Event::default().event("preview").json_data(Data { data });
        }
        loop {
            let update = updates.borrow_and_update().clone();
            match update {
                crate::operation::Update::Running(progress) => {
                    yield StreamEvent::<serde_json::Value>::Status(OperationStatus {
                        status: OperationState::Running,
                        attempt: std::num::NonZeroU32::MIN,
                        progress
                    })
                    .into_sse();
                }
                crate::operation::Update::Finished(result) => {
                    let status = match &result {
                        Ok(_) => OperationState::Succeeded,
                        Err(error)
                            if error.reason == crate::error::Reason::AuthenticationRequired =>
                            OperationState::Blocked,
                        Err(error) if error.reason == crate::error::Reason::Cancelled =>
                            OperationState::Cancelled,
                        Err(_) => OperationState::Failed,
                    };
                    yield StreamEvent::<serde_json::Value>::Status(OperationStatus {
                        status,
                        attempt: std::num::NonZeroU32::MIN,
                        progress: crate::operation::Progress {
                            stage: crate::operation::Stage::Completed,
                            completed: usize::from(result.is_ok()),
                            total: 1,
                            course: None
                        },
                    })
                    .into_sse();
                    yield match result {
                        Ok(data) => StreamEvent::Result(Data { data }).into_sse(),
                        Err(error) => StreamEvent::<serde_json::Value>::Error(OperationErrorBody {
                            error
                        })
                        .into_sse(),
                    };
                    break;
                }
            }
            if updates.changed().await.is_err() {
                break;
            }
        }
    };
    axum::response::Sse::new(stream)
        .keep_alive(axum::response::sse::KeepAlive::default())
        .into_response()
}

#[utoipa::path(
    post,
    path = "/materials/{materialId}/resources/{resourceId}/prepare",
    operation_id = "prepareResource",
    params(
        ("materialId" = crate::model::MaterialId, Path),
        ("resourceId" = crate::model::ResourceId, Path)
    ),
    summary = "Materialize a saved resource for local clients",
    description = "Verifies and materializes saved content and returns its local filesystem path. Does not download missing content.",
    responses(
        (status = 200, body = Data<ResourcePath>),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 500, body = ErrorBody)
    )
)]
async fn prepare(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(ResourceIdentifiers {
        material_id: material,
        resource_id: resource,
    }): axum::extract::Path<ResourceIdentifiers>,
) -> Result<axum::Json<Data<ResourcePath>>, Error> {
    let opened = state
        .operations
        .open_saved_file(crate::operation::SavedFileLookup::Lms {
            material: &material,
            resource: &resource,
        })
        .await?;
    let path = state.operations.files.materialize(opened).await?;
    Ok(axum::Json(Data {
        data: ResourcePath { path },
    }))
}

#[utoipa::path(
    get,
    path = "/materials/{materialId}/resources/{resourceId}/file",
    operation_id = "getSavedFile",
    params(
        ("materialId" = crate::model::MaterialId, Path),
        ("resourceId" = crate::model::ResourceId, Path),
        ("Range" = Option<String>, Header, description = "Byte range to retrieve."),
        (
            "If-Range" = Option<String>,
            Header,
            description = "Apply Range only if this value matches the saved file's strong ETag. A date value causes Range to be ignored."
        ),
        (
            "If-None-Match" = Option<String>,
            Header,
            description = "Return 304 if the saved file's ETag matches."
        ),
        ("If-Match" = Option<String>, Header)
    ),
    summary = "Serve a saved file",
    description = "Serves verified saved content without downloading missing files. The ETag identifies both the content and the filename. Ignores If-Modified-Since and If-Unmodified-Since.",
    responses(
        (status = 200, body = inline(Binary), content_type = "application/octet-stream"),
        (status = 206, body = inline(Binary), content_type = "application/octet-stream"),
        (status = 304),
        (status = 412, description = "A request precondition failed."),
        (status = 416),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 500, body = ErrorBody)
    )
)]
async fn file(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(ResourceIdentifiers {
        material_id: material,
        resource_id: resource,
    }): axum::extract::Path<ResourceIdentifiers>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, Error> {
    let opened = state
        .operations
        .open_saved_file(crate::operation::SavedFileLookup::Lms {
            material: &material,
            resource: &resource,
        })
        .await?;
    saved_file::serve(&state.operations.files, opened, request).await
}

#[utoipa::path(
    head,
    path = "/materials/{materialId}/resources/{resourceId}/file",
    operation_id = "headSavedFile",
    params(
        ("materialId" = crate::model::MaterialId, Path),
        ("resourceId" = crate::model::ResourceId, Path),
        (
            "If-None-Match" = Option<String>,
            Header,
            description = "Return 304 if the saved file's ETag matches."
        ),
        ("If-Match" = Option<String>, Header)
    ),
    summary = "Read saved file headers",
    description = "Returns headers for the complete saved file without a response body. Ignores Range, If-Range, If-Modified-Since, and If-Unmodified-Since.",
    responses(
        (status = 200),
        (status = 304),
        (status = 412, description = "A request precondition failed."),
        (status = 400),
        (status = 403),
        (status = 404),
        (status = 500)
    )
)]
async fn head_file(
    state: axum::extract::State<State>,
    path: axum::extract::Path<ResourceIdentifiers>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, Error> {
    file(state, path, request).await
}

#[utoipa::path(
    get,
    path = "/google-drive/folders/list",
    operation_id = "listGoogleDriveFolder",
    params(GoogleDriveFolderInput),
    summary = "List the observed direct children of a Google Drive folder",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            body = [StreamEvent<crate::model::GoogleDriveFolderContents>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody)
    )
)]
async fn google_drive_list_folder(
    axum::extract::State(state): axum::extract::State<State>,
    input: Result<
        axum::extract::Query<GoogleDriveFolderInput>,
        axum::extract::rejection::QueryRejection,
    >,
) -> Result<axum::response::Response, Error> {
    let axum::extract::Query(input) =
        input.map_err(|error| Error::InvalidInput(error.body_text()))?;
    let Some(google_drive::link::Link::Folder(link)) = google_drive::link::Link::parse(&input.url)
    else {
        return Err(Error::InvalidInput(
            "The URL is not a supported Google Drive folder link".into(),
        ));
    };
    Ok(stream_operation(
        state.operations,
        crate::operation::Request::ListGoogleDriveFolder {
            link,
            policy: input.sync,
        },
    )
    .await)
}

#[utoipa::path(
    post,
    path = "/google-drive/files/download",
    operation_id = "downloadGoogleDriveFile",
    request_body = GoogleDriveDownloadInput,
    summary = "Acquire and save a Google Drive file",
    description = STREAM_DESCRIPTION,
    responses(
        (
            status = 200,
            description = DOWNLOAD_STREAM_RESPONSE_DESCRIPTION,
            body = [StreamEvent<crate::model::GoogleDriveDownload>],
            content_type = "text/event-stream"
        ),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 413, body = ErrorBody)
    )
)]
async fn google_drive_download(
    axum::extract::State(state): axum::extract::State<State>,
    input: Result<axum::Json<GoogleDriveDownloadInput>, axum::extract::rejection::JsonRejection>,
) -> Result<axum::response::Response, Error> {
    let axum::Json(input) = input?;
    let Some(google_drive::link::Link::File(link)) = google_drive::link::Link::parse(&input.url)
    else {
        return Err(Error::InvalidInput(
            "The URL is not a supported Google Drive file link".into(),
        ));
    };
    Ok(stream_operation(
        state.operations,
        crate::operation::Request::DownloadGoogleDrive { link },
    )
    .await)
}

#[utoipa::path(
    post,
    path = "/google-drive/files/{fileId}/prepare",
    operation_id = "prepareGoogleDriveFile",
    params(("fileId" = crate::model::GoogleDriveId, Path)),
    summary = "Materialize a saved Google Drive file for local clients",
    description = "Verifies and materializes a saved Google Drive file and returns its local filesystem path. Does not download missing content.",
    responses(
        (status = 200, body = Data<ResourcePath>),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 500, body = ErrorBody)
    )
)]
async fn google_drive_prepare(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(file): axum::extract::Path<crate::model::GoogleDriveId>,
) -> Result<axum::Json<Data<ResourcePath>>, Error> {
    let opened = state
        .operations
        .open_saved_file(crate::operation::SavedFileLookup::GoogleDrive(&file))
        .await?;
    let path = state.operations.files.materialize(opened).await?;
    Ok(axum::Json(Data {
        data: ResourcePath { path },
    }))
}

#[utoipa::path(
    get,
    path = "/google-drive/files/{fileId}/file",
    operation_id = "getGoogleDriveSavedFile",
    params(
        ("fileId" = crate::model::GoogleDriveId, Path),
        ("Range" = Option<String>, Header),
        (
            "If-Range" = Option<String>,
            Header,
            description = "Apply Range only if this value matches the saved file's strong ETag. A date value causes Range to be ignored."
        ),
        ("If-None-Match" = Option<String>, Header),
        ("If-Match" = Option<String>, Header)
    ),
    summary = "Serve a saved Google Drive file",
    description = "Serves verified Google Drive content without downloading missing files. The ETag identifies both the content and the filename. Ignores If-Modified-Since and If-Unmodified-Since.",
    responses(
        (status = 200, body = inline(Binary), content_type = "application/octet-stream"),
        (status = 206, body = inline(Binary), content_type = "application/octet-stream"),
        (status = 304),
        (status = 412, description = "A request precondition failed."),
        (status = 416),
        (status = 400, body = ErrorBody),
        (status = 403, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 500, body = ErrorBody)
    )
)]
async fn google_drive_file(
    axum::extract::State(state): axum::extract::State<State>,
    axum::extract::Path(file): axum::extract::Path<crate::model::GoogleDriveId>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, Error> {
    let opened = state
        .operations
        .open_saved_file(crate::operation::SavedFileLookup::GoogleDrive(&file))
        .await?;
    saved_file::serve(&state.operations.files, opened, request).await
}

#[utoipa::path(
    head,
    path = "/google-drive/files/{fileId}/file",
    operation_id = "headGoogleDriveSavedFile",
    params(
        ("fileId" = crate::model::GoogleDriveId, Path),
        ("If-None-Match" = Option<String>, Header),
        ("If-Match" = Option<String>, Header)
    ),
    summary = "Read saved Google Drive file headers",
    description = "Returns headers for the complete saved Google Drive file without a response body. Ignores Range, If-Range, If-Modified-Since, and If-Unmodified-Since.",
    responses(
        (status = 200),
        (status = 304),
        (status = 412, description = "A request precondition failed."),
        (status = 400),
        (status = 403),
        (status = 404),
        (status = 500)
    )
)]
async fn google_drive_head_file(
    state: axum::extract::State<State>,
    path: axum::extract::Path<crate::model::GoogleDriveId>,
    request: axum::extract::Request,
) -> Result<axum::response::Response, Error> {
    google_drive_file(state, path, request).await
}

#[cfg(test)]
mod tests {
    use axum::response::IntoResponse as _;
    use tower::ServiceExt as _;

    #[test]
    fn invalid_input_and_invalid_archive_data_have_different_statuses() {
        let input = super::Error::from(crate::model::InvalidValue { field: "course ID" });
        let archive = super::Error::from(crate::archive::Error::from(crate::model::InvalidValue {
            field: "course ID",
        }));
        assert_eq!(
            super::error::Details::from(&input).reason,
            super::error::Reason::InvalidInput
        );
        assert_eq!(
            super::error::Details::from(&archive).reason,
            super::error::Reason::Archive
        );
        assert_eq!(
            input.into_response().status(),
            axum::http::StatusCode::BAD_REQUEST
        );
        assert_eq!(
            archive.into_response().status(),
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        );
    }

    async fn response(
        router: &axum::Router,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> axum::response::Response {
        let mut request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("Host", "127.0.0.1:8787");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        router
            .clone()
            .oneshot(
                request
                    .body(axum::body::Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
            .unwrap()
    }

    async fn bytes(response: axum::response::Response) -> Vec<u8> {
        axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap()
            .to_vec()
    }

    fn validator(schema: serde_json::Value) -> jsonschema::Validator {
        let document = serde_json::to_value(super::openapi()).unwrap();
        jsonschema::validator_for(
            &serde_json::json!({ "allOf": [schema], "components": document["components"] }),
        )
        .unwrap()
    }

    fn validate_response(
        method: &str,
        uri: &str,
        status: u16,
        media: &str,
        value: &serde_json::Value,
    ) {
        let document = serde_json::to_value(super::openapi()).unwrap();
        let path = uri.split('?').next().unwrap();
        let operation = document["paths"]
            .as_object()
            .unwrap()
            .iter()
            .find_map(|(pattern, item)| {
                let expected: Vec<_> = pattern.split('/').collect();
                let actual: Vec<_> = path.split('/').collect();
                (expected.len() == actual.len()
                    && expected
                        .iter()
                        .zip(actual)
                        .all(|(expected, actual)| expected.starts_with('{') || *expected == actual))
                .then_some(&item[method.to_ascii_lowercase()])
            })
            .unwrap();
        let schema = operation["responses"][status.to_string()]["content"][media]["schema"].clone();
        assert!(
            !schema.is_null(),
            "{method} {uri}: undocumented {status} {media}"
        );
        let validator = validator(schema);
        let errors: Vec<_> = validator
            .iter_errors(value)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{method} {uri}: {errors:?}\n{value}");
    }

    async fn stream(
        router: &axum::Router,
        method: &str,
        uri: &str,
        body: &str,
    ) -> Vec<(String, serde_json::Value)> {
        let response = response(
            router,
            method,
            uri,
            &[("Content-Type", "application/json")],
            body,
        )
        .await;
        assert_eq!(response.status(), 200, "{uri}");
        assert!(
            response.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/event-stream")
        );
        let text = String::from_utf8(bytes(response).await).unwrap();
        let mut events = Vec::new();
        for frame in text.split("\n\n") {
            let mut name = None;
            let mut data = None;
            for line in frame.lines() {
                if let Some(value) = line.strip_prefix("event:") {
                    name = Some(value.trim().to_owned());
                }
                if let Some(value) = line.strip_prefix("data:") {
                    data = Some(serde_json::from_str::<serde_json::Value>(value.trim()).unwrap());
                }
            }
            if let Some((name, data)) = name.zip(data) {
                events.push((name, data));
            }
        }
        let [updates @ .., (status, state), (outcome, _)] = events.as_slice() else {
            panic!("missing terminal events: {text}");
        };
        for (index, (name, data)) in updates.iter().enumerate() {
            if index == 0 && name == "preview" {
                continue;
            }
            assert_eq!(name, "status", "{text}");
            assert_eq!(data["status"], "running", "{text}");
        }
        assert_eq!(status, "status", "{text}");
        assert!(
            matches!(
                (state["status"].as_str(), outcome.as_str()),
                (Some("succeeded"), "result") | (Some("blocked" | "cancelled" | "failed"), "error")
            ),
            "{text}"
        );
        let frames: Vec<_> = events
            .iter()
            .map(|(event, data)| serde_json::json!({ "event": event, "data": data }))
            .collect();
        validate_response(
            method,
            uri,
            200,
            "text/event-stream",
            &serde_json::json!(frames),
        );
        events
    }

    #[tokio::test]
    async fn credential_state_rpc_failures_use_documented_dependency_responses() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        struct Case {
            code: tonic::Code,
            status: u16,
            reason: &'static str,
        }
        for case in [
            Case {
                code: tonic::Code::Cancelled,
                status: 502,
                reason: "dependency-failed",
            },
            Case {
                code: tonic::Code::Internal,
                status: 502,
                reason: "dependency-failed",
            },
            Case {
                code: tonic::Code::Unauthenticated,
                status: 502,
                reason: "dependency-failed",
            },
            Case {
                code: tonic::Code::FailedPrecondition,
                status: 502,
                reason: "dependency-failed",
            },
            Case {
                code: tonic::Code::Unavailable,
                status: 503,
                reason: "dependency-unavailable",
            },
            Case {
                code: tonic::Code::DeadlineExceeded,
                status: 504,
                reason: "dependency-timeout",
            },
        ] {
            *fixture.service.registration_error.lock().unwrap() =
                Some(tonic::Status::new(case.code, "private diagnostics"));
            let result = response(&router, "GET", "/auth/webauthn", &[], "").await;
            assert_eq!(result.status().as_u16(), case.status, "{:?}", case.code);
            let body: serde_json::Value = serde_json::from_slice(&bytes(result).await).unwrap();
            assert_eq!(body["error"]["reason"], case.reason);
            assert!(!body.to_string().contains("private"));
            validate_response(
                "GET",
                "/auth/webauthn",
                case.status,
                "application/json",
                &body,
            );
        }
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn authentication_cancellation_is_not_a_failure_or_an_authentication_requirement() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        *fixture.service.authentication_error.lock().unwrap() =
            Some(tonic::Status::cancelled("private window details"));
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        for path in ["/auth/login", "/auth/google/login", "/auth/webauthn"] {
            let events = stream(&router, "POST", path, r#"{"interactive":true}"#).await;
            assert_eq!(
                events[events.len() - 2].1["status"],
                "cancelled",
                "{events:?}"
            );
            assert_eq!(
                events.last().unwrap().1["error"],
                serde_json::json!({
                    "reason": "cancelled",
                    "message": "The browser operation was cancelled",
                }),
            );
        }
        for provider in [
            crate::user_browser::Provider::KogakuinSso,
            crate::user_browser::Provider::Google,
        ] {
            assert!(matches!(
                operations.cached_authentication(provider).await,
                crate::model::Authentication::Unknown
            ));
        }
        // Cancellation must release active work so the same request can succeed.
        *fixture.service.authentication_error.lock().unwrap() = None;
        let events = stream(
            &router,
            "POST",
            "/auth/google/login",
            r#"{"interactive":true}"#,
        )
        .await;
        assert_eq!(events.last().unwrap().0, "result");
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn authentication_requirements_and_conflicts_are_streamed_operation_outcomes() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        struct Case {
            reason: crate::user_browser::protocol::FailureReason,
            state: &'static str,
            public_reason: &'static str,
            message: &'static str,
        }
        for case in [
            Case {
                reason: crate::user_browser::protocol::FailureReason::AuthenticationRequired,
                state: "blocked",
                public_reason: "authentication-required",
                message: "Authentication is required",
            },
            Case {
                reason: crate::user_browser::protocol::FailureReason::Conflict,
                state: "failed",
                public_reason: "conflict",
                message: "Credential already registered",
            },
        ] {
            let failure = crate::user_browser::protocol::Failure {
                reason: case.reason.into(),
                message: case.message.into(),
            };
            let status = crate::rpc::Status {
                code: tonic::Code::FailedPrecondition as i32,
                message: failure.message.clone(),
                details: vec![prost_types::Any {
                    type_url: "type.googleapis.com/kupotato.userbrowser.v1.Failure".into(),
                    value: prost::Message::encode_to_vec(&failure),
                }],
            };
            *fixture.service.authentication_error.lock().unwrap() =
                Some(tonic::Status::with_details(
                    tonic::Code::FailedPrecondition,
                    &failure.message,
                    prost::Message::encode_to_vec(&status).into(),
                ));
            for path in ["/auth/login", "/auth/google/login", "/auth/webauthn"] {
                let events = stream(&router, "POST", path, "{}").await;
                assert_eq!(events[events.len() - 2].1["status"], case.state, "{path}");
                assert_eq!(events.last().unwrap().0, "error");
                assert_eq!(
                    events.last().unwrap().1["error"]["reason"],
                    case.public_reason
                );
            }
        }
        operations.shutdown().await;
    }

    #[test]
    fn operation_error_example_satisfies_its_schema() {
        let document = serde_json::to_value(super::openapi()).unwrap();
        let example = &document["components"]["schemas"]["OperationErrorBody"]["example"];
        assert_eq!(example["error"]["reason"], "cancelled");
        assert_eq!(
            example["error"]["message"],
            "The browser operation was cancelled"
        );
        let schema =
            validator(serde_json::json!({ "$ref": "#/components/schemas/OperationErrorBody" }));
        assert!(schema.is_valid(example));
    }

    #[test]
    fn http_and_operation_error_schemas_have_separate_reason_sets() {
        let http = validator(serde_json::json!({ "$ref": "#/components/schemas/ErrorBody" }));
        let operation =
            validator(serde_json::json!({ "$ref": "#/components/schemas/OperationErrorBody" }));
        for reason in [
            "cancelled",
            "authentication-required",
            "conflict",
            "course-not-found",
        ] {
            let body = serde_json::json!({ "error": { "reason": reason, "message": "Outcome" } });
            assert!(!http.is_valid(&body), "{reason}");
            assert!(operation.is_valid(&body), "{reason}");
        }
        for reason in [
            "invalid-input",
            "payload-too-large",
            "not-found",
            "dependency-failed",
            "dependency-unavailable",
            "dependency-timeout",
        ] {
            let body =
                serde_json::json!({ "error": { "reason": reason, "message": "Request failure" } });
            assert!(http.is_valid(&body), "{reason}");
            assert!(!operation.is_valid(&body), "{reason}");
        }
        let document = serde_json::to_value(super::openapi()).unwrap();
        for item in document["paths"].as_object().unwrap().values() {
            for operation in item.as_object().unwrap().values() {
                assert!(operation["responses"].get("409").is_none());
            }
        }
    }

    #[tokio::test]
    async fn generated_schemas_describe_every_feature_response() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        for (method, path, body) in [
            ("GET", "/courses?sync=true", ""),
            ("GET", "/courses/course1/materials?sync=true", ""),
            ("GET", "/materials/MAT1?sync=true", ""),
            ("GET", "/assignments?sync=false", ""),
            ("GET", "/assignments?sync=true&courseId=course1", ""),
            ("POST", "/materials/MAT1/resources/SRS1/download", ""),
            ("POST", "/auth/login", "{}"),
            ("POST", "/auth/check", ""),
            ("POST", "/auth/google/login", "{}"),
            ("POST", "/auth/google/check", ""),
            ("POST", "/auth/webauthn", "{}"),
            ("DELETE", "/auth/webauthn", ""),
        ] {
            let events = stream(&router, method, path, body).await;
            assert_eq!(events.last().unwrap().0, "result", "{path}: {events:?}");
        }
        for path in ["/healthz", "/auth", "/auth/google", "/auth/webauthn"] {
            let result = response(&router, "GET", path, &[], "").await;
            let status = result.status().as_u16();
            let body: serde_json::Value = serde_json::from_slice(&bytes(result).await).unwrap();
            validate_response("GET", path, status, "application/json", &body);
        }
        let path = "/materials/MAT1/resources/SRS1/prepare";
        let prepared = response(&router, "POST", path, &[], "").await;
        assert_eq!(prepared.status(), 200);
        let prepared: serde_json::Value = serde_json::from_slice(&bytes(prepared).await).unwrap();
        validate_response("POST", path, 200, "application/json", &prepared);
        assert_eq!(
            std::fs::read(prepared["data"]["path"].as_str().unwrap()).unwrap(),
            b"hello"
        );
        let document = response(&router, "GET", "/openapi.json", &[], "").await;
        assert_eq!(document.status(), 200);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bytes(document).await).unwrap(),
            serde_json::to_value(super::openapi()).unwrap()
        );
        operations.shutdown().await;
    }

    #[test]
    fn generated_schemas_reject_invalid_states_and_operation_ids_are_unique() {
        let document = serde_json::to_value(super::openapi()).unwrap();
        fn check_references(value: &serde_json::Value, document: &serde_json::Value) {
            match value {
                serde_json::Value::Object(object) => {
                    if let Some(reference) = object.get("$ref").and_then(serde_json::Value::as_str)
                    {
                        assert!(
                            document
                                .pointer(reference.strip_prefix('#').unwrap())
                                .is_some(),
                            "{reference}"
                        );
                    }
                    for value in object.values() {
                        check_references(value, document);
                    }
                }
                serde_json::Value::Array(array) => {
                    for value in array {
                        check_references(value, document);
                    }
                }
                _ => (),
            }
        }
        check_references(&document, &document);
        let mut ids = std::collections::HashSet::new();
        for item in document["paths"].as_object().unwrap().values() {
            for operation in item.as_object().unwrap().values() {
                assert!(ids.insert(operation["operationId"].as_str().unwrap()));
                assert!(
                    operation["summary"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty())
                );
                assert!(
                    operation["description"]
                        .as_str()
                        .is_some_and(|value| !value.is_empty())
                );
                if !operation["responses"]["200"]["content"]["text/event-stream"].is_null() {
                    assert_eq!(operation["description"], super::STREAM_DESCRIPTION);
                }
            }
        }
        assert_eq!(ids.len(), 24);
        assert!(
            document["components"]["schemas"]["AuthenticationInput"]["description"]
                .as_str()
                .unwrap()
                .contains("interactive")
        );
        assert!(
            document["paths"]["/courses"]["get"]["parameters"][0]["schema"]["description"]
                .as_str()
                .unwrap()
                .contains("auto")
        );
        let file = &document["paths"]["/materials/{materialId}/resources/{resourceId}/file"]["get"];
        for status in ["200", "206"] {
            let schema =
                &file["responses"][status]["content"]["application/octet-stream"]["schema"];
            assert_eq!(schema["type"], "string");
            assert_eq!(schema["format"], "binary");
        }
        let validator = validator(serde_json::json!({ "$ref": "#/components/schemas/Material" }));
        let mut material = serde_json::json!({
            "lmsMaterialId": "REP1",
            "name": "Report",
            "type": "report",
            "status": "unsubmitted",
            "publicationDeadlineKind": "unlisted",
            "materialLinkAvailable": true
        });
        assert!(validator.is_valid(&material));
        material["status"] = serde_json::json!("viewed");
        assert!(!validator.is_valid(&material));
        material["status"] = serde_json::json!("unsubmitted");
        material["publicationDeadlineKind"] = serde_json::json!("at");
        assert!(!validator.is_valid(&material));
        assert!(
            !document["components"]["schemas"]["Deadline"]
                .to_string()
                .contains("\"publicationDeadline\"")
        );
    }

    #[test]
    fn head_response_schemas_never_declare_response_bodies() {
        let document = serde_json::to_value(super::openapi()).unwrap();
        for path in [
            "/materials/{materialId}/resources/{resourceId}/file",
            "/google-drive/files/{fileId}/file",
        ] {
            let responses = document["paths"][path]["head"]["responses"]
                .as_object()
                .unwrap();
            for (status, response) in responses {
                assert!(response.get("content").is_none(), "HEAD {path}: {status}");
            }
            let get_responses = document["paths"][path]["get"]["responses"]
                .as_object()
                .unwrap();
            assert_eq!(
                responses.keys().collect::<Vec<_>>(),
                get_responses
                    .keys()
                    .filter(|status| !matches!(status.as_str(), "206" | "416"))
                    .collect::<Vec<_>>()
            );
            assert!(get_responses.contains_key("206"));
            assert!(get_responses.contains_key("416"));
            assert!(responses.contains_key("412"));
            for method in ["get", "head"] {
                let parameters = document["paths"][path][method]["parameters"]
                    .as_array()
                    .unwrap();
                for name in ["Range", "If-Range"] {
                    assert_eq!(
                        parameters.iter().any(|parameter| parameter["name"] == name),
                        method == "get"
                    );
                }
                for name in ["If-Match", "If-None-Match"] {
                    assert!(
                        parameters
                            .iter()
                            .any(|parameter| parameter["in"] == "header"
                                && parameter["name"] == name),
                        "{method} {path}: {name}"
                    );
                }
                for name in ["If-Modified-Since", "If-Unmodified-Since"] {
                    assert!(
                        !parameters.iter().any(|parameter| parameter["name"] == name),
                        "{method} {path}: {name}"
                    );
                }
            }
            for status in ["400", "403", "404", "500"] {
                assert!(responses.contains_key(status));
                assert_eq!(
                    document["paths"][path]["get"]["responses"][status]["content"]["application/json"]
                        ["schema"]["$ref"],
                    "#/components/schemas/ErrorBody"
                );
            }
        }
    }

    #[test]
    fn google_drive_schema_examples_pass_schema_and_input_validation() {
        let document = serde_json::to_value(super::openapi()).unwrap();
        let schemas = &document["components"]["schemas"];
        let _: super::GoogleDriveDownloadInput =
            serde_json::from_value(schemas["GoogleDriveDownloadInput"]["example"].clone()).unwrap();
        let _: crate::model::GoogleDrive =
            serde_json::from_value(schemas["GoogleDrive"]["example"].clone()).unwrap();
        let folder_listing = &document["paths"]["/google-drive/folders/list"];
        assert!(folder_listing.get("post").is_none());
        let get = &folder_listing["get"];
        assert!(get.get("requestBody").is_none());
        let parameters = get["parameters"].as_array().unwrap();
        assert_eq!(parameters.len(), 2);
        for parameter in parameters {
            assert_eq!(parameter["in"], "query");
            match parameter["name"].as_str().unwrap() {
                "url" => {
                    assert_eq!(parameter["required"], true);
                    let _: String = serde_json::from_value(parameter["example"].clone()).unwrap();
                }
                "sync" => assert_eq!(parameter["required"], false),
                name => panic!("unexpected query parameter: {name}"),
            }
        }
        for name in [
            "GoogleDriveDownloadInput",
            "GoogleDrive",
            "GoogleDriveFolderContents",
            "GoogleDriveFolderEntry",
        ] {
            let validator =
                validator(serde_json::json!({ "$ref": format!("#/components/schemas/{name}") }));
            assert!(validator.is_valid(&schemas[name]["example"]), "{name}");
        }
    }

    #[tokio::test]
    async fn security_blocks_dns_rebinding_and_cross_origin_requests() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations, "127.0.0.1:8787".parse().unwrap());
        for (host, origin, site, status) in [
            ("127.0.0.1:8787", "", "", 200),
            ("localhost:8787", "", "", 200),
            ("evil.example:8787", "", "", 403),
            ("127.0.0.1:80", "", "", 403),
            ("127.0.0.1:8787", "https://evil.example", "", 403),
            ("127.0.0.1:8787", "null", "", 403),
            ("127.0.0.1:8787", "", "cross-site", 403),
            (
                "127.0.0.1:8787",
                "http://127.0.0.1:8787",
                "same-origin",
                200,
            ),
            (
                "127.0.0.1:8787",
                "http://wails.localhost",
                "cross-site",
                200,
            ),
        ] {
            let request = axum::http::Request::builder()
                .uri("/healthz")
                .header("Host", host)
                .header("Origin", origin)
                .header("Sec-Fetch-Site", site)
                .body(axum::body::Body::empty())
                .unwrap();
            let response = router.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), status, "{host} {origin} {site}");
            assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        }
        let response = response(
            &router,
            "OPTIONS",
            "/auth/login",
            &[
                ("Origin", "http://wails.localhost"),
                ("Access-Control-Request-Method", "POST"),
                (
                    "Access-Control-Request-Headers",
                    "content-type, range, if-range, if-match, if-none-match",
                ),
            ],
            "",
        )
        .await;
        assert_eq!(response.status(), 204);
        assert_eq!(
            response.headers()["access-control-allow-origin"],
            "http://wails.localhost"
        );
        let allowed = response.headers()["access-control-allow-headers"]
            .to_str()
            .unwrap();
        assert_eq!(
            allowed,
            "Content-Type, Range, If-Range, If-Match, If-None-Match"
        );
    }

    #[test]
    fn assignment_queries_preserve_defaults_and_enforce_selector_limits() {
        for raw in [None, Some(""), Some("other=ignored")] {
            assert!(matches!(
                super::parse_assignment_query(raw).unwrap(),
                crate::operation::Request::Assignments {
                    courses,
                    policy: crate::model::SyncPolicy::Auto
                } if courses.is_empty()
            ));
        }
        for expected in [
            crate::model::SyncPolicy::Auto,
            crate::model::SyncPolicy::Always,
            crate::model::SyncPolicy::Never,
        ] {
            let policy = match expected {
                crate::model::SyncPolicy::Auto => "auto",
                crate::model::SyncPolicy::Always => "true",
                crate::model::SyncPolicy::Never => "false",
            };
            let query = format!("sync={policy}&courseId=first&courseId=second");
            let crate::operation::Request::Assignments {
                courses,
                policy: actual,
            } = super::parse_assignment_query(Some(&query)).unwrap()
            else {
                panic!("Expected an assignment request")
            };
            assert_eq!(actual, expected);
            assert_eq!(
                courses.iter().map(AsRef::as_ref).collect::<Vec<&str>>(),
                ["first", "second"]
            );
            let repeated = format!("sync={policy}&sync={policy}");
            assert!(super::parse_assignment_query(Some(&repeated)).is_err());
        }
        let query = std::iter::repeat_n("courseId=course", 500)
            .collect::<Vec<_>>()
            .join("&");
        assert!(super::parse_assignment_query(Some(&query)).is_ok());
        assert!(super::parse_assignment_query(Some(&format!("{query}&courseId=extra"))).is_err());
    }

    #[tokio::test]
    async fn selectors_and_request_bodies_fail_before_starting_work() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        for path in [
            "/courses?sync=",
            "/courses?sync=invalid",
            "/courses?sync=true&sync=false",
            "/assignments?sync=invalid",
            "/assignments?sync=",
        ] {
            assert_eq!(
                response(&router, "GET", path, &[], "").await.status(),
                400,
                "{path}"
            );
        }
        for body in ["", "{", "{\"interactive\":\"yes\"}", "{\"other\":true}"] {
            assert_eq!(
                response(
                    &router,
                    "POST",
                    "/auth/login",
                    &[("Content-Type", "application/json")],
                    body
                )
                .await
                .status(),
                400
            );
        }
        for path in [
            "/auth/login",
            "/auth/google/login",
            "/auth/webauthn",
            "/google-drive/files/download",
        ] {
            let result = response(
                &router,
                "POST",
                path,
                &[("Content-Type", "application/json")],
                &" ".repeat(65537),
            )
            .await;
            assert_eq!(result.status(), 413, "{path}");
            let body: serde_json::Value = serde_json::from_slice(&bytes(result).await).unwrap();
            assert_eq!(body["error"]["reason"], "payload-too-large");
            validate_response("POST", path, 413, "application/json", &body);
        }
        let events = stream(&router, "GET", "/courses?sync=false", "").await;
        assert_eq!(
            events.last().unwrap().1["error"]["reason"],
            "archive-data-missing"
        );
        assert_eq!(
            fixture
                .service
                .courses_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn disconnecting_only_detaches_observation_and_equivalent_work_is_shared() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let initial = response(&router, "GET", "/courses?sync=true", &[], "").await;
        assert_eq!(initial.status(), 200);
        drop(initial);
        let events = stream(&router, "GET", "/courses?sync=true", "").await;
        assert_eq!(events.last().unwrap().0, "result");
        assert_eq!(
            fixture
                .service
                .courses_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        let events = stream(&router, "GET", "/courses?sync=auto", "").await;
        assert_eq!(events.last().unwrap().0, "result");
        assert_eq!(
            fixture
                .service
                .courses_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn files_support_head_ranges_and_conditional_requests() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        stream(
            &router,
            "POST",
            "/materials/MAT1/resources/SRS1/download",
            "",
        )
        .await;
        let metadata = operations
            .archive
            .saved_file(&"MAT1".to_owned().into(), &"SRS1".to_owned().into())
            .await
            .unwrap();
        operations
            .archive
            .replace_google_drive_saved_file(&"drive_file".to_owned().into(), &metadata)
            .await
            .unwrap();
        let prepared = response(
            &router,
            "POST",
            "/google-drive/files/drive_file/prepare",
            &[],
            "",
        )
        .await;
        assert_eq!(prepared.status(), 200);
        let prepared: serde_json::Value = serde_json::from_slice(&bytes(prepared).await).unwrap();
        validate_response(
            "POST",
            "/google-drive/files/drive_file/prepare",
            200,
            "application/json",
            &prepared,
        );
        let prepared_path = prepared["data"]["path"].as_str().unwrap();
        assert_eq!(std::fs::read(prepared_path).unwrap(), b"hello");
        for path in [
            "/materials/MAT1/resources/SRS1/file",
            "/google-drive/files/drive_file/file",
        ] {
            let complete = response(&router, "GET", path, &[], "").await;
            assert_eq!(complete.status(), 200);
            let tag = complete.headers()["etag"].to_str().unwrap().to_owned();
            assert!(!complete.headers().contains_key("last-modified"));
            std::fs::write(prepared_path, b"jello").unwrap();
            assert_eq!(bytes(complete).await, b"hello");
            let head = response(&router, "HEAD", path, &[], "").await;
            assert_eq!(head.status(), 200);
            assert_eq!(head.headers()["content-length"], "5");
            assert!(bytes(head).await.is_empty());
            for method in ["GET", "HEAD"] {
                for header in [
                    ("If-Modified-Since", "Sat, 01 Jan 2050 00:00:00 GMT"),
                    ("If-Unmodified-Since", "Thu, 01 Jan 1970 00:00:00 GMT"),
                ] {
                    let result = response(&router, method, path, &[header], "").await;
                    assert_eq!(result.status(), 200, "{method} {path}: {header:?}");
                    assert!(!result.headers().contains_key("last-modified"));
                }
            }
            for range in ["bytes=1-3", "bytes=99-", "bytes=invalid"] {
                let head = response(
                    &router,
                    "HEAD",
                    path,
                    &[("Range", range), ("If-Range", &tag)],
                    "",
                )
                .await;
                assert_eq!(head.status(), 200, "{range}");
                assert_eq!(head.headers()["content-length"], "5");
                assert!(!head.headers().contains_key("content-range"));
                assert!(bytes(head).await.is_empty());
            }
            let not_modified = response(
                &router,
                "HEAD",
                path,
                &[("Range", "bytes=99-"), ("If-None-Match", &tag)],
                "",
            )
            .await;
            assert_eq!(not_modified.status(), 304);
            assert!(bytes(not_modified).await.is_empty());
            let partial = response(
                &router,
                "GET",
                path,
                &[("Range", "bytes=1-3"), ("Origin", "http://wails.localhost")],
                "",
            )
            .await;
            assert_eq!(partial.status(), 206);
            assert_eq!(partial.headers()["content-range"], "bytes 1-3/5");
            assert!(
                partial.headers()["access-control-expose-headers"]
                    .to_str()
                    .unwrap()
                    .split(", ")
                    .any(|header| header == "Content-Range")
            );
            assert_eq!(bytes(partial).await, b"ell");
            assert_eq!(
                response(&router, "GET", path, &[("Range", "bytes=99-")], "")
                    .await
                    .status(),
                416
            );
            assert_eq!(
                response(
                    &router,
                    "GET",
                    path,
                    &[("If-None-Match", &format!("W/{tag}"))],
                    ""
                )
                .await
                .status(),
                304
            );
            let fresh = response(
                &router,
                "GET",
                path,
                &[("Range", "bytes=1-3"), ("If-Range", "\"old\"")],
                "",
            )
            .await;
            assert_eq!(fresh.status(), 200);
            assert_eq!(bytes(fresh).await, b"hello");
        }
        assert_eq!(
            response(&router, "GET", "/google-drive/files/SRS1/file", &[], "")
                .await
                .status(),
            404
        );
        assert_eq!(
            response(
                &router,
                "GET",
                "/materials/MAT1/resources/SRS2/file",
                &[],
                ""
            )
            .await
            .status(),
            404
        );
        let materialized = fixture.temporary.path().join("ku-potato-opened-resources");
        std::fs::remove_dir_all(&materialized).unwrap();
        std::fs::write(&materialized, b"not a directory").unwrap();
        let paths = [
            "/materials/MAT1/resources/SRS1/file",
            "/google-drive/files/drive_file/file",
        ];
        let response_with_etag = response(&router, "HEAD", paths[0], &[], "").await;
        let tag = response_with_etag.headers()["etag"].to_str().unwrap();
        for path in paths {
            let head = response(&router, "HEAD", path, &[], "").await;
            assert_eq!(head.status(), 200);
            assert_eq!(head.headers()["content-length"], "5");
            assert!(bytes(head).await.is_empty());
            assert_eq!(
                response(&router, "GET", path, &[("If-None-Match", tag)], "")
                    .await
                    .status(),
                304
            );
        }

        let compressed = fixture
            .temporary
            .path()
            .join("resources")
            .join(format!("{}.zst", metadata.content_hash.as_ref()));
        std::fs::write(
            &compressed,
            zstd::stream::encode_all(&b"jello"[..], 3).unwrap(),
        )
        .unwrap();
        for (missing, status) in [(false, 500), (true, 404)] {
            if missing {
                std::fs::remove_file(&compressed).unwrap();
            }
            for path in paths {
                for method in ["GET", "HEAD"] {
                    for headers in [[("If-None-Match", tag)], [("If-Match", "\"old\"")]] {
                        let result = response(&router, method, path, &headers, "").await;
                        assert_eq!(result.status(), status, "{method} {path} {headers:?}");
                    }
                }
            }
        }
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn saved_file_etag_changes_when_only_the_filename_changes() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let drive_file = "drive_file".to_owned().into();
        let mut file = operations
            .files
            .save_fixture(crate::files::Source {
                temporary_file: tempfile::NamedTempFile::new().unwrap(),
                original_filename: "original.txt".into(),
            })
            .await
            .unwrap();
        operations
            .archive
            .replace_google_drive_saved_file(&drive_file, &file)
            .await
            .unwrap();
        let path = "/google-drive/files/drive_file/file";
        let original = response(&router, "GET", path, &[], "").await;
        assert_eq!(original.status(), 200);
        let old_tag = original.headers()["etag"].to_str().unwrap();

        file.original_filename = "renamed.txt".into();
        operations
            .archive
            .replace_google_drive_saved_file(&drive_file, &file)
            .await
            .unwrap();
        let renamed = response(&router, "GET", path, &[("If-None-Match", old_tag)], "").await;
        assert_eq!(renamed.status(), 200);
        assert_ne!(renamed.headers()["etag"], old_tag);
        assert!(
            renamed.headers()["content-disposition"]
                .to_str()
                .unwrap()
                .ends_with("renamed%2Etxt")
        );
        let new_tag = renamed.headers()["etag"].to_str().unwrap();
        assert_eq!(
            response(&router, "HEAD", path, &[("If-None-Match", new_tag)], "")
                .await
                .status(),
            304
        );
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn saved_file_validates_conditions_and_ranges() {
        use std::io::Write as _;

        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let path = "/google-drive/files/drive_file/file";
        let mut input = tempfile::NamedTempFile::new().unwrap();
        input.write_all(b"hello").unwrap();
        let metadata = operations
            .files
            .save_fixture(crate::files::Source {
                temporary_file: input,
                original_filename: "file.txt".into(),
            })
            .await
            .unwrap();
        operations
            .archive
            .replace_google_drive_saved_file(&"drive_file".to_owned().into(), &metadata)
            .await
            .unwrap();
        let complete = response(&router, "GET", path, &[], "").await;
        let tag = complete.headers()["etag"].to_str().unwrap();
        for (headers, status) in [
            (vec![("If-Match", tag)], 200),
            (vec![("If-Match", "\"old\""), ("If-None-Match", tag)], 412),
            (vec![("If-Match", &format!("W/{tag}"))], 412),
            (vec![("If-None-Match", "\"one,*,two\"")], 200),
            (
                vec![("If-None-Match", "\"one\""), ("If-None-Match", tag)],
                304,
            ),
            (vec![("If-None-Match", &format!("W/W/{tag}"))], 200),
            (vec![("If-None-Match", "*, \"one\"")], 200),
            (
                vec![
                    ("Range", "bytes=0-0"),
                    ("If-Range", "Sat, 01 Jan 2050 00:00:00 GMT"),
                ],
                200,
            ),
            (vec![("Range", "bytes=0-0"), ("If-Range", tag)], 206),
            (
                vec![
                    ("Range", "bytes=0-0"),
                    ("If-Range", tag),
                    ("If-Range", "\"old\""),
                ],
                200,
            ),
        ] {
            let result = response(&router, "GET", path, &headers, "").await;
            assert_eq!(result.status(), status, "{headers:?}");
            assert_eq!(result.headers()["etag"], tag);
            assert!(!result.headers().contains_key("last-modified"));
        }
        for (range, status, content_range, body) in [
            ("Bytes=01-02", 206, Some("bytes 1-2/5"), "el"),
            (
                "bytes=2-18446744073709551616",
                206,
                Some("bytes 2-4/5"),
                "llo",
            ),
            (
                "bytes=-18446744073709551616",
                206,
                Some("bytes 0-4/5"),
                "hello",
            ),
            ("bytes=-10", 206, Some("bytes 0-4/5"), "hello"),
            ("bytes=0-0,2-2", 200, None, "hello"),
            ("bytes=100-, 2-2", 200, None, "hello"),
            ("bytes=100-, 200-", 416, Some("bytes */5"), ""),
            ("bytes=18446744073709551616-", 416, Some("bytes */5"), ""),
            (
                "bytes=18446744073709551616-018446744073709551615,0-0",
                416,
                Some("bytes */5"),
                "",
            ),
            (
                "bytes=100000000000000000000-99999999999999999999,0-0",
                416,
                Some("bytes */5"),
                "",
            ),
            (
                "bytes=99999999999999999999-100000000000000000000,0-0",
                200,
                None,
                "hello",
            ),
            ("items=0-0", 200, None, "hello"),
        ] {
            let result = response(&router, "GET", path, &[("Range", range)], "").await;
            assert_eq!(result.status(), status, "{range}");
            assert_eq!(
                result
                    .headers()
                    .get("content-range")
                    .map(|value| value.to_str().unwrap()),
                content_range,
                "{range}"
            );
            assert_eq!(bytes(result).await, body.as_bytes(), "{range}");
        }
        let empty = operations
            .files
            .save_fixture(crate::files::Source {
                temporary_file: tempfile::NamedTempFile::new().unwrap(),
                original_filename: "empty.txt".into(),
            })
            .await
            .unwrap();
        operations
            .archive
            .replace_google_drive_saved_file(&"empty_file".to_owned().into(), &empty)
            .await
            .unwrap();
        for (range, status, content_range) in [
            ("bytes=-1", 200, None),
            ("bytes=0-0", 416, Some("bytes */0")),
            ("bytes=0-", 416, Some("bytes */0")),
            ("bytes=-0", 416, Some("bytes */0")),
        ] {
            let result = response(
                &router,
                "GET",
                "/google-drive/files/empty_file/file",
                &[("Range", range)],
                "",
            )
            .await;
            assert_eq!(result.status(), status, "{range}");
            assert_eq!(
                result
                    .headers()
                    .get("content-range")
                    .map(|value| value.to_str().unwrap()),
                content_range,
                "{range}"
            );
            assert!(bytes(result).await.is_empty());
        }
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn google_drive_folders_validate_inputs_and_respect_synchronization_policy() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        fixture
            .service
            .google_authentication_required
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let path = |url: &str, sync: Option<&str>| {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("url", url);
            if let Some(sync) = sync {
                query.append_pair("sync", sync);
            }
            format!("/google-drive/folders/list?{}", query.finish())
        };
        let url = "https://drive.google.com/drive/folders/root?resourcekey=secret%26part%3Dtwo%2Bthree&usp=sharing";
        let request_path = path(url, None);
        for request_path in [
            "/google-drive/folders/list".to_owned(),
            path("", None),
            path("https://example.com/drive/folders/root", None),
            path("https://drive.google.com/file/d/root/view", None),
            format!("{}&other=true", path(url, None)),
            path(url, Some("invalid")),
            format!("{}&sync=false", path(url, Some("true"))),
            format!("{}&url=other", path(url, None)),
        ] {
            assert_eq!(
                response(&router, "GET", &request_path, &[], "")
                    .await
                    .status(),
                400
            );
        }
        assert_eq!(
            response(&router, "POST", &request_path, &[], "")
                .await
                .status(),
            405
        );
        let events = stream(&router, "GET", &path(url, Some("false")), "").await;
        assert_eq!(events.last().unwrap().0, "error");
        assert_eq!(
            events.last().unwrap().1["error"]["reason"],
            "archive-data-missing"
        );
        operations
            .archive
            .update_google_drive_folder(
                &"root".to_owned().into(),
                google_drive::folder::Listing { entries: vec![] },
            )
            .await
            .unwrap();
        for sync in [Some("false"), Some("auto"), None] {
            let events = stream(&router, "GET", &path(url, sync), "").await;
            assert_eq!(events.last().unwrap().0, "result");
            assert_eq!(events.last().unwrap().1["data"]["folderId"], "root");
            assert_eq!(
                events.last().unwrap().1["data"]["entries"],
                serde_json::json!([])
            );
            assert_eq!(events.last().unwrap().1["data"]["completeness"], "unknown");
        }
        for request_path in [
            path(url, Some("true")),
            path("https://drive.google.com/drive/folders/missing", None),
        ] {
            let events = stream(&router, "GET", &request_path, "").await;
            assert_eq!(events.last().unwrap().0, "error");
            assert_eq!(
                events.last().unwrap().1["error"]["reason"],
                "authentication-required"
            );
        }
        assert!(
            operations
                .archive
                .google_drive_folder(&"root".to_owned().into())
                .await
                .unwrap()
                .entries
                .is_empty()
        );
        assert!(matches!(
            operations
                .archive
                .google_drive_folder(&"missing".to_owned().into())
                .await,
            Err(crate::archive::Error::Missing)
        ));
        assert!(matches!(
            operations
                .archive
                .material_detail(&"MAT1".to_owned().into())
                .await,
            Err(crate::archive::Error::Missing)
        ));
        operations.shutdown().await;
    }

    #[test]
    fn folder_entry_schema_disallows_saved_files_on_folders() {
        let schema = validator(serde_json::json!({
            "$ref": "#/components/schemas/GoogleDriveFolderEntry"
        }));
        let folder = serde_json::json!({
            "kind": "folder", "id": "child", "name": "Child",
            "url": "https://drive.google.com/drive/folders/child",
            "observedInLatestRetrieval": true
        });
        assert!(schema.is_valid(&folder));
        let mut invalid = folder;
        invalid["savedFile"] = serde_json::json!({
            "contentHash": "a".repeat(64), "originalFilename": "file.pdf", "originalSize": 1
        });
        assert!(!schema.is_valid(&invalid));
        let google_drive = validator(serde_json::json!({
            "$ref": "#/components/schemas/GoogleDrive"
        }));
        assert!(google_drive.is_valid(&serde_json::json!({ "kind": "folder", "id": "child" })));
        assert!(!google_drive.is_valid(&serde_json::json!({
            "kind": "folder", "id": "child", "savedFile": null
        })));
    }

    #[tokio::test]
    async fn google_drive_downloads_validate_urls_and_do_not_fetch_lms_data() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        fixture
            .service
            .google_authentication_required
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        for body in [
            "{}",
            "{\"url\":\"https://example.com/file\"}",
            "{\"url\":\"https://drive.google.com/drive/folders/folder\"}",
        ] {
            assert_eq!(
                response(
                    &router,
                    "POST",
                    "/google-drive/files/download",
                    &[("Content-Type", "application/json")],
                    body
                )
                .await
                .status(),
                400
            );
        }
        let events = stream(
            &router,
            "POST",
            "/google-drive/files/download",
            "{\"url\":\"https://drive.google.com/file/d/drive_file/view\"}",
        )
        .await;
        assert_eq!(events.last().unwrap().0, "error");
        assert_eq!(
            events.last().unwrap().1["error"]["reason"],
            "authentication-required"
        );
        assert!(matches!(
            operations
                .archive
                .material_detail(&"MAT1".to_owned().into())
                .await,
            Err(crate::archive::Error::Missing)
        ));
        assert!(matches!(
            operations
                .archive
                .google_drive_saved_file(&"drive_file".to_owned().into())
                .await,
            Err(crate::archive::Error::Missing)
        ));
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn opaque_lms_ids_survive_download_publication_and_archive_reads() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let material = "教材/?#%";
        let resource = "資料/2026";
        let mut snapshot = crate::rpc::tests::snapshot();
        snapshot.material_id.as_mut().unwrap().value = material.into();
        snapshot.course_materials.as_mut().unwrap().folders[0].materials[0]
            .id
            .as_mut()
            .unwrap()
            .value = material.into();
        let Some(crate::browser_worker::protocol::snapshot::Detail::ResourceList(list)) =
            &mut snapshot.detail
        else {
            panic!("expected resource list");
        };
        list.resources[0].id.as_mut().unwrap().value = resource.into();
        let source_url = "https://DRIVE.google.com:443/file/d/example/view?resourcekey=a%2fb";
        let mut external = list.resources[0].clone();
        external.id.as_mut().unwrap().value = "unrecognized/link-id".into();
        external.content = Some(
            crate::browser_worker::protocol::resource::Content::ExternalUrl(source_url.into()),
        );
        list.resources.push(external);
        *fixture.service.snapshot_override.lock().unwrap() = Some(snapshot);

        let material_path = "/materials/%E6%95%99%E6%9D%90%2F%3F%23%25";
        let resource_path = format!("{material_path}/resources/%E8%B3%87%E6%96%99%2F2026");
        let downloaded = stream(&router, "POST", &format!("{resource_path}/download"), "").await;
        let (event, body) = downloaded.last().unwrap();
        assert_eq!(event, "result", "{body}");
        let file_url = format!("{resource_path}/file");
        assert_eq!(body["data"]["downloadUrl"], file_url);
        let file = response(&router, "GET", &file_url, &[], "").await;
        assert_eq!(file.status(), 200);
        assert_eq!(bytes(file).await, b"hello");
        let metadata = serde_json::from_value(body["data"]["file"].clone()).unwrap();
        operations
            .archive
            .replace_google_drive_saved_file(&"example".to_owned().into(), &metadata)
            .await
            .unwrap();

        let detail = stream(&router, "GET", &format!("{material_path}?sync=false"), "").await;
        let (event, body) = detail.last().unwrap();
        assert_eq!(event, "result", "{body}");
        assert_eq!(body["data"]["material"]["lmsMaterialId"], material);
        let resources = &body["data"]["resources"];
        assert_eq!(resources[0]["lmsResourceId"], resource);
        assert_eq!(resources[1]["url"], source_url);
        assert_eq!(resources[1]["googleDrive"]["id"], "example");
        assert_eq!(
            resources[1]["googleDrive"]["savedFile"],
            serde_json::to_value(metadata).unwrap()
        );
        assert!(matches!(
            operations
                .cached_authentication(crate::user_browser::Provider::KogakuinSso)
                .await,
            crate::model::Authentication::Unknown
        ));
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn failed_transfers_keep_retrieved_metadata_without_publishing_file_references() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        fixture
            .service
            .truncated
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let events = stream(
            &router,
            "POST",
            "/materials/MAT1/resources/SRS1/download",
            "",
        )
        .await;
        assert_eq!(events.last().unwrap().0, "error");
        let detail = operations
            .archive
            .material_detail(&"MAT1".to_owned().into())
            .await
            .unwrap();
        assert_eq!(detail.resources.len(), 1);
        assert!(detail.resources[0].saved_file.is_none());
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn timeouts_terminate_observation_without_persisting_incomplete_work() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = std::sync::Arc::new(crate::operation::Coordinator::new(
            crate::archive::Store::open("sqlite::memory:")
                .await
                .unwrap(),
            crate::files::Store::new(
                fixture.temporary.path().join("resources"),
                fixture.temporary.path(),
            )
            .unwrap(),
            fixture.browser_worker.clone(),
            fixture.user_browser.clone(),
            crate::operation::Options {
                temporary_directory: fixture.temporary.path().to_path_buf(),
                job_timeout: std::time::Duration::from_millis(1),
                course_concurrency: std::num::NonZeroUsize::new(4).unwrap(),
            },
        ));
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let events = stream(&router, "GET", "/courses?sync=true", "").await;
        assert_eq!(events.last().unwrap().1["error"]["reason"], "timeout");
        assert!(matches!(
            operations.archive.courses().await,
            Err(crate::archive::Error::Missing)
        ));
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn auto_sync_distinguishes_unfetched_resources_from_an_empty_listing() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let mut wire = crate::rpc::tests::snapshot();
        wire.detail = Some(
            crate::browser_worker::protocol::snapshot::Detail::ResourceList(Default::default()),
        );
        *fixture.service.snapshot_override.lock().unwrap() = Some(wire);
        stream(&router, "GET", "/courses/course1/materials?sync=true", "").await;

        let saved = stream(&router, "GET", "/materials/MAT1?sync=false", "").await;
        let listing = &saved.last().unwrap().1;
        assert!(listing["data"]["material"].get("retrievedAt").is_none());
        let events = stream(&router, "GET", "/materials/MAT1?sync=auto", "").await;
        assert_eq!(events[0].0, "preview");
        assert_eq!(&events[0].1, listing);
        let result = &events.last().unwrap().1;
        assert!(result["data"]["material"]["retrievedAt"].is_string());
        assert_eq!(result["data"]["resources"], serde_json::json!([]));

        *fixture.service.snapshot_override.lock().unwrap() = None;
        let cached = stream(&router, "GET", "/materials/MAT1", "").await;
        assert_eq!(&cached.last().unwrap().1, result);
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn auto_sync_skips_archived_unlinked_and_unsupported_materials() {
        use crate::browser_worker::protocol;

        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let mut wire = crate::rpc::tests::snapshot();
        let materials = &mut wire.course_materials.as_mut().unwrap().folders[0].materials;
        let document = &materials[0];
        *materials = vec![
            protocol::Material {
                publication_deadline: Some(protocol::PublicationDeadline {
                    value: Some(protocol::publication_deadline::Value::Closed(())),
                }),
                ..document.clone()
            },
            protocol::Material {
                id: Some(protocol::MaterialId {
                    value: "MAT2".into(),
                }),
                material_link_available: false,
                ..document.clone()
            },
            protocol::Material {
                id: Some(protocol::MaterialId {
                    value: "MAT3".into(),
                }),
                kind: Some(protocol::material::Kind::Unknown(())),
                ..document.clone()
            },
        ];
        *fixture.service.snapshot_override.lock().unwrap() = Some(wire);
        stream(&router, "GET", "/courses/course1/materials?sync=true", "").await;
        *fixture.service.snapshot_override.lock().unwrap() = None;

        for id in ["MAT1", "MAT2", "MAT3"] {
            let events = stream(&router, "GET", &format!("/materials/{id}?sync=auto"), "").await;
            assert_eq!(events[0].1["status"], "succeeded", "{events:?}");
            assert_eq!(
                events.last().unwrap().1["data"]["material"]["lmsMaterialId"],
                id
            );
        }
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn material_details_synchronize_and_read_back_from_the_archive() {
        use crate::browser_worker::protocol;

        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let mut wire = crate::rpc::tests::snapshot();
        let materials = &mut wire.course_materials.as_mut().unwrap().folders[0].materials;
        let test_kind = protocol::material::Kind::Test(protocol::TestMaterial {
            status: protocol::TestStatus::NotStarted.into(),
        });
        let questionnaire_kind =
            protocol::material::Kind::Questionnaire(protocol::QuestionnaireMaterial {
                status: protocol::QuestionnaireStatus::Unanswered.into(),
            });
        let report_kind = protocol::material::Kind::Report(protocol::ReportMaterial {
            status: protocol::ReportMaterialStatus::Unsubmitted.into(),
        });
        *materials = [
            ("TST1", test_kind),
            ("QUE1", questionnaire_kind),
            ("REP1", report_kind),
        ]
        .into_iter()
        .map(|(id, kind)| protocol::Material {
            id: Some(protocol::MaterialId { value: id.into() }),
            name: id.into(),
            kind: Some(kind),
            ..materials[0].clone()
        })
        .collect();
        wire.material_id = None;
        wire.detail = None;
        *fixture.service.snapshot_override.lock().unwrap() = Some(wire.clone());
        let events = stream(&router, "GET", "/courses/course1/materials?sync=true", "").await;
        assert_eq!(events.last().unwrap().0, "result", "{events:?}");

        for (index, (id, field)) in [
            ("TST1", "testOverview"),
            ("QUE1", "questionnaire"),
            ("REP1", "report"),
        ]
        .into_iter()
        .enumerate()
        {
            let path = format!("/materials/{id}");
            let saved_path = format!("{path}?sync=false");
            let saved = stream(&router, "GET", &saved_path, "").await;
            let listing = &saved.last().unwrap().1;
            let data = &listing["data"];
            assert_eq!(data["material"]["lmsMaterialId"], id);
            assert!(data.get(field).is_none());
            assert_eq!(data["contentArchived"], false);

            wire.material_id = Some(protocol::MaterialId { value: id.into() });
            wire.detail = Some(if id == "REP1" {
                protocol::snapshot::Detail::Report(protocol::Report {
                    status: protocol::ReportStatus::Unsubmitted.into(),
                    submission_period: Some(protocol::SubmissionPeriod {
                        kind: Some(protocol::submission_period::Kind::Unlisted(())),
                    }),
                    correction_policy: Some(protocol::CorrectionPolicy {
                        kind: Some(protocol::correction_policy::Kind::Unknown(())),
                    }),
                    ..Default::default()
                })
            } else if id == "TST1" {
                protocol::snapshot::Detail::TestOverview(protocol::TestOverview {
                    status: protocol::TestStatus::Completed.into(),
                    opens_at: Some(prost_types::Timestamp {
                        seconds: 10,
                        nanos: 0,
                    }),
                    closes_at: Some(prost_types::Timestamp {
                        seconds: 20,
                        nanos: 0,
                    }),
                    submission_due_at: Some(prost_types::Timestamp {
                        seconds: 30,
                        nanos: 0,
                    }),
                    maximum_score: Some(12.5),
                    remaining_attempts: Some(0),
                    precautions: Some("read carefully".into()),
                    ..Default::default()
                })
            } else {
                protocol::snapshot::Detail::Questionnaire(protocol::Questionnaire {
                    status: protocol::QuestionnaireStatus::Unanswered.into(),
                    anonymous: Some(false),
                    correction_policy: Some(protocol::CorrectionPolicy {
                        kind: Some(protocol::correction_policy::Kind::Limited(0)),
                    }),
                    questions: vec![
                        protocol::QuestionnaireQuestion {
                            prompt: "Place".into(),
                            description: Some("Pick one".into()),
                            required: true,
                            kind: protocol::QuestionnaireQuestionKind::SingleChoice.into(),
                            choices: vec!["West".into(), "East".into(), "West".into()],
                        },
                        protocol::QuestionnaireQuestion {
                            prompt: "Why?".into(),
                            kind: protocol::QuestionnaireQuestionKind::FreeResponse.into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                })
            });
            *fixture.service.snapshot_override.lock().unwrap() = Some(wire.clone());
            let events = stream(&router, "GET", &path, "").await;
            assert_eq!(events[0].0, "preview");
            assert_eq!(&events[0].1, listing);
            let (event, result) = events.last().unwrap();
            assert_eq!(event, "result", "{result}");
            let detail = &result["data"][field];
            assert!(detail["retrievedAt"].is_string());
            assert_eq!(result["data"]["contentArchived"], false);
            if id == "REP1" {
                assert_eq!(detail["status"], "unsubmitted");
            } else if id == "TST1" {
                assert_eq!(detail["status"], "completed");
                assert_eq!(detail["maximumScore"], 12.5);
                assert_eq!(detail["remainingAttempts"], 0);
                assert!(detail.get("attemptNumber").is_none());
                assert_eq!(detail["closesAt"], "1970-01-01T00:00:20Z");
                assert_eq!(detail["submissionDueAt"], "1970-01-01T00:00:30Z");
            } else {
                assert_eq!(detail["anonymous"], false);
                assert_eq!(detail["correctionMode"], "limited");
                assert_eq!(detail["correctionLimit"], 0);
                assert_eq!(detail["questions"][0]["prompt"], "Place");
                assert_eq!(detail["questions"][0]["description"], "Pick one");
                assert_eq!(detail["questions"][0]["required"], true);
                assert_eq!(
                    detail["questions"][0]["choices"],
                    serde_json::json!(["West", "East", "West"])
                );
                assert_eq!(detail["questions"][1]["prompt"], "Why?");
                assert_eq!(detail["questions"][1]["choices"], serde_json::json!([]));
            }

            *fixture.service.snapshot_override.lock().unwrap() = None;
            for path in [&saved_path, &path] {
                let events = stream(&router, "GET", path, "").await;
                assert_eq!(events.last().unwrap().1, *result);
            }

            for link_available in [true, false] {
                let mut listing_only = wire.clone();
                listing_only.detail = None;
                let material = &mut listing_only.course_materials.as_mut().unwrap().folders[0]
                    .materials[index];
                material.material_link_available = link_available;
                *fixture.service.snapshot_override.lock().unwrap() = Some(listing_only);
                let events = stream(&router, "GET", &format!("{path}?sync=true"), "").await;
                let data = &events.last().unwrap().1["data"];
                assert_eq!(data["material"]["archived"], false);
                assert_eq!(data["material"]["materialLinkAvailable"], link_available);
                assert_eq!(data["contentArchived"], !link_available);
                assert_eq!(&data[field], detail);
            }
        }

        wire.material_id = Some(protocol::MaterialId {
            value: "QUE1".into(),
        });
        wire.detail = Some(protocol::snapshot::Detail::Questionnaire(
            protocol::Questionnaire {
                status: protocol::QuestionnaireStatus::Answered.into(),
                correction_policy: Some(protocol::CorrectionPolicy {
                    kind: Some(protocol::correction_policy::Kind::Unknown(())),
                }),
                ..Default::default()
            },
        ));
        *fixture.service.snapshot_override.lock().unwrap() = Some(wire);
        let events = stream(&router, "GET", "/materials/QUE1?sync=true", "").await;
        let detail = &events.last().unwrap().1["data"]["questionnaire"];
        assert_eq!(detail["questions"], serde_json::json!([]));
        assert!(detail.get("anonymous").is_none());
        operations.shutdown().await;
    }

    #[tokio::test]
    async fn assignments_deduplicate_history_and_synchronize_only_the_selected_lms_year() {
        let fixture = crate::rpc::tests::Fixture::new().await;
        let operations = fixture.operations().await;
        let make_course = |id: &str, year: i32| crate::model::Course {
            name: id.into(),
            academic_year: year.try_into().unwrap(),
            access: crate::model::Access::Available {
                id: id.to_owned().into(),
            },
            schedule: crate::model::Schedule::Other,
            archived: false,
        };
        let material = crate::model::Material {
            id: "REP1".to_owned().into(),
            name: "Report".into(),
            kind: crate::model::MaterialKind::Report {
                status: crate::model::ReportStatus::Unsubmitted,
            },
            deadline: crate::model::Deadline::Unlisted,
            material_link_available: true,
            retrieved_at: None,
            archived: false,
        };
        operations
            .archive
            .append(crate::model::Snapshot {
                courses: Some(crate::model::CourseListing {
                    academic_year: 2025.try_into().unwrap(),
                    entries: vec![make_course("course1", 2025), make_course("course2", 2025)],
                }),
                materials: Some(crate::model::CourseMaterials {
                    course_id: "course1".to_owned().into(),
                    folders: vec![crate::model::Folder {
                        name: "Week 1".into(),
                        class_date: None,
                        description_html: None,
                        materials: vec![material],
                    }],
                }),
                contents: None,
            })
            .await
            .unwrap();
        operations
            .archive
            .append(crate::model::Snapshot {
                courses: Some(crate::model::CourseListing {
                    academic_year: 2026.try_into().unwrap(),
                    entries: vec![make_course("course1", 2026)],
                }),
                materials: None,
                contents: None,
            })
            .await
            .unwrap();
        let router = super::router(operations.clone(), "127.0.0.1:8787".parse().unwrap());
        let events = stream(&router, "GET", "/assignments?sync=false", "").await;
        assert_eq!(
            events.last().unwrap().1["data"]["assignments"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let events = stream(&router, "GET", "/assignments?sync=true", "").await;
        assert_eq!(events.last().unwrap().0, "result");
        assert!(
            events.last().unwrap().1["data"]["failures"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        operations.shutdown().await;
    }
}
