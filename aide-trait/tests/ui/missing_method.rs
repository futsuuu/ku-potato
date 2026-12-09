#[aide_trait::api]
trait Items {
    #[endpoint(GET, "/items")]
    async fn get(&self);
}

struct App;

impl Items for App {}

fn main() {}
