#[derive(schemars::JsonSchema, serde::Deserialize)]
pub struct ItemPath {
    #[serde(rename = "item-id")]
    _id: u64,
}

#[derive(schemars::JsonSchema, serde::Deserialize)]
pub struct WrongPath {
    _id: u64,
}

#[derive(schemars::JsonSchema, serde::Serialize)]
pub struct Item {
    label: Label,
}

#[derive(schemars::JsonSchema, serde::Serialize)]
#[serde(rename = "label/v1")]
#[schemars(rename = "label.v1-item_0")]
pub struct Label {
    text: String,
}

/// Read items.
///
/// A read-only API.
#[aide_trait::api]
pub trait Items {
    /// Read an item.
    ///
    /// - Uses a numeric key.
    ///   The item then has a label.
    #[endpoint(GET, "/items/{item-id}/")]
    async fn get(&self, _: axum::extract::Path<ItemPath>) -> axum::Json<Item>;

    #[endpoint(HEAD, "/items/{item-id}/")]
    async fn head(&self, _: axum::extract::Path<ItemPath>);
}

#[test]
fn generates_openapi_without_any_implementation() {
    let api = ItemsDocument::generate_openapi().unwrap();
    assert_eq!(api.info.title, "Items");
    assert_eq!(api.info.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(api.info.summary.as_deref(), Some("Read items."));
    assert_eq!(api.info.description.as_deref(), Some("A read-only API."));
    assert_eq!(api.openapi, "3.1.0");

    let encoded = serde_json::to_string(&api).unwrap();
    assert_eq!(
        serde_json::from_str::<aide::openapi::OpenApi>(&encoded).unwrap(),
        api
    );
    let json: serde_json::Value = serde_json::from_str(&encoded).unwrap();
    let path = &json["paths"]["/items/{item-id}/"];
    let get = &path["get"];
    assert_eq!(get["operationId"], "get");
    assert_eq!(get["summary"], "Read an item.");
    assert_eq!(
        get["description"],
        "- Uses a numeric key.\n  The item then has a label."
    );
    assert_eq!(get["parameters"][0]["name"], "item-id");
    assert_eq!(get["parameters"][0]["required"], true);
    assert_eq!(
        get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/Item"
    );
    assert_eq!(
        json["components"]["schemas"]["Item"]["properties"]["label"]["$ref"],
        "#/components/schemas/label.v1-item_0"
    );
    assert_eq!(
        json["components"]["schemas"]["label.v1-item_0"]["properties"]["text"]["type"],
        "string"
    );
    let head = &path["head"];
    assert_eq!(head["operationId"], "head");
    assert!(head.get("summary").is_none());
    assert!(head.get("description").is_none());
    assert!(head["responses"]["200"].is_object());
    assert!(head["responses"]["200"].get("content").is_none());
}

#[doc = include_str!("fixtures/endpoint-docs.md")]
#[aide_trait::api]
pub trait IncludedDocs {
    #[doc = include_str!("fixtures/endpoint-docs.md")]
    #[doc = "The operation does not modify resources."]
    #[endpoint(GET, "/resources")]
    async fn get(&self);
}

#[test]
fn includes_documentation_files_for_the_api_and_operation() {
    let api = IncludedDocsDocument::generate_openapi().unwrap();
    let (_, _, operation) = api.operations().next().unwrap();
    assert_eq!(api.info.summary.as_deref(), Some("Inspect resources."));
    assert_eq!(operation.summary, api.info.summary);
    let description =
        "Lists the available resources.\n\n- Includes their names.\n  Also includes their IDs.";
    assert_eq!(api.info.description.as_deref(), Some(description));
    assert_eq!(
        operation.description.as_deref(),
        Some(format!("{description}\n\nThe operation does not modify resources.").as_str())
    );
}

#[aide_trait::api]
pub trait MismatchedPath {
    #[endpoint(GET, "/items/{item-id}")]
    async fn get(&self, _: axum::extract::Path<WrongPath>);
}

#[aide_trait::api]
pub trait ConflictingStatus {
    #[endpoint(GET, "/conflict")]
    async fn get(&self) -> Result<axum::Json<String>, axum::Json<String>>;
}

#[aide_trait::api]
pub trait MissingResponse {
    #[endpoint(GET, "/missing")]
    async fn get(&self) -> axum::response::Response;
}

#[aide_trait::api]
pub trait HeadWithBody {
    #[endpoint(HEAD, "/file")]
    async fn head(&self) -> axum::Json<String>;
}

#[test]
fn rejects_inconsistent_operation_docs() {
    for (error, expected) in [
        (
            MismatchedPathDocument::generate_openapi().unwrap_err(),
            "get /items/{item-id}: expected required path parameters [\"item-id\"], found [(\"_id\", true)] (name, required)",
        ),
        (
            ConflictingStatusDocument::generate_openapi().unwrap_err(),
            "get /conflict: more than one inferred response for 200",
        ),
        (
            MissingResponseDocument::generate_openapi().unwrap_err(),
            "get /missing: the return type must infer at least one response",
        ),
        (
            HeadWithBodyDocument::generate_openapi().unwrap_err(),
            "head /file: HEAD response 200 must not document a body",
        ),
    ] {
        assert_eq!(error.to_string(), expected);
    }
}

#[aide_trait::api]
pub trait DuplicateQuery {
    #[endpoint(GET, "/items")]
    async fn get(&self, _: axum::extract::Query<ItemPath>, _: axum::extract::Query<ItemPath>);
}

#[test]
fn rejects_duplicate_parameters_in_the_same_location() {
    let error = DuplicateQueryDocument::generate_openapi().unwrap_err();
    assert_eq!(
        error.to_string(),
        "get /items: duplicate query parameter `item-id`"
    );
}

#[aide_trait::api]
pub trait SharedParameterName {
    #[endpoint(GET, "/items/{item-id}")]
    async fn get(&self, _: axum::extract::Path<ItemPath>, _: axum::extract::Query<ItemPath>);
}

#[test]
fn accepts_the_same_parameter_name_in_different_locations() {
    let api = SharedParameterNameDocument::generate_openapi().unwrap();
    let json = serde_json::to_value(api).unwrap();
    let parameters = json["paths"]["/items/{item-id}"]["get"]["parameters"]
        .as_array()
        .unwrap();
    assert_eq!(parameters.len(), 2);
    for (parameter, location) in parameters.iter().zip(["path", "query"]) {
        assert_eq!(parameter["name"], "item-id");
        assert_eq!(parameter["in"], location);
    }
}

#[derive(schemars::JsonSchema, serde::Serialize)]
pub struct TuplePayload {
    pair: (String, u64),
}

#[aide_trait::api]
pub trait Tuples {
    #[endpoint(GET, "/inline")]
    async fn inline(&self) -> axum::Json<(String, u64)>;

    #[endpoint(GET, "/component")]
    async fn component(&self) -> axum::Json<TuplePayload>;
}

#[test]
fn generates_openapi_31_tuple_schemas_inline_and_in_components() {
    let api = serde_json::to_value(TuplesDocument::generate_openapi().unwrap()).unwrap();
    let response_schema = |path: &str| {
        &api["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
    };
    let reference = response_schema("/component")["$ref"].as_str().unwrap();
    assert_eq!(reference, "#/components/schemas/TuplePayload");
    let component = api.pointer(reference.strip_prefix('#').unwrap()).unwrap();
    for tuple in [response_schema("/inline"), &component["properties"]["pair"]] {
        assert_eq!(tuple["prefixItems"][0]["type"], "string");
        assert_eq!(tuple["prefixItems"][1]["type"], "integer");
        assert!(!tuple["items"].is_array());
    }
}

#[derive(schemars::JsonSchema, serde::Serialize)]
#[serde(rename = "item/v1")]
pub struct VersionedItem {
    name: String,
}

#[derive(schemars::JsonSchema, serde::Serialize)]
pub struct 項目 {
    name: String,
}

#[aide_trait::api]
pub trait VersionedItems {
    #[endpoint(GET, "/items")]
    async fn get(&self) -> axum::Json<VersionedItem>;
}

#[aide_trait::api]
pub trait LocalizedItems {
    #[endpoint(GET, "/items")]
    async fn get(&self) -> axum::Json<項目>;
}

#[test]
fn rejects_invalid_component_schema_names() {
    for (result, name) in [
        (VersionedItemsDocument::generate_openapi(), "item/v1"),
        (LocalizedItemsDocument::generate_openapi(), "項目"),
    ] {
        assert_eq!(
            result.unwrap_err().to_string(),
            format!("invalid component schema name {name:?}: expected [a-zA-Z0-9._-]+")
        );
    }
}

#[derive(schemars::JsonSchema)]
struct Unrelated {
    _flag: bool,
}

#[test]
fn isolates_aide_context_on_success_and_error() {
    let expected = ItemsDocument::generate_openapi().unwrap();
    aide::generate::inferred_empty_response_status(204);
    aide::generate::in_context(|context| {
        context.schema.subschema_for::<Unrelated>();
        let pending = context.schema.definitions().clone();
        assert!(pending.contains_key("Unrelated"));
        assert_eq!(ItemsDocument::generate_openapi().unwrap(), expected);
        assert!(MismatchedPathDocument::generate_openapi().is_err());
        assert_eq!(context.schema.definitions(), &pending);
    });
    let inferred = aide::generate::in_context(|context| {
        <() as aide::operation::OperationOutput>::inferred_responses(
            context,
            &mut aide::openapi::Operation::default(),
        )
    });
    assert_eq!(inferred[0].0, Some(aide::openapi::StatusCode::Code(204)));
}
