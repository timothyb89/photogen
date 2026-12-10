//! The program of the browser worker that plans beside the planning page
//! (see `photogen_app::web_worker`). Its work is done by the `handle` it
//! exports; starting it does nothing more. On the desktop there is nothing
//! for it to do: planning there runs on a thread of the app's own.

#[cfg(target_arch = "wasm32")]
pub use photogen_app::web_worker::handle;

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("photogen-worker plans beside the planning page in a browser; on the desktop run photogen-app");
}
