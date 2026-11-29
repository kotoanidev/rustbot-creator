//! Write plugins for RustBot Creator (D-016, D-189–D-193): a WebAssembly component that
//! adds node types and makes the Rust code of its nodes, through the WIT world in
//! `wit/plugin.wit`.
//!
//! A plugin implements [`Guest`] and exports it:
//!
//! ```ignore
//! struct Example;
//!
//! impl rustbot_plugin_sdk::Guest for Example {
//!     fn describe() -> rustbot_plugin_sdk::About { /* … */ }
//!     fn generate(node: rustbot_plugin_sdk::Node) -> Result<String, String> { /* … */ }
//! }
//!
//! rustbot_plugin_sdk::export!(Example);
//! ```
//!
//! and is built with `cargo build --release --target wasm32-wasip2`, as a `cdylib`.

/// The bindings `wit-bindgen` makes from `wit/plugin.wit`.
#[allow(missing_docs, unsafe_code, clippy::pedantic)]
pub mod bindings {
    wit_bindgen::generate!({
        world: "plugin",
        path: "wit",
        pub_export_macro: true,
        export_macro_name: "export",
        default_bindings_module: "rustbot_plugin_sdk::bindings",
    });
}

pub use bindings::rustbot::plugin::types::CrateDependency;
pub use bindings::{About, Guest, Node, export};
