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
}
