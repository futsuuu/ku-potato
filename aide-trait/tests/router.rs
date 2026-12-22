use tower::ServiceExt as _;

#[derive(schemars::JsonSchema, serde::Deserialize)]
struct ItemPath {
    id: u64,
}

#[derive(schemars::JsonSchema, serde::Deserialize)]
struct Format {
    upper: bool,
}

struct Guard;

impl<S: Sync> axum::extract::FromRequestParts<S> for Guard {
    type Rejection = (axum::http::StatusCode, axum::Json<&'static str>);

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        if parts.headers.contains_key("x-write") {
            Ok(Self)
        } else {
            Err((
                axum::http::StatusCode::FORBIDDEN,
                axum::Json("Write access required"),
            ))
        }
    }
}

impl aide::operation::OperationInput for Guard {
    fn inferred_early_responses(
        _: &mut aide::generate::GenContext,
        operation: &mut aide::openapi::Operation,
    ) -> Vec<(Option<aide::openapi::StatusCode>, aide::openapi::Response)> {
        let Some(mut response) = operation.responses.as_ref().and_then(|responses| {
            responses
                .responses
                .get(&aide::openapi::StatusCode::Code(200))?
                .as_item()
                .cloned()
        }) else {
            return Vec::new();
        };
        response.description = "Write access required".into();
        vec![(Some(aide::openapi::StatusCode::Code(403)), response)]
    }
}

struct Conflict;

impl axum::response::IntoResponse for Conflict {
    fn into_response(self) -> axum::response::Response {
        axum::http::StatusCode::CONFLICT.into_response()
    }
}

impl aide::operation::OperationOutput for Conflict {
    type Inner = ();

    fn inferred_responses(
        _: &mut aide::generate::GenContext,
        _: &mut aide::openapi::Operation,
    ) -> Vec<(Option<aide::openapi::StatusCode>, aide::openapi::Response)> {
        vec![(
            None,
            aide::openapi::Response {
                description: "Default error".into(),
                ..Default::default()
            },
        )]
    }
}

#[aide_trait::api]
trait Items {
    #[endpoint(PUT, "/items/{id}")]
    async fn put(
        &self,
        path: axum::extract::Path<ItemPath>,
        format: axum::extract::Query<Format>,
        guard: Guard,
        label: axum::Json<String>,
    ) -> Result<axum::Json<String>, Conflict>;

    #[endpoint(GET, "/items/{id}")]
    async fn get(&self, path: axum::extract::Path<ItemPath>) -> axum::Json<u64>;

    #[endpoint(HEAD, "/items/{id}")]
    async fn head(&self, path: axum::extract::Path<ItemPath>) -> axum::response::NoContent;
}

struct App;

impl Items for App {
    async fn put(
        &self,
        axum::extract::Path(path): axum::extract::Path<ItemPath>,
        axum::extract::Query(format): axum::extract::Query<Format>,
        _: Guard,
        axum::Json(label): axum::Json<String>,
    ) -> Result<axum::Json<String>, Conflict> {
        if label.is_empty() {
            return Err(Conflict);
        }
        let label = if format.upper {
            label.to_uppercase()
        } else {
            label
        };
        Ok(axum::Json(format!("{}:{label}", path.id)))
    }

    async fn get(
        &self,
        axum::extract::Path(path): axum::extract::Path<ItemPath>,
    ) -> axum::Json<u64> {
        axum::Json(path.id)
    }

    async fn head(&self, _: axum::extract::Path<ItemPath>) -> axum::response::NoContent {
        axum::response::NoContent
    }
}

#[tokio::test]
async fn routes_requests_from_the_same_contract_as_the_document() {
    let api = serde_json::to_value(ItemsDocument::generate_openapi().unwrap()).unwrap();
    let path = &api["paths"]["/items/{id}"];
    let router = Items::router(App);

    let put = &path["put"];
    assert_eq!(put["parameters"][0]["name"], "id");
    assert_eq!(put["parameters"][1]["name"], "upper");
    assert_eq!(
        put["requestBody"]["content"]["application/json"]["schema"]["type"],
        "string"
    );
    for (label, allowed, status, response_key, body) in [
        ("\"item\"", true, 200, "200", "\"42:ITEM\""),
        ("\"\"", true, 409, "default", ""),
        ("\"item\"", false, 403, "403", "\"Write access required\""),
    ] {
        let mut request = axum::http::Request::put("/items/42?upper=true")
            .header("content-type", "application/json");
        if allowed {
            request = request.header("x-write", "yes");
        }
        let response = router
            .clone()
            .oneshot(request.body(axum::body::Body::from(label)).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let docs = &put["responses"][response_key];
        assert!(docs.is_object());
        if let Some(media) = response.headers().get("content-type") {
            assert_eq!(
                docs["content"][media.to_str().unwrap()]["schema"]["type"],
                "string"
            );
        }
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap(),
            body
        );
    }

    for (method, operation, status, body) in [
        (axum::http::Method::GET, "get", 200, "42"),
        (axum::http::Method::HEAD, "head", 204, ""),
    ] {
        let response = router
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method(method)
                    .uri("/items/42")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        assert!(path[operation]["responses"][response.status().as_str()].is_object());
        assert_eq!(
            axum::body::to_bytes(response.into_body(), 1024)
                .await
                .unwrap(),
            body
        );
    }
}
