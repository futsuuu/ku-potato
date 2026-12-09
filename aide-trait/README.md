# aide-trait

Generate an OpenAPI document and an Axum router from a trait declaration.

## Declarations

- **Trait:** Use a non-generic trait with bodyless `async fn` methods that
  take `&self`. Input and output types must be concrete and independent of
  `Self`. The name `router` is reserved for the generated method.
- **HTTP methods:** `GET`, `PUT`, `POST`, `DELETE`, `OPTIONS`, `HEAD`,
  `PATCH`, and `TRACE`.
- **Paths:** Start with `/` and use unreserved ASCII characters in literal
  segments or whole `{name}` captures. A trailing slash denotes a distinct
  route. Use at most 25 uniquely named captures, none starting with Axum's
  reserved prefixes `__private__axum_nest_tail_param` or
  `__private__axum_fallback`.
- **Extractors and responses:** Extractors implement
  [`aide::operation::OperationInput`][OperationInput]. For `Path<T>`, use a
  struct with fields named after the captures. Return types implement
  [`aide::operation::OperationOutput`][OperationOutput] and must infer at least
  one response.
  Enable the corresponding Aide 0.15 features for optional integrations
  such as typed headers.

For example, `Path<ItemPath>` supplies the `{id}` capture and `Json<Item>`
describes the response body:

```rust
#[derive(serde::Deserialize, schemars::JsonSchema)]
pub struct ItemPath {
    pub id: u64,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct Item {
    pub name: String,
}

#[aide_trait::api]
pub trait Items {
    #[endpoint(GET, "/items/{id}")]
    async fn get_item(
        &self,
        path: axum::extract::Path<ItemPath>,
    ) -> axum::Json<Item>;
}
```

## Building a router

Implement the trait with ordinary `async fn` methods whose futures are `Send`.
The default `router(self)` method takes a `Send + Sync + 'static`
implementation and returns an Axum router. Keep shared state in the
implementation rather than in Axum state:

```rust
#[aide_trait::api]
trait Health {
    #[endpoint(GET, "/health")]
    async fn check_health(&self) -> axum::Json<String>;
}

struct App {
    status: String,
}

impl Health for App {
    async fn check_health(&self) -> axum::Json<String> {
        axum::Json(self.status.clone())
    }
}

let router = Health::router(App {
    status: "ok".into(),
});
```

Test that custom implementations and middleware send what they document.

## OpenAPI generation

The trait name and declaring package version become the document title and
version. Each method name becomes its operation ID. For the trait and each
method, the first paragraph of the documentation becomes the summary and
the remaining paragraphs become the description. This includes files
attached with `#[doc = include_str!("description.md")]`.

Call the generated document type directly, without implementing the trait:

```rust
/// List available widgets.
#[aide_trait::api]
pub trait Widgets {
    /// List widget names.
    ///
    /// Names are sorted alphabetically.
    #[endpoint(GET, "/widgets")]
    async fn list_widgets(&self) -> axum::Json<Vec<String>>;
}

let document = WidgetsDocument::generate_openapi().unwrap();
assert_eq!(document.info.title, "Widgets");
assert_eq!(
    document.info.summary.as_deref(),
    Some("List available widgets."),
);

let (_, _, operation) = document.operations().next().unwrap();
assert_eq!(operation.operation_id.as_deref(), Some("list_widgets"));
assert_eq!(operation.summary.as_deref(), Some("List widget names."));
assert_eq!(
    operation.description.as_deref(),
    Some("Names are sorted alphabetically."),
);
```

Generation uses JSON Schema 2020-12 and Aide's other default settings without
reading or resetting the caller's generation context. Axum's implicit `HEAD`
fallback for `GET` is not documented.

Generation rejects:

- Duplicate inline parameters with the same name and location.
- Path parameters that do not match the route captures or are not documented
  as required.
- Duplicate inferred responses, including early responses and `default`.
- Inline response content on explicit `HEAD` operations.
- Component schema names that do not match `[a-zA-Z0-9._-]+`. Override an
  incompatible name with `#[schemars(rename = "ItemV1")]`.

Custom schemas must supply valid references.

## Known limitations

- **Documentation formatting:** Leading `*` decorations in block comments
  are not removed. Mixing `///` and `include_str!` on the same item can
  change how Rustdoc interprets indentation. Use `///` alone or put the
  item's documentation in a single Markdown file.
- **Same-named parameters:** Aide 0.15 can mark an earlier parameter as
  optional if a later optional extractor uses the same name, even in a
  different location. For example, put `Option<TypedHeader<_>>` before
  `Path<T>` if the header and a path field share a name.
- **Optional bodies:** Aide 0.15 can document `Option<axum::Json<T>>` as
  required. Use an extractor whose `OperationInput` describes the body as
  optional.
- **JSON response schemas:** Aide uses the Serde deserialization shape. If a
  type serializes differently, describe its wire shape with a custom
  `OperationOutput`.

[OperationInput]: https://docs.rs/aide/0.15.1/aide/operation/trait.OperationInput.html
[OperationOutput]: https://docs.rs/aide/0.15.1/aide/operation/trait.OperationOutput.html
