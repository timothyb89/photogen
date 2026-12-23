//! The worker's side in a browser: functions `web/models.js` calls with
//! the page's requests and the model files' bytes. Each run posts its
//! steps and its result to the page as [`Reply`]s; a run is stopped by the
//! page ending the worker.

use std::cell::RefCell;
use std::sync::Mutex;

use js_sys::{Float32Array, Reflect, Uint8Array};
use photogen_core::raster::LinearImage;
use photogen_models::{Click, Step};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::crossing::{self, Reply};
use crate::work::{Model, Models};

/// Starts the pool of threads the models run on (`initThreadPool` to the
/// loader), in the program built with them.
#[cfg(feature = "threads")]
pub use wasm_bindgen_rayon::init_thread_pool;

thread_local! {
    static MODELS: RefCell<Models> = RefCell::new(Models::default());
}

/// What the program said when it last failed, such as running out of
/// memory inside a model: the browser reports such a failure only as
/// "unreachable".
static FAILURE: Mutex<Option<String>> = Mutex::new(None);

/// Keeps what a failure says, for [`failure`], and writes it to the
/// browser's console.
pub fn say_failures() {
    std::panic::set_hook(Box::new(|info| {
        let said = info.to_string();
        web_sys::console::error_1(&said.clone().into());
        if let Ok(mut failure) = FAILURE.lock() {
            *failure = Some(said);
        }
    }));
}

/// What the program said when it last failed, if it has.
#[wasm_bindgen]
pub fn failure() -> Option<String> {
    FAILURE.lock().ok().and_then(|f| f.clone())
}

/// Seconds since the worker started.
fn now() -> f64 {
    js_sys::global().unchecked_into::<web_sys::WorkerGlobalScope>().performance().map_or(0.0, |p| p.now() / 1000.0)
}

/// Posts `reply` to the page, its bytes handed over rather than copied.
fn post(reply: &Reply) {
    let bytes = Uint8Array::from(crossing::encode(reply).as_slice());
    let message = js_sys::Object::new();
    let _ = Reflect::set(&message, &"bytes".into(), &bytes);
    let scope = js_sys::global().unchecked_into::<web_sys::DedicatedWorkerGlobalScope>();
    let _ = scope.post_message_with_transfer(&message, &js_sys::Array::of1(&bytes.buffer()));
}

/// The percent a step has reached, to tell the page only when it changes.
fn percent(step: Step) -> Option<(u8, u64)> {
    match step {
        Step::Running { done, total } => Some((1, (done * 100 / total.max(1)) as u64)),
        Step::Fetching { done, total } => Some((2, done * 100 / total.max(1))),
        _ => None,
    }
}

/// Runs `work`, telling the page each step of it that shows; the run
/// cannot be stopped from inside, as the page ends the worker instead.
fn watched<T>(ticket: u64, work: impl FnOnce(photogen_models::Watch) -> T) -> T {
    let last = Mutex::new(None::<(Step, Option<(u8, u64)>)>);
    let watch = move |step: Step| {
        let shown = percent(step);
        let mut last = last.lock().expect("one thread");
        let same = last.is_some_and(|(s, p)| match (p, shown) {
            (Some(a), Some(b)) => a == b,
            _ => s == step,
        });
        if !same {
            *last = Some((step, shown));
            post(&Reply::Step { ticket, step: step.into() });
        }
        true
    };
    work(&watch)
}

/// Holds the image the page plans, for the runs that follow: linear RGB,
/// three values a pixel, row by row.
#[wasm_bindgen]
pub fn hold_image(width: usize, height: usize, pixels: &Float32Array) -> Result<(), JsValue> {
    let mut values = vec![[0.0f32; 3]; width * height];
    if pixels.length() as usize != values.len() * 3 {
        return Err("the image's pixels do not fill its size".into());
    }
    pixels.copy_to(values.as_flattened_mut());
    MODELS.with(|m| m.borrow_mut().hold(LinearImage { width, height, pixels: values }));
    Ok(())
}

/// Holds the image in a picture file's bytes, as the page decodes it.
#[wasm_bindgen]
pub fn hold_image_file(bytes: &[u8]) -> Result<(), JsValue> {
    let image = photogen_io::image_from_bytes(bytes).map_err(|e| JsValue::from(format!("{e:#}")))?;
    MODELS.with(|m| m.borrow_mut().hold(image));
    Ok(())
}

fn model(name: &str) -> Result<Model, JsValue> {
    Model::named(name).ok_or_else(|| JsValue::from(format!("there is no model called {name}")))
}

/// Whether the model `name` ("depth", "subject" or "objects") is read.
#[wasm_bindgen]
pub fn loaded(name: &str) -> Result<bool, JsValue> {
    let model = model(name)?;
    Ok(MODELS.with(|m| m.borrow().loaded(model)))
}

/// Reads the model `name` from its file's bytes, already checked; the
/// click model takes its decoder's as `second`.
#[wasm_bindgen]
pub fn load(ticket: u32, name: &str, first: &[u8], second: Option<Box<[u8]>>) -> Result<(), JsValue> {
    let ticket = u64::from(ticket);
    let model = model(name)?;
    let files: Vec<&[u8]> = std::iter::once(first).chain(second.as_deref()).collect();
    watched(ticket, |watch| MODELS.with(|m| m.borrow_mut().load(model, &files, watch))).map_err(JsValue::from)
}

/// Makes the depth map of the image held.
#[wasm_bindgen]
pub fn depth(ticket: u32) {
    let ticket = u64::from(ticket);
    let started = now();
    let result = watched(ticket, |watch| MODELS.with(|m| m.borrow().depth(watch)));
    post(&Reply::Made { ticket, result: result.map(|map| (map, now() - started)) });
}

/// The crop a request names: left, top, right, bottom, or none.
fn crop(crop: Option<Vec<f64>>) -> Option<[f64; 4]> {
    crop.and_then(|c| <[f64; 4]>::try_from(c).ok())
}

/// Finds the subject of the image held, within `crop`.
#[wasm_bindgen]
pub fn subject(ticket: u32, within: Option<Vec<f64>>) {
    let ticket = u64::from(ticket);
    let started = now();
    let result = watched(ticket, |watch| MODELS.with(|m| m.borrow().subject(crop(within), watch)));
    post(&Reply::Made { ticket, result: result.map(|map| (map, now() - started)) });
}

/// Sees the image held, within `crop`, for the picking `ticket`, unless it
/// was seen within that crop already.
#[wasm_bindgen]
pub fn see(ticket: u32, within: Option<Vec<f64>>) {
    let ticket = u64::from(ticket);
    let started = now();
    let crop = crop(within);
    let result = match MODELS.with(|m| m.borrow_mut().seen_already(ticket, crop)) {
        true => Ok(0.0),
        false => watched(ticket, |watch| MODELS.with(|m| m.borrow_mut().see(ticket, crop, watch))).map(|()| now() - started),
    };
    post(&Reply::Seen { ticket, result });
}

/// Answers clicks on the photo seen for the picking `ticket`: three values
/// each, x and y as shares of the part seen, and 1 on the object or 0 not.
/// `before` is the mask the model starts from, as it gave it in an earlier
/// answer, or empty for none.
#[wasm_bindgen]
pub fn answer(ticket: u32, request: u32, clicks: Vec<f32>, before: Vec<f32>) {
    let (ticket, request) = (u64::from(ticket), u64::from(request));
    let started = now();
    let clicks: Vec<Click> = clicks.as_chunks::<3>().0.iter().map(|&[x, y, on]| Click { x, y, object: on > 0.5 }).collect();
    let before = (!before.is_empty()).then_some(before.as_slice());
    let result = MODELS.with(|m| m.borrow().answer(ticket, &clicks, before));
    post(&Reply::Answered { ticket, request, result: result.map(|a| (a, now() - started)) });
}

/// Brings the guess the page asks for (a [`crossing::UseData`]) to the
/// image's size, for the picking `ticket`.
#[wasm_bindgen]
pub fn use_guess(ticket: u32, asked: &[u8]) {
    let ticket = u64::from(ticket);
    let result = crossing::decode(asked).and_then(crate::work::picked);
    post(&Reply::Picked { ticket, result });
}

