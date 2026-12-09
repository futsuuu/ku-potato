An implementation must define every endpoint.

```compile_fail
#[aide_trait::api]
trait Items {
    #[endpoint(GET, "/items")]
    async fn get(&self);
}

struct App;

impl Items for App {}
```

An implementation must return the declared response type.

```compile_fail
#[aide_trait::api]
trait Items {
    #[endpoint(GET, "/items")]
    async fn get(&self) -> axum::Json<String>;
}

struct App;

impl Items for App {
    async fn get(&self) -> axum::Json<u32> {
        axum::Json(42)
    }
}
```
