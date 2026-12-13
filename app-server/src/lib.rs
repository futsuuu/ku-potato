pub mod archive;
pub mod browser_worker;

pub mod browser {
    pub mod v1 {
        tonic::include_proto!("kupotato.browser.v1");
    }
}
pub mod drive;
pub mod error;
pub mod files;
pub mod http;
pub mod model;
pub mod operation;
pub mod process;
pub mod rpc;
pub mod settings;
pub mod telemetry;
pub mod user_browser;
