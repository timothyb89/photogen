//! The program of the browser worker that runs the image models beside the
//! planning page (see `photogen_model_worker::web`). Its work is done by the
//! functions it exports; starting it does nothing more.

#[cfg(target_arch = "wasm32")]
pub use photogen_model_worker::web::*;

fn main() {
    // A failure inside a model, such as running out of memory, is said in
    // the browser's console rather than as a bare "unreachable".
    #[cfg(target_arch = "wasm32")]
    photogen_model_worker::web::say_failures();
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("photogen-model-worker runs the image models beside the planning page in a browser; on the desktop run photogen-app");
}
