pub mod config;
pub mod envelope;
pub mod host_calls;
mod management;
pub mod response;
pub mod rules;
pub mod state;
pub mod telemetry;

use std::sync::Arc;

use config::GateSettings;
use gateway_plugin_sdk::{
    Manifest, ManifestError,
    client::{AuthorError, ComposedPlugin, PluginBuilder, RequestCall},
};
use state::GateState;

pub fn manifest() -> Result<Manifest, ManifestError> {
    Manifest::from_author_slice(include_bytes!("../../plugin.json"))
}

pub fn plugin(manifest: Manifest, settings: GateSettings) -> Result<ComposedPlugin, AuthorError> {
    let registration = management::registration(&manifest);
    let state = Arc::new(GateState::new(settings));
    let middleware_state = Arc::clone(&state);
    let management_state = Arc::clone(&state);

    PluginBuilder::from_manifest(manifest)?
        .middleware(move |call: RequestCall| {
            let state = Arc::clone(&middleware_state);
            async move { state.handle_middleware(call).await }
        })?
        .management(registration, move |call| {
            let state = Arc::clone(&management_state);
            async move { management::handle(&state, call).await }
        })?
        .build()
}
