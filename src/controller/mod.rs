mod client;
mod discovery;
mod models;

pub use client::ControllerClient;
pub use discovery::{ConnectionOptions, resolve_clash_verge_dir_path, resolve_connection};
pub use models::{ConnectionsResponse, ProxyDetail, ProxyGroup, RuntimeMode, RuntimeSnapshot};
