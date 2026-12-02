//! KurvaEQ web app: Leptos (CSR) UI over kurva-core, compiled to WebAssembly.

mod actions;
mod app;
mod graph;
mod state;
mod store;
mod theme;
mod transport;

use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    state::init();
    theme::apply(&theme::current());
    leptos::mount::mount_to_body(app::app);
    actions::watch_hid();
    if store::saving_blocked() {
        state::toast("Some saved profiles could not be read and storage is too full to back them up, so changes will not be saved this session. Free up site storage, then reload.");
    }
}
