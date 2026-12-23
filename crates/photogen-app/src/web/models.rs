//! The image models in a worker of their own beside the page
//! (`photogen-model-worker`, loaded by `models.js`), started only when a
//! model is first asked for: the models' runtime is a program of about
//! 21 MB that no one else downloads. The worker fetches the pinned model
//! files from Hugging Face after the screen has asked, checks each one's
//! SHA-256 and keeps it in the page's private file system (the origin's
//! own storage) for later visits. A run is stopped by ending the worker;
//! otherwise it is kept, with the models it has read, while the page is
//! open, so that picking again starts at once.
//!
//! The subject model is not offered here: in a browser it asks for more
//! memory at once than WebAssembly gives a page (see [`SUBJECT_TOO_BIG`]).

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui;
use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use photogen_core::raster::LinearImage;
use photogen_model_worker::crossing::{self, AnswerData, Reply, UseData};
use photogen_models::{Click, DEPTH, ModelFile, OBJECT_DECODER, OBJECT_ENCODER, SUBJECT, Step};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{Shared, js_error, log, now_s, window};
use crate::host::Event;
use crate::maps::{Made, MapJob, MapKind, ModelState, ModelUse};
use crate::pick::{PickJob, UsePick};

/// Why "Find" is not offered in a browser. Measured in headless Chrome on
/// 2026-12-11 (docs/findings.md): BiRefNet lite asks for 822 MB in one
/// piece while running and the program, already near WebAssembly's 4 GB,
/// cannot have it, on a small image as on a large one.
pub const SUBJECT_TOO_BIG: &str = "finding the subject is not available in a browser: its model needs more memory \
    at once than a browser gives a page. Pick… finds it from your clicks instead; or open a mask made by the \
    desktop app or `photogen mask`";

/// The folder of the page's private file system `models.js` keeps the model
/// files in, each under its file name.
const FOLDER: &str = "photogen-models";
/// Where a kept model file is said to be.
const KEPT_AT: &str = "this browser/models";

/// Every model file the page may ask for.
const FILES: [&ModelFile; 4] = [&DEPTH, &SUBJECT, &OBJECT_ENCODER, &OBJECT_DECODER];

#[wasm_bindgen(inline_js = r#"
export async function kept_model_files(folder, names, sizes) {
  try {
    const root = await navigator.storage.getDirectory();
    const dir = await root.getDirectoryHandle(folder);
    const kept = [];
    for (let i = 0; i < names.length; i++) {
      try {
        const file = await (await dir.getFileHandle(names[i])).getFile();
        if (file.size === sizes[i]) kept.push(names[i]);
      } catch {}
    }
    return kept;
  } catch {
    return [];
  }
}
"#)]
extern "C" {
    /// Which of the files `names`, of `sizes` bytes, the page keeps in its
    /// private file system's `folder`: their size is checked here, their
    /// digest when they are used.
    fn kept_model_files(folder: &str, names: Array, sizes: Array) -> js_sys::Promise;
}

/// A run that can be stopped, by its ticket.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Long {
    Map(u64, MapKind),
    See(u64),
}

/// The worker, and the handlers that hear from it.
struct Running {
    worker: web_sys::Worker,
    _heard: Closure<dyn FnMut(web_sys::MessageEvent)>,
    _failed: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}

/// The model worker, what it holds and what it has been asked.
#[derive(Default)]
pub(super) struct Models {
    running: Option<Running>,
    /// The image the worker holds.
    image: Option<std::sync::Weak<LinearImage>>,
    generation: u64,
    /// The files this page has without fetching, by file name.
    kept: HashSet<&'static str>,
    /// The run that can be stopped, going on now.
    long: Option<Long>,
    /// Clicks asked to be answered (ticket, request) and guesses asked to
    /// be used (ticket), not yet answered.
    asks: Vec<(u64, u64, f64)>,
    uses: Vec<u64>,
    /// Files picked from disk, being checked.
    taking: Vec<&'static str>,
    /// When the worker was asked its last run, for the console.
    asked: f64,
    /// The threads the worker's program runs on, once it has said, and
    /// why only one if so.
    threads: Option<(usize, Option<String>)>,
}

fn file_named(name: &str) -> Option<&'static ModelFile> {
    FILES.into_iter().find(|f| f.file_name == name)
}

fn set(object: &Object, key: &str, value: &JsValue) -> Result<(), String> {
    Reflect::set(object, &key.into(), value).map(|_| ()).map_err(js_error)
}

/// A model file as `models.js` reads it.
fn described(file: &ModelFile) -> Result<Object, String> {
    let object = Object::new();
    set(&object, "name", &file.name.into())?;
    set(&object, "url", &file.url().into())?;
    set(&object, "size", &(file.size as f64).into())?;
    set(&object, "sha256", &file.sha256.into())?;
    set(&object, "key", &file.file_name.into())?;
    Ok(object)
}

fn deliver(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, event: Event) {
    shared.borrow_mut().events.push(event);
    ctx.request_repaint();
}

/// Learns which model files this browser keeps from earlier visits.
pub(super) fn look_for_kept(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) {
    let (shared, ctx) = (Rc::downgrade(shared), ctx.clone());
    spawn_local(async move {
        let names: Array = FILES.iter().map(|f| JsValue::from(f.file_name)).collect();
        let sizes: Array = FILES.iter().map(|f| JsValue::from(f.size as f64)).collect();
        let Ok(found) = JsFuture::from(kept_model_files(FOLDER, names, sizes)).await else {
            return;
        };
        let found: Vec<&'static str> =
            Array::from(&found).iter().filter_map(|n| n.as_string()).filter_map(|n| file_named(&n)).map(|f| f.file_name).collect();
        if let Some(shared) = shared.upgrade() {
            log(&format!("model files kept by this browser: {}", if found.is_empty() { "none".into() } else { found.join(", ") }));
            shared.borrow_mut().models.kept.extend(found);
            ctx.request_repaint();
        }
    });
}

/// Whether the page is cross-origin isolated, so that its workers can
/// share memory and the models can run on threads.
fn isolated() -> bool {
    Reflect::get(&window(), &"crossOriginIsolated".into()).ok().and_then(|v| v.as_bool()) == Some(true)
        && Reflect::get(&js_sys::global(), &"SharedArrayBuffer".into()).is_ok_and(|v| v.is_function())
}

/// The threads to ask the model worker for: `threads=` in the page's
/// address, for measuring, or the rule's share of the processors the
/// browser reports; one where the page is not isolated.
fn threads_wanted() -> usize {
    let search = window().location().search().unwrap_or_default();
    let named = search.trim_start_matches('?').split('&').find_map(|pair| pair.strip_prefix("threads=")?.parse::<usize>().ok());
    let logical = Reflect::get(&window().navigator(), &"hardwareConcurrency".into()).ok().and_then(|v| v.as_f64()).unwrap_or(1.0);
    match isolated() {
        true => named.unwrap_or_else(|| photogen_model_worker::crossing::threads_for(logical as usize)).max(1),
        false => 1,
    }
}

/// What the "Make" and "Pick…" buttons add to their hover here: how many
/// threads the models run on, and why only one if so.
pub(super) fn note(shared: &Rc<RefCell<Shared>>) -> String {
    let started = shared.borrow().models.threads.clone();
    let (threads, why) = match started {
        _ if !isolated() => (1, Some("the page is not cross-origin isolated (served without its headers)".to_string())),
        Some(ran) => ran,
        None => (threads_wanted(), None),
    };
    match (threads, why) {
        (1, Some(why)) => format!("In this browser the models run on one thread, three to five times slower than on several: {why}"),
        (1, None) => "In this browser the models run on one thread".into(),
        (n, _) => format!("In this browser the models run on {n} threads"),
    }
}

/// Why `model_use` cannot run in this page, if it cannot.
pub(super) fn why_not(model_use: ModelUse) -> Option<String> {
    match model_use {
        ModelUse::Map(MapKind::Subject) => Some(SUBJECT_TOO_BIG.into()),
        ModelUse::Map(MapKind::Depth) | ModelUse::Pick => None,
    }
}

pub(super) fn state(shared: &Rc<RefCell<Shared>>, model: &'static ModelFile) -> ModelState {
    let cached = shared.borrow().models.kept.contains(model.file_name);
    ModelState { model, path: Some(format!("{KEPT_AT}/{}", model.file_name).into()), cached }
}

/// The worker, started if none is running.
fn worker(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) -> Result<web_sys::Worker, String> {
    if let Some(running) = &shared.borrow().models.running {
        return Ok(running.worker.clone());
    }
    let options = web_sys::WorkerOptions::new();
    options.set_type(web_sys::WorkerType::Module);
    let threads = threads_wanted();
    let worker = web_sys::Worker::new_with_options(&format!("models.js?threads={threads}"), &options)
        .map_err(|e| format!("the model worker could not be started ({})", js_error(e)))?;
    let (weak, heard_ctx) = (Rc::downgrade(shared), ctx.clone());
    let heard = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
        if let Some(shared) = weak.upgrade() {
            heard(&shared, &heard_ctx, event.data());
        }
    });
    let (weak, failed_ctx) = (Rc::downgrade(shared), ctx.clone());
    let failed = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let message = Reflect::get(&event, &"message".into()).ok().and_then(|m| m.as_string());
        if let Some(shared) = weak.upgrade() {
            ended(&shared, &failed_ctx, &message.unwrap_or_else(|| "its program could not be loaded".into()));
        }
    });
    worker.set_onmessage(Some(heard.as_ref().unchecked_ref()));
    worker.set_onerror(Some(failed.as_ref().unchecked_ref()));
    log("started the model worker");
    shared.borrow_mut().models.running = Some(Running { worker: worker.clone(), _heard: heard, _failed: failed });
    Ok(worker)
}

/// A run's message: its task and ticket, and the model it needs, if any.
fn run_message(task: &str, ticket: u64, model: Option<(&str, &[&ModelFile])>) -> Result<Object, String> {
    let message = Object::new();
    set(&message, "kind", &"run".into())?;
    set(&message, "task", &task.into())?;
    set(&message, "ticket", &(ticket as f64).into())?;
    if let Some((name, files)) = model {
        set(&message, "model", &name.into())?;
        let described: Array = files.iter().map(|f| described(f).map(JsValue::from)).collect::<Result<_, _>>()?;
        set(&message, "files", &described)?;
    }
    Ok(message)
}

fn crop_value(crop: Option<[f64; 4]>) -> JsValue {
    crop.map_or(JsValue::NULL, |c| c.iter().map(|&v| JsValue::from(v)).collect::<Array>().into())
}

/// Hands the worker `image` unless it holds it already: its pixels are
/// handed over, not copied as text.
fn hold(shared: &Rc<RefCell<Shared>>, worker: &web_sys::Worker, image: &Arc<LinearImage>, task: &str, ticket: u64) -> Result<(), String> {
    let mut guard = shared.borrow_mut();
    let models = &mut guard.models;
    if models.image.as_ref().and_then(std::sync::Weak::upgrade).is_some_and(|held| Arc::ptr_eq(&held, image)) {
        return Ok(());
    }
    models.generation += 1;
    let message = Object::new();
    set(&message, "kind", &"image".into())?;
    set(&message, "task", &task.into())?;
    set(&message, "ticket", &(ticket as f64).into())?;
    set(&message, "generation", &(models.generation as f64).into())?;
    set(&message, "width", &(image.width as f64).into())?;
    set(&message, "height", &(image.height as f64).into())?;
    let pixels = Float32Array::from(image.pixels.as_flattened());
    set(&message, "pixels", &pixels)?;
    worker.post_message_with_transfer(&message, &Array::of1(&pixels.buffer())).map_err(js_error)?;
    models.image = Some(Arc::downgrade(image));
    Ok(())
}

/// Starts making a depth map; a subject mask is not made here.
pub(super) fn make_map(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, job: MapJob) {
    let ticket = job.ticket;
    let sent = (|| {
        if let Some(why) = why_not(ModelUse::Map(job.kind)) {
            return Err(why);
        }
        let worker = worker(shared, ctx)?;
        hold(shared, &worker, &job.image, "depth", ticket)?;
        let message = run_message("depth", ticket, Some(("depth", &[&DEPTH])))?;
        worker.post_message(&message).map_err(js_error)
    })();
    match sent {
        Ok(()) => {
            let mut guard = shared.borrow_mut();
            guard.models.long = Some(Long::Map(ticket, job.kind));
            guard.models.asked = now_s();
        }
        Err(e) => deliver(shared, ctx, Event::MapMade { ticket, result: Err(e) }),
    }
}

/// Has the click model see the photo within the crop.
pub(super) fn see(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, job: PickJob) {
    let ticket = job.ticket;
    let sent = (|| {
        let worker = worker(shared, ctx)?;
        hold(shared, &worker, &job.image, "see", ticket)?;
        let message = run_message("see", ticket, Some(("objects", &[&OBJECT_ENCODER, &OBJECT_DECODER])))?;
        set(&message, "crop", &crop_value(job.crop))?;
        worker.post_message(&message).map_err(js_error)
    })();
    match sent {
        Ok(()) => {
            let mut guard = shared.borrow_mut();
            guard.models.long = Some(Long::See(ticket));
            guard.models.asked = now_s();
        }
        Err(e) => deliver(shared, ctx, Event::PickSeen { ticket, result: Err(e) }),
    }
}

/// Asks the worker to answer clicks on the photo it saw, starting from
/// the mask `before` if there is one.
pub(super) fn answer_clicks(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, ticket: u64, request: u64, clicks: Vec<Click>, before: Option<Vec<f32>>) {
    let sent = (|| {
        let worker = shared.borrow().models.running.as_ref().map(|r| r.worker.clone()).ok_or("The model no longer has the photo. Pick again.")?;
        let message = run_message("answer", ticket, None)?;
        set(&message, "request", &(request as f64).into())?;
        let values: Vec<f32> = clicks.iter().flat_map(|c| [c.x, c.y, if c.object { 1.0 } else { 0.0 }]).collect();
        set(&message, "clicks", &Float32Array::from(values.as_slice()))?;
        // No values for no mask.
        set(&message, "before", &Float32Array::from(before.as_deref().unwrap_or(&[])))?;
        worker.post_message(&message).map_err(js_error)
    })();
    match sent {
        Ok(()) => shared.borrow_mut().models.asks.push((ticket, request, now_s())),
        Err(e) => deliver(shared, ctx, Event::PickAnswered { ticket, request, result: Err(e) }),
    }
}

/// Asks the worker to bring a picked guess to the image's size.
pub(super) fn use_guess(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, pick: UsePick) {
    let ticket = pick.ticket;
    let sent = (|| {
        let worker = worker(shared, ctx)?;
        let asked = UseData { answer: AnswerData::of(&pick.answer), guess: pick.guess, rect: pick.rect, width: pick.width, height: pick.height };
        let message = run_message("use", ticket, None)?;
        let bytes = Uint8Array::from(crossing::encode(&asked).as_slice());
        set(&message, "bytes", &bytes)?;
        worker.post_message_with_transfer(&message, &Array::of1(&bytes.buffer())).map_err(js_error)
    })();
    match sent {
        Ok(()) => {
            let mut guard = shared.borrow_mut();
            guard.models.uses.push(ticket);
            guard.models.asked = now_s();
        }
        Err(e) => deliver(shared, ctx, Event::PickMade { ticket, result: Err(e) }),
    }
}

/// Stops the run with `ticket` by ending the worker, which takes the models
/// it read with it.
pub(super) fn stop(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, ticket: u64) {
    let long = shared.borrow().models.long;
    let event = match long {
        Some(Long::Map(t, _)) if t == ticket => Event::MapStopped { ticket },
        Some(Long::See(t)) if t == ticket => Event::PickStopped { ticket },
        _ => return,
    };
    end(shared, ctx, None);
    log(&format!("stopped model run {ticket} by ending the model worker"));
    deliver(shared, ctx, event);
}

/// Asks the user for a downloaded copy of `model`'s file, and hands it to
/// the worker to check and keep.
pub(super) fn take_file(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, model: &'static ModelFile) {
    let Some(input) = window().document().and_then(|d| d.create_element("input").ok()) else {
        return;
    };
    let input: web_sys::HtmlInputElement = input.unchecked_into();
    input.set_type("file");
    input.set_accept(".onnx");
    let (weak, ctx, chosen) = (Rc::downgrade(shared), ctx.clone(), input.clone());
    let changed = Closure::once_into_js(move || {
        let Some(file) = chosen.files().and_then(|files| files.get(0)) else {
            return;
        };
        spawn_local(async move {
            let Some(shared) = weak.upgrade() else {
                return;
            };
            let sent = async {
                let buffer = JsFuture::from(file.array_buffer()).await.map_err(js_error)?;
                let worker = worker(&shared, &ctx)?;
                let message = Object::new();
                set(&message, "kind", &"store".into())?;
                set(&message, "file", &described(model)?.into())?;
                set(&message, "bytes", &buffer)?;
                worker.post_message_with_transfer(&message, &Array::of1(&buffer)).map_err(js_error)
            };
            match sent.await {
                Ok(()) => shared.borrow_mut().models.taking.push(model.file_name),
                Err(e) => deliver(&shared, &ctx, Event::Failed(format!("Could not use {}: {e}", file.name()))),
            }
        });
    });
    input.set_onchange(Some(changed.unchecked_ref()));
    input.click();
}

/// Ends the worker, failing what it had in hand with `why`, if given.
fn end(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, why: Option<&str>) {
    let mut guard = shared.borrow_mut();
    let models = &mut guard.models;
    models.running = None;
    models.image = None;
    let long = models.long.take();
    let asks = std::mem::take(&mut models.asks);
    let uses = std::mem::take(&mut models.uses);
    let taking = std::mem::take(&mut models.taking);
    drop(guard);
    let Some(why) = why else {
        return;
    };
    let why = format!("the model worker failed: {why}");
    match long {
        Some(Long::Map(ticket, _)) => deliver(shared, ctx, Event::MapMade { ticket, result: Err(why.clone()) }),
        Some(Long::See(ticket)) => deliver(shared, ctx, Event::PickSeen { ticket, result: Err(why.clone()) }),
        None => {}
    }
    for (ticket, request, _) in asks {
        deliver(shared, ctx, Event::PickAnswered { ticket, request, result: Err(why.clone()) });
    }
    for ticket in uses {
        deliver(shared, ctx, Event::PickMade { ticket, result: Err(why.clone()) });
    }
    if !taking.is_empty() {
        deliver(shared, ctx, Event::Failed(why));
    }
}

/// The worker could not go on: what it had in hand fails, and the next
/// request starts a fresh one.
fn ended(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, why: &str) {
    log(&format!("the model worker failed: {why}"));
    end(shared, ctx, Some(why));
}

fn number(data: &JsValue, key: &str) -> Option<f64> {
    Reflect::get(data, &key.into()).ok().and_then(|v| v.as_f64())
}

fn text(data: &JsValue, key: &str) -> Option<String> {
    Reflect::get(data, &key.into()).ok().and_then(|v| v.as_string())
}

/// What the worker said.
fn heard(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, data: JsValue) {
    if let Ok(bytes) = Reflect::get(&data, &"bytes".into()).and_then(|b| b.dyn_into::<Uint8Array>()) {
        return match crossing::decode::<Reply>(&bytes.to_vec()) {
            Ok(reply) => replied(shared, ctx, reply),
            Err(e) => log(&e),
        };
    }
    if Reflect::get(&data, &"ready".into()).ok().and_then(|r| r.as_bool()) == Some(true) {
        let threads = number(&data, "threads").map_or(1, |t| t as usize);
        let why = text(&data, "why");
        match &why {
            Some(why) => log(&format!("the model worker is ready, on one thread: {why}")),
            None => log(&format!("the model worker is ready, on {threads} thread{}", if threads == 1 { "" } else { "s" })),
        }
        shared.borrow_mut().models.threads = Some((threads, why));
        return ctx.request_repaint();
    }
    if let Some(why) = text(&data, "failed") {
        return ended(shared, ctx, &format!("its program could not be loaded ({why})"));
    }
    if let Ok(kept) = Reflect::get(&data, &"kept".into()).and_then(|k| k.dyn_into::<Array>()) {
        let found: Vec<&'static str> = kept.iter().filter_map(|n| n.as_string()).filter_map(|n| file_named(&n)).map(|f| f.file_name).collect();
        shared.borrow_mut().models.kept.extend(found);
        return ctx.request_repaint();
    }
    if let Some(key) = text(&data, "stored") {
        let Some(file) = file_named(&key) else {
            return;
        };
        shared.borrow_mut().models.taking.retain(|&t| t != file.file_name);
        let event = match text(&data, "error") {
            Some(e) => Event::Failed(format!("Could not use {}: {e}", file.name)),
            None => {
                shared.borrow_mut().models.kept.insert(file.file_name);
                Event::Note(format!("Checked {} and kept it in this browser.", file.name))
            }
        };
        return deliver(shared, ctx, event);
    }
    if let Some(generation) = number(&data, "held") {
        return log(&format!("the model worker holds image {generation}"));
    }
    let Some(ticket) = number(&data, "ticket").map(|t| t as u64) else {
        return log("the model worker said something the page does not understand");
    };
    if let Some(memory) = number(&data, "memory") {
        let task = text(&data, "task").unwrap_or_default();
        return log(&format!("model worker: {task} for {ticket} done; it holds {:.0} MB", memory / 1e6));
    }
    if let Some(warning) = text(&data, "warning") {
        return deliver(shared, ctx, Event::Note(capitalize_first(&warning)));
    }
    let step = if text(&data, "checking").is_some() {
        Some(Step::Checking)
    } else {
        number(&data, "fetched").zip(number(&data, "total")).map(|(done, total)| Step::Fetching { done: done as u64, total: total as u64 })
    };
    if let Some(step) = step {
        return stepped(shared, ctx, ticket, step);
    }
    if let Some(error) = text(&data, "error") {
        let broken = error.starts_with("the model failed inside the browser");
        let request = number(&data, "request").map(|r| r as u64);
        failed_run(shared, ctx, ticket, text(&data, "task").as_deref(), request, error);
        if broken {
            // The program cannot be trusted after such a failure.
            end(shared, ctx, None);
        }
    }
}

fn capitalize_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn stepped(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, ticket: u64, step: Step) {
    let long = shared.borrow().models.long;
    match long {
        Some(Long::Map(t, _)) if t == ticket => deliver(shared, ctx, Event::MapStep { ticket, step }),
        Some(Long::See(t)) if t == ticket => deliver(shared, ctx, Event::PickStep { ticket, step }),
        _ => {}
    }
}

/// A run that failed before the program could answer it.
fn failed_run(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, ticket: u64, task: Option<&str>, request: Option<u64>, error: String) {
    log(&format!("model run {ticket} failed: {error}"));
    let mut guard = shared.borrow_mut();
    let models = &mut guard.models;
    let event = match (task, request) {
        (Some("answer"), Some(request)) => {
            models.asks.retain(|&(t, r, _)| (t, r) != (ticket, request));
            Event::PickAnswered { ticket, request, result: Err(error) }
        }
        (Some("use"), _) => {
            models.uses.retain(|&u| u != ticket);
            Event::PickMade { ticket, result: Err(error) }
        }
        _ => match models.long.take_if(|l| matches!(l, Long::Map(t, _) | Long::See(t) if *t == ticket)) {
            Some(Long::Map(..)) => Event::MapMade { ticket, result: Err(error) },
            Some(Long::See(_)) => Event::PickSeen { ticket, result: Err(error) },
            None => return,
        },
    };
    drop(guard);
    deliver(shared, ctx, event);
}

/// What the program answered.
fn replied(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, reply: Reply) {
    let mut guard = shared.borrow_mut();
    let models = &mut guard.models;
    let since = now_s() - models.asked;
    let event = match reply {
        Reply::Step { ticket, step } => {
            drop(guard);
            return stepped(shared, ctx, ticket, step.into());
        }
        Reply::Made { ticket, result } => {
            let Some(Long::Map(_, kind)) = models.long.take_if(|l| *l == Long::Map(ticket, MapKind::Depth) || *l == Long::Map(ticket, MapKind::Subject))
            else {
                return;
            };
            if let Ok((_, seconds)) = &result {
                log(&format!("{} made in {seconds:.2} s in the model worker, {since:.2} s from asking", kind.noun()));
            }
            let made = result.and_then(|(map, seconds)| {
                let made = match kind {
                    MapKind::Depth => Made::Depth(map.into_depth()?),
                    MapKind::Subject => Made::Mask(map.into_mask()?),
                };
                Ok((made, seconds))
            });
            Event::MapMade { ticket, result: made }
        }
        Reply::Seen { ticket, result } => {
            if models.long.take_if(|l| *l == Long::See(ticket)).is_none() {
                return;
            }
            if let Ok(seconds) = &result {
                log(&format!("photo seen for picking in {seconds:.2} s in the model worker, {since:.2} s from asking"));
            }
            Event::PickSeen { ticket, result }
        }
        Reply::Answered { ticket, request, result } => {
            if let Some(&(_, _, asked)) = models.asks.iter().find(|&&(t, r, _)| (t, r) == (ticket, request))
                && let Ok((_, seconds)) = &result
            {
                log(&format!("clicks answered in {seconds:.3} s in the model worker, {:.3} s from asking", now_s() - asked));
            }
            models.asks.retain(|&(t, r, _)| (t, r) != (ticket, request));
            Event::PickAnswered { ticket, request, result: result.map(|(data, seconds)| (data.into_answer(), seconds)) }
        }
        Reply::Picked { ticket, result } => {
            log(&format!("the picked guess brought to the photo's size, {since:.2} s from asking"));
            models.uses.retain(|&u| u != ticket);
            Event::PickMade { ticket, result: result.and_then(crossing::Map::into_mask) }
        }
    };
    drop(guard);
    deliver(shared, ctx, event);
}
