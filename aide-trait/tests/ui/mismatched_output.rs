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

fn main() {}
