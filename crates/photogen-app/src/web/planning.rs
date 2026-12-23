//! Planning, ranking and exporting in a worker beside the page, so the page
//! stays live while they run. The worker is started when first needed,
//! given the image and maps once, and asked for plans by their filaments
//! and settings (see [`crate::crossing`]). Stopping a plan ends the worker,
//! as a worker busy with one long call cannot read a message, and the next
//! request starts a fresh one; what else it had in hand is asked again of
//! the fresh one. Where no worker can be started (a page opened as a file,
//! an old browser) the work is done on the page's own thread, as before.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui;
use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use photogen_core::cutout::SubjectMask;
use photogen_core::job::Maps;
use photogen_core::raster::LinearImage;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use super::{Shared, download, fingerprint, log, now_s, pause, spawn_task};
use crate::crossing::{self, Again, ExportedFile, MapsData, PlanRequest, RankRequest, Reply};
use crate::host::{Event, ExportReport, ExportRequest, Job, Outcome, Printed, ended};
use crate::suggestions::SuggestJob;

/// Plans kept for exporting again after the worker that made them ended.
const RECENT_PLANS: usize = 4;

/// Work the screen asks for.
pub(super) enum Work {
    Plan(Job),
    Rank(SuggestJob),
    /// An export, and the name of the file to hand the user.
    Export(ExportRequest, String),
}

impl Work {
    fn is_plan(&self, ticket: u64) -> bool {
        matches!(self, Work::Plan(job) if job.ticket == ticket)
    }
}

pub(super) enum State {
    /// None running: one is started for the next request.
    Idle,
    /// Loading its program; messages wait for it.
    Starting(Running),
    Ready(Running),
    /// None can be started here, for the reason given.
    Unavailable(String),
}

/// A worker, and the handlers that hear from it.
pub(super) struct Running {
    worker: web_sys::Worker,
    _heard: Closure<dyn FnMut(web_sys::MessageEvent)>,
    _failed: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}

/// What the image and maps the worker holds are.
enum HeldMaps {
    Plan(Arc<Maps>),
    /// Only the mask a ranking is judged by.
    Ranking(Option<SubjectMask>),
}

/// The worker, what it holds and what it has been asked.
pub(super) struct Helper {
    pub(super) state: State,
    /// Numbers the image and maps are held under.
    generation: u64,
    image: Option<(u64, Arc<LinearImage>)>,
    maps: Option<(u64, HeldMaps)>,
    /// Asked of the worker and not yet answered, oldest first, with when
    /// each was asked.
    pending: Vec<(Work, f64)>,
    /// The plan the worker keeps, by its ticket.
    kept: Option<u64>,
    /// The latest plans asked, to make again for an export.
    recent: VecDeque<Job>,
}

impl Helper {
    pub(super) fn new() -> Self {
        Self {
            state: State::Idle,
            generation: 0,
            image: None,
            maps: None,
            pending: Vec::new(),
            kept: None,
            recent: VecDeque::new(),
        }
    }

    fn worker(&self) -> Option<&web_sys::Worker> {
        match &self.state {
            State::Starting(running) | State::Ready(running) => Some(&running.worker),
            _ => None,
        }
    }

    /// Forgets the worker and all it held; returns what it had in hand.
    fn end(&mut self) -> Vec<(Work, f64)> {
        self.state = State::Idle;
        (self.image, self.maps, self.kept) = (None, None, None);
        std::mem::take(&mut self.pending)
    }
}

/// Starts a worker, or says why none can be started.
fn start(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) -> State {
    let options = web_sys::WorkerOptions::new();
    options.set_type(web_sys::WorkerType::Module);
    let worker = match web_sys::Worker::new_with_options("worker.js", &options) {
        Ok(worker) => worker,
        Err(e) => return State::Unavailable(format!("no worker could be started ({})", super::js_error(e))),
    };
    let (weak, ctx_heard) = (Rc::downgrade(shared), ctx.clone());
    let heard = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
        if let Some(shared) = weak.upgrade() {
            heard(&shared, &ctx_heard, event.data());
        }
    });
    let (weak, ctx_failed) = (Rc::downgrade(shared), ctx.clone());
    // A worker whose program cannot be loaded says so with a bare event,
    // not an error event with a message.
    let failed = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        let message = Reflect::get(&event, &"message".into()).ok().and_then(|m| m.as_string());
        if let Some(shared) = weak.upgrade() {
            failed(&shared, &ctx_failed, message.unwrap_or_else(|| "its program could not be loaded".into()));
        }
    });
    worker.set_onmessage(Some(heard.as_ref().unchecked_ref()));
    worker.set_onerror(Some(failed.as_ref().unchecked_ref()));
    log("started the planning worker");
    State::Starting(Running { worker, _heard: heard, _failed: failed })
}

/// Hands `work` to the worker, starting one if none is running, or does it
/// on the page where there can be none.
pub(super) fn hand_over(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, work: Work) {
    if matches!(shared.borrow().helper.state, State::Idle) {
        let state = start(shared, ctx);
        shared.borrow_mut().helper.state = state;
    }
    let mut guard = shared.borrow_mut();
    let helper = &mut guard.helper;
    if let Work::Plan(job) = &work {
        helper.recent.push_back(job.clone());
        if helper.recent.len() > RECENT_PLANS {
            helper.recent.pop_front();
        }
    }
    if matches!(helper.state, State::Unavailable(_)) {
        drop(guard);
        return here(shared, ctx, work);
    }
    match post_work(helper, &work) {
        Ok(()) => helper.pending.push((work, now_s())),
        Err(e) => {
            drop(guard);
            answer(shared, ctx, failure(&work, format!("handing the work to the planning worker: {e}")));
        }
    }
}

/// Posts what `work` asks to the worker, with the image and maps it needs
/// if the worker does not hold them.
fn post_work(helper: &mut Helper, work: &Work) -> Result<(), String> {
    match work {
        Work::Plan(job) => {
            let (image, maps) = (hold_image(helper, &job.image)?, hold_maps(helper, &job.maps)?);
            let plan = PlanRequest { set: job.set.clone(), settings: job.settings.clone() };
            post(helper, "plan", job.ticket, &[("image", image), ("maps", maps)], Some(crossing::encode(&plan)))
        }
        Work::Rank(job) => {
            let image = hold_image(helper, &job.image)?;
            let maps = match &job.options.keep {
                Some(keep) => hold_mask(helper, keep, job)?,
                None => 0,
            };
            let rank = RankRequest::of(job);
            post(helper, "rank", job.ticket, &[("image", image), ("maps", maps)], Some(crossing::encode(&rank)))
        }
        Work::Export(request, _) => {
            // Kept by the worker, or made again from what was asked of it.
            let again = match helper.kept == Some(request.ticket) {
                true => None,
                false => {
                    let job = helper.recent.iter().find(|j| j.ticket == request.ticket).cloned();
                    let job = job.ok_or("The plan is no longer available. Change a setting to plan it again.")?;
                    let (image, maps) = (hold_image(helper, &job.image)?, hold_maps(helper, &job.maps)?);
                    let plan = PlanRequest { set: job.set, settings: job.settings };
                    Some(crossing::encode(&Again { image, maps, plan }))
                }
            };
            let message = message("export", request.ticket, &[])?;
            Reflect::set(&message, &"title".into(), &request.title.as_str().into()).map_err(super::js_error)?;
            Reflect::set(&message, &"framed".into(), &request.framed.into()).map_err(super::js_error)?;
            send(helper, &message, again)
        }
    }
}

fn message(kind: &str, ticket: u64, numbers: &[(&str, u64)]) -> Result<Object, String> {
    let message = Object::new();
    Reflect::set(&message, &"kind".into(), &kind.into()).map_err(super::js_error)?;
    Reflect::set(&message, &"ticket".into(), &(ticket as f64).into()).map_err(super::js_error)?;
    for (name, number) in numbers {
        Reflect::set(&message, &(*name).into(), &(*number as f64).into()).map_err(super::js_error)?;
    }
    Ok(message)
}

fn post(helper: &Helper, kind: &str, ticket: u64, numbers: &[(&str, u64)], bytes: Option<Vec<u8>>) -> Result<(), String> {
    send(helper, &message(kind, ticket, numbers)?, bytes)
}

/// Posts `message` with `bytes` handed over rather than copied.
fn send(helper: &Helper, message: &Object, bytes: Option<Vec<u8>>) -> Result<(), String> {
    let worker = helper.worker().ok_or("no worker is running")?;
    let transfer = Array::new();
    if let Some(bytes) = bytes {
        let array = Uint8Array::from(bytes.as_slice());
        Reflect::set(message, &"bytes".into(), &array).map_err(super::js_error)?;
        transfer.push(&array.buffer());
    }
    worker.post_message_with_transfer(message, &transfer).map_err(super::js_error)
}

/// The number the worker holds `image` under, handing it over first if it
/// does not hold it: its pixels are handed over, not copied as text.
fn hold_image(helper: &mut Helper, image: &Arc<LinearImage>) -> Result<u64, String> {
    if let Some((generation, held)) = &helper.image
        && Arc::ptr_eq(held, image)
    {
        return Ok(*generation);
    }
    let started = now_s();
    helper.generation += 1;
    let generation = helper.generation;
    let message = message("image", 0, &[("generation", generation), ("width", image.width as u64), ("height", image.height as u64)])?;
    let pixels = Float32Array::from(image.pixels.as_flattened());
    Reflect::set(&message, &"pixels".into(), &pixels).map_err(super::js_error)?;
    let worker = helper.worker().ok_or("no worker is running")?;
    worker.post_message_with_transfer(&message, &Array::of1(&pixels.buffer())).map_err(super::js_error)?;
    log(&format!(
        "handed the image ({} x {} px, {:.0} MB) to the planning worker in {:.2} s",
        image.width,
        image.height,
        (image.pixels.len() * 12) as f64 / 1e6,
        now_s() - started
    ));
    helper.image = Some((generation, image.clone()));
    Ok(generation)
}

fn post_maps(helper: &mut Helper, maps: &MapsData, held: HeldMaps) -> Result<u64, String> {
    helper.generation += 1;
    let generation = helper.generation;
    post(helper, "maps", 0, &[("generation", generation)], Some(crossing::encode(maps)))?;
    helper.maps = Some((generation, held));
    Ok(generation)
}

fn hold_maps(helper: &mut Helper, maps: &Arc<Maps>) -> Result<u64, String> {
    match &helper.maps {
        Some((generation, HeldMaps::Plan(held))) if Arc::ptr_eq(held, maps) => Ok(*generation),
        _ => post_maps(helper, &MapsData::of(maps), HeldMaps::Plan(maps.clone())),
    }
}

/// The number the worker holds the mask a ranking is judged by under.
fn hold_mask(helper: &mut Helper, keep: &SubjectMask, job: &SuggestJob) -> Result<u64, String> {
    match &helper.maps {
        Some((generation, HeldMaps::Plan(held))) if held.keep.as_ref() == Some(keep) => Ok(*generation),
        Some((generation, HeldMaps::Ranking(Some(held)))) if held == keep => Ok(*generation),
        _ => post_maps(helper, &crossing::ranking_mask(job), HeldMaps::Ranking(Some(keep.clone()))),
    }
}

/// Stops the plan with `ticket`: the worker is ended, and anything else it
/// had in hand is asked of a fresh one.
pub(super) fn stop(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, ticket: u64) {
    let mut guard = shared.borrow_mut();
    if matches!(guard.helper.state, State::Unavailable(_)) {
        // On the page a plan cannot be stopped once begun, only before.
        guard.stopped.insert(ticket);
        return;
    }
    if !guard.helper.pending.iter().any(|(work, _)| work.is_plan(ticket)) {
        return;
    }
    let started = now_s();
    let pending = guard.helper.end();
    drop(guard);
    log(&format!("stopped plan {ticket} by ending the planning worker"));
    for (work, _) in pending {
        if work.is_plan(ticket) {
            answer(shared, ctx, Event::Stopped { ticket });
        } else {
            hand_over(shared, ctx, work);
        }
    }
    log(&format!("stopping took {:.3} s on the page", now_s() - started));
}

/// What the worker said.
fn heard(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, data: JsValue) {
    if Reflect::get(&data, &"ready".into()).ok().and_then(|r| r.as_bool()) == Some(true) {
        let mut guard = shared.borrow_mut();
        if let State::Starting(running) = std::mem::replace(&mut guard.helper.state, State::Idle) {
            guard.helper.state = State::Ready(running);
            log("the planning worker is ready");
        }
        return;
    }
    if let Some(why) = Reflect::get(&data, &"failed".into()).ok().and_then(|f| f.as_string()) {
        return failed(shared, ctx, why);
    }
    let Ok(bytes) = Reflect::get(&data, &"bytes".into()).and_then(|b| b.dyn_into::<Uint8Array>()) else {
        return log("the planning worker said something the page does not understand");
    };
    let started = now_s();
    let size = bytes.length();
    let reply: Reply = match crossing::decode(&bytes.to_vec()) {
        Ok(reply) => reply,
        Err(e) => return log(&e),
    };
    let reading = now_s() - started;
    let ticket = match &reply {
        Reply::Held { generation, seconds } => {
            return log(&format!("the planning worker took in what was sent as {generation} in {seconds:.2} s"));
        }
        Reply::Stage { ticket, stage } => {
            log(&format!("plan {ticket}: {}", crate::schedule::stage_words(*stage)));
            return answer(shared, ctx, Event::Stage { ticket: *ticket, stage: *stage });
        }
        Reply::Planned { ticket, .. } | Reply::Exported { ticket, .. } | Reply::Ranked { ticket, .. } => *ticket,
    };
    let mut guard = shared.borrow_mut();
    let helper = &mut guard.helper;
    let answers = |work: &Work| match (&reply, work) {
        (Reply::Planned { .. }, Work::Plan(job)) => job.ticket == ticket,
        (Reply::Ranked { .. }, Work::Rank(job)) => job.ticket == ticket,
        (Reply::Exported { .. }, Work::Export(request, _)) => request.ticket == ticket,
        _ => false,
    };
    let Some(at) = helper.pending.iter().position(|(work, _)| answers(work)) else {
        return;
    };
    let (work, asked) = helper.pending.remove(at);
    let round_trip = now_s() - asked;
    let event = match (reply, work) {
        (Reply::Planned { seconds, result, .. }, Work::Plan(job)) => {
            if result.is_ok() {
                helper.kept = Some(ticket);
            }
            log(&format!(
                "plan {ticket}: {seconds:.2} s in the worker, {round_trip:.2} s from asking to answer; \
                 its summary ({:.1} MB) read in {reading:.2} s",
                f64::from(size) / 1e6
            ));
            let outcome = result.map(|summary| {
                log(&format!("planned: {}", summary.report.headline));
                log(&summary.report.lines().join("\n"));
                Box::new(Outcome { summary: *summary, set: job.set, seconds: round_trip, planned: None, rear_lit: None })
            });
            Event::Planned { ticket, result: outcome }
        }
        (Reply::Ranked { seconds, result, .. }, Work::Rank(_)) => {
            log(&format!("ranked filament sets in {seconds:.2} s in the worker, {round_trip:.2} s from asking to answer"));
            Event::Suggested { ticket, result, seconds: round_trip }
        }
        (Reply::Exported { result, .. }, Work::Export(request, name)) => {
            // A plan made again for exporting is the one the worker keeps.
            if result.is_ok() {
                helper.kept = Some(ticket);
            }
            exported(&name, &request, result)
        }
        _ => return,
    };
    drop(guard);
    answer(shared, ctx, event);
}

/// The worker failed: before it was ready, there will be none here, and
/// what it had in hand is done on the page; once working, what it had in
/// hand fails, and the next request starts a fresh one.
fn failed(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, why: String) {
    let mut guard = shared.borrow_mut();
    let starting = matches!(guard.helper.state, State::Starting(_));
    let pending = guard.helper.end();
    if starting {
        guard.helper.state = State::Unavailable(format!("the planning worker could not start ({why})"));
    }
    drop(guard);
    log(&format!("the planning worker failed: {why}"));
    for (work, _) in pending {
        match starting {
            true => here(shared, ctx, work),
            false => answer(shared, ctx, failure(&work, format!("the planning worker failed: {why}"))),
        }
    }
}

fn answer(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, event: Event) {
    shared.borrow_mut().events.push(event);
    ctx.request_repaint();
}

/// The screen's answer when `work` could not be done.
fn failure(work: &Work, error: String) -> Event {
    match work {
        Work::Plan(job) => Event::Planned { ticket: job.ticket, result: Err(error) },
        Work::Rank(job) => Event::Suggested { ticket: job.ticket, result: Err(error), seconds: 0.0 },
        Work::Export(..) => Event::Exported(Err(error)),
    }
}

/// An exported file handed to the user as a download, with the project it
/// was planned from kept in it.
fn exported(name: &str, request: &ExportRequest, result: Result<ExportedFile, String>) -> Event {
    let kept = result.and_then(|mut file| {
        file.threemf = request.with_project(std::mem::take(&mut file.threemf))?;
        Ok(file)
    });
    let file = match kept {
        Ok(file) => file,
        Err(e) => return Event::Exported(Err(e)),
    };
    let bytes = &file.threemf;
    log(&format!("exported {name}: {} bytes, FNV-1a {:016x}", bytes.len(), fingerprint(bytes)));
    if let Err(e) = download(name, bytes, "model/3mf") {
        return Event::Exported(Err(e));
    }
    // A print that pauses comes with the sheet of its filament changes, a
    // second download beside the 3MF, as the desktop writes it beside the
    // file; the export's window shows it too, should the browser hold the
    // second download back.
    let sheet = file.sheet.map(|text| {
        let beside = photogen_io::sheet_path(std::path::Path::new(name));
        let sheet_name = beside.file_name().map_or_else(|| "swaps.txt".into(), |n| n.to_string_lossy().into_owned());
        let said = match download(&sheet_name, text.as_bytes(), "text/plain") {
            Ok(()) => format!("{sheet_name} (downloaded)"),
            Err(e) => format!("{sheet_name} (not downloaded: {e})"),
        };
        (text, said.into())
    });
    Event::Exported(Ok(ExportReport {
        size_mm: file.size_mm,
        megabytes: bytes.len() as f64 / 1e6,
        path: format!("{name} (downloaded)").into(),
        preview: None,
        description: None,
        project: request.project.is_some(),
        sheet,
    }))
}

/// Does `work` on the page's own thread, which holds the page until it is
/// done: "Planning…" is drawn first, but no stage after it.
fn here(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, work: Work) {
    let task_shared = shared.clone();
    spawn_task(shared, ctx, async move {
        pause().await;
        let started = now_s();
        Some(match work {
            Work::Plan(job) => {
                if task_shared.borrow_mut().stopped.remove(&job.ticket) {
                    return Some(Event::Stopped { ticket: job.ticket });
                }
                let result = Outcome::plan(&job, &photogen_core::watch::unwatched).map(|mut outcome| {
                    outcome.seconds = now_s() - started;
                    log(&format!("planned on the page in {:.2} s: {}", outcome.seconds, outcome.summary.report.headline));
                    log(&outcome.summary.report.lines().join("\n"));
                    outcome
                });
                ended(job.ticket, result)
            }
            Work::Rank(job) => {
                let result = job.run();
                let seconds = now_s() - started;
                log(&format!("ranked filament sets on the page in {seconds:.2} s"));
                Event::Suggested { ticket: job.ticket, result, seconds }
            }
            Work::Export(request, name) => {
                let planned = match &request.planned {
                    Some(planned) => planned.clone(),
                    None => {
                        let recent = task_shared.borrow().helper.recent.iter().find(|j| j.ticket == request.ticket).cloned();
                        let Some(job) = recent else {
                            return Some(Event::Exported(Err("The plan is no longer available. Change a setting to plan it again.".into())));
                        };
                        match Printed::plan(&job, &photogen_core::watch::unwatched) {
                            Ok(planned) => planned,
                            Err(e) => return Some(Event::Exported(Err(e.to_string()))),
                        }
                    }
                };
                let result = planned.export_file(&request.set, &request.title, request.framed).map_err(|e| e.to_string());
                exported(&name, &request, result)
            }
        })
    });
}
