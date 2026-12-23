//! The browser's answers to the screen's requests: the page's own file
//! picker and drag and drop, downloads for what is saved, the browser's
//! storage for the user's own library and calibration, planning in a
//! worker beside the page (see `planning`) and the image models in another
//! (see `models`). Nothing the user opens leaves the page; the only
//! requests made are for files on the page's own server, when the address
//! names them (see [`startup_from_address`]), and for the pinned model
//! files from Hugging Face, once the user has agreed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui;
use photogen_core::filament::Library;
use photogen_core::job::Settings;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::app::{App, Remembered, Startup};
use crate::host::{Event, ExportRequest, FileKind, Host, Job, LevelsOut, LibraryFile, Started};
use crate::maps::{Made, MapJob, MapKind, ModelState, ModelUse};
use crate::pick::{PickJob, UsePick};
use crate::pictures::Picture;
use photogen_models::{Click, ModelFile};
use crate::suggestions::SuggestJob;

mod meter;
mod models;
mod planning;
use planning::{Helper, State, Work, hand_over, stop};

/// Where the user's own library is kept: this browser's storage for the
/// page, under [`LIBRARY_KEY`]. It is shown by this name.
pub const OWN_LIBRARY: &str = "this browser/library.json";
/// The calibration, kept likewise under [`CALIBRATION_KEY`].
pub const CALIBRATION: &str = "this browser/calibration.json";
const LIBRARY_KEY: &str = "photogen.library";
const CALIBRATION_KEY: &str = "photogen.calibration";
/// Files opened in the page are known by their names under this folder,
/// for as long as the page is open.
const OPENED: &str = "opened";

/// What the page's tasks share with the screen's requests.
struct Shared {
    /// The bytes of the files opened in the page, by the names they are
    /// known by.
    files: HashMap<PathBuf, Rc<Vec<u8>>>,
    /// Answers waiting for the screen.
    events: Vec<Event>,
    /// Plans asked to stop before they began, when planning on the page.
    stopped: HashSet<u64>,
    /// Whether the first frame has been drawn, for the time it took.
    drawn: bool,
    helper: Helper,
    /// The image models' worker.
    models: models::Models,
}

pub struct Web {
    /// Wakes the screen when an answer arrives.
    ctx: egui::Context,
    shared: Rc<RefCell<Shared>>,
    /// The TD1S, read over Web Serial.
    meter: meter::WebMeter,
}

impl Web {
    pub fn new(ctx: egui::Context) -> Self {
        let mut shared = Shared {
            files: HashMap::new(),
            events: Vec::new(),
            stopped: HashSet::new(),
            drawn: false,
            helper: Helper::new(),
            models: models::Models::default(),
        };
        // `?noworker` plans on the page itself, for comparing the two.
        let search = window().location().search().unwrap_or_default();
        if search.trim_start_matches('?').split('&').any(|pair| pair == "noworker") {
            shared.helper.state = State::Unavailable("the page's address asked for no worker".into());
        }
        let shared = Rc::new(RefCell::new(shared));
        models::look_for_kept(&shared, &ctx);
        Self { ctx, shared, meter: meter::WebMeter::default() }
    }

    /// Runs `work` as a task of the page and delivers its answer, if any.
    fn spawn(&self, work: impl Future<Output = Option<Event>> + 'static) {
        spawn_task(&self.shared, &self.ctx, work);
    }

    /// Reads the file at `path` and makes an answer of its bytes, after a
    /// frame has been drawn: decoding a large photo holds the page for a
    /// while.
    fn load(&self, path: PathBuf, make: impl FnOnce(PathBuf, Vec<u8>) -> anyhow::Result<Event> + 'static) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let bytes = match read(&shared, &path).await {
                Ok(bytes) => bytes,
                Err(e) => return Some(Event::Failed(e)),
            };
            pause().await;
            Some(make(path, bytes).unwrap_or_else(|e| Event::Failed(format!("{e:#}"))))
        });
    }
}

/// Runs `work` as a task of the page and delivers its answer, if any.
fn spawn_task(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, work: impl Future<Output = Option<Event>> + 'static) {
    let (shared, ctx) = (shared.clone(), ctx.clone());
    spawn_local(async move {
        if let Some(event) = work.await {
            shared.borrow_mut().events.push(event);
            ctx.request_repaint();
        }
    });
}

fn window() -> web_sys::Window {
    web_sys::window().expect("the page has a window")
}

/// Seconds since the page was opened.
fn now_s() -> f64 {
    window().performance().map_or(0.0, |p| p.now() / 1000.0)
}

/// Says something on the browser's console, where the timings go.
pub fn log(text: &str) {
    web_sys::console::log_1(&text.into());
}

fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}

fn stored(key: &str) -> Option<String> {
    storage()?.get_item(key).ok().flatten()
}

fn store(key: &str, value: &str) -> Result<(), String> {
    let storage = storage().ok_or("This browser does not let the page keep anything.")?;
    storage.set_item(key, value).map_err(|_| {
        format!("This browser would not keep {} KB more for the page. Its storage may be full.", value.len() / 1024)
    })
}

/// The key a file kept in the browser's storage is under.
fn kept_key(path: &Path) -> Option<&'static str> {
    match path.to_str()? {
        OWN_LIBRARY => Some(LIBRARY_KEY),
        CALIBRATION => Some(CALIBRATION_KEY),
        _ => None,
    }
}

/// Lets the browser draw a frame before work that holds the page.
async fn pause() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 30);
    });
    let _ = JsFuture::from(promise).await;
}

fn js_error(value: JsValue) -> String {
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

/// Fetches a file from the page's own server. Only addresses relative to
/// the page are followed, so nothing is asked of any other server.
async fn fetch(path: &Path) -> Result<Vec<u8>, String> {
    let url = path.to_string_lossy().replace('\\', "/");
    if url.contains(':') || url.starts_with("//") {
        return Err(format!("{url} is not a file beside the page, so it was not fetched."));
    }
    let response = JsFuture::from(window().fetch_with_str(&url)).await.map_err(js_error)?;
    let response: web_sys::Response = response.dyn_into().map_err(js_error)?;
    if !response.ok() {
        return Err(format!("{url}: the page's server answered {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?).await.map_err(js_error)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// The bytes of the file known as `path`: kept in the browser's storage,
/// opened in the page, or else on the page's server.
async fn read(shared: &Rc<RefCell<Shared>>, path: &Path) -> Result<Vec<u8>, String> {
    if let Some(key) = kept_key(path) {
        return stored(key).map(String::into_bytes).ok_or_else(|| format!("Nothing is kept as {} yet.", path.display()));
    }
    let opened = shared.borrow().files.get(path).cloned();
    match opened {
        Some(bytes) => Ok(bytes.to_vec()),
        None if path.starts_with(OPENED) => {
            Err(format!("{} was opened in an earlier visit. Open it again.", path.display()))
        }
        None => fetch(path).await,
    }
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Hands `bytes` to the user as a download called `name`.
fn download(name: &str, bytes: &[u8], kind: &str) -> Result<(), String> {
    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::of1(&array);
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(kind);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(js_error)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js_error)?;
    let link: web_sys::HtmlAnchorElement =
        window().document().ok_or("no document")?.create_element("a").map_err(js_error)?.unchecked_into();
    link.set_href(&url);
    link.set_download(name);
    link.click();
    web_sys::Url::revoke_object_url(&url).map_err(js_error)
}

/// A short fingerprint of a file's bytes (FNV-1a, 64 bits), for checking on
/// the console that a download equals a file written on the desktop.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl Host for Web {
    fn pick(&mut self, kind: FileKind) {
        let Some(document) = window().document() else {
            return;
        };
        let Ok(input) = document.create_element("input") else {
            return;
        };
        let input: web_sys::HtmlInputElement = input.unchecked_into();
        input.set_type("file");
        input.set_accept(match kind {
            // A photo, or a print exported from here to open again.
            FileKind::Image => "image/jpeg,image/png,image/webp,.3mf,model/3mf",
            FileKind::Depth | FileKind::Mask | FileKind::Shading => "image/jpeg,image/png,image/webp",
            FileKind::Levels => ".json,application/json,image/jpeg,image/png,image/webp",
            _ => ".json,application/json",
        });
        let (shared, ctx, chosen) = (self.shared.clone(), self.ctx.clone(), input.clone());
        let changed = Closure::once_into_js(move || {
            let Some(file) = chosen.files().and_then(|files| files.get(0)) else {
                return;
            };
            spawn_local(async move {
                let event = match JsFuture::from(file.array_buffer()).await {
                    Ok(buffer) => {
                        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
                        opened(&shared, kind, &file.name(), bytes)
                    }
                    Err(e) => Event::Failed(format!("Could not read {}: {}", file.name(), js_error(e))),
                };
                shared.borrow_mut().events.push(event);
                ctx.request_repaint();
            });
        });
        input.set_onchange(Some(changed.unchecked_ref()));
        input.click();
    }

    fn open_dropped(&mut self, file: egui::DroppedFileHandle) {
        let (shared, ctx) = (self.shared.clone(), self.ctx.clone());
        spawn_local(async move {
            let name = file.path().to_string_lossy().into_owned();
            let event = match file.bytes_async().await {
                Ok(bytes) => opened(&shared, FileKind::Image, &name, bytes),
                Err(e) => Event::Failed(format!("Could not read {name}: {e}")),
            };
            shared.borrow_mut().events.push(event);
            ctx.request_repaint();
        });
    }

    fn load_image(&mut self, path: PathBuf) {
        self.load(path, |path, bytes| {
            let started = now_s();
            let event = crate::host::opened(path.clone(), bytes, None)?;
            let image = match &event {
                Event::Image { image, .. } => Some(image),
                Event::Project { opened, .. } => opened.photo.as_ref().map(|(image, _)| image),
                _ => None,
            };
            if let Some(image) = image {
                log(&format!(
                    "read {} ({} x {} px) in {:.1} s",
                    path.display(),
                    image.width,
                    image.height,
                    now_s() - started
                ));
            }
            Ok(event)
        });
    }

    fn load_depth(&mut self, path: PathBuf) {
        self.load(path, |path, bytes| Ok(Event::Depth { path, depth: photogen_io::depth_from_bytes(&bytes)? }));
    }

    fn load_mask(&mut self, path: PathBuf) {
        self.load(path, |path, bytes| Ok(Event::Mask { path, mask: photogen_io::mask_from_bytes(&bytes)? }));
    }

    fn load_shading(&mut self, path: PathBuf) {
        self.load(path, |path, bytes| Ok(Event::Shading { path, shading: photogen_io::shading_from_bytes(&bytes)? }));
    }

    fn load_library(&mut self, library: Option<PathBuf>, calibration: Option<PathBuf>) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let path = library.unwrap_or_else(|| OWN_LIBRARY.into());
            if path == Path::new(OWN_LIBRARY) && stored(LIBRARY_KEY).is_none() {
                return Some(Event::NoLibrary);
            }
            let json = match read(&shared, &path).await {
                Ok(bytes) => text(bytes),
                Err(e) => return Some(Event::LibraryFailed(e)),
            };
            let calibration = match calibration {
                Some(c) => match read(&shared, &c).await {
                    Ok(bytes) => Some(text(bytes)),
                    Err(e) => return Some(Event::LibraryFailed(format!("Could not read the calibration: {e}"))),
                },
                None => None,
            };
            Some(match photogen_io::library_from_json(&json, calibration.as_deref(), path) {
                Ok(loaded) => {
                    log(&format!("read the library {}: {} filaments", loaded.path.display(), loaded.library.filaments.len()));
                    Event::Library {
                    library: loaded.library,
                    unmatched: loaded.unmatched,
                    file: if loaded.own { LibraryFile::Own(loaded.path) } else { LibraryFile::Other(loaded.path) },
                    }
                }
                Err(e) => Event::LibraryFailed(format!("{e:#}")),
            })
        });
    }

    fn load_settings(&mut self, path: PathBuf) {
        self.load(path, |_, bytes| Ok(Event::Settings(Box::new(photogen_io::settings_from_json(&text(bytes))?))));
    }

    fn save_settings(&mut self, settings: &Settings) {
        let json = serde_json::to_string_pretty(settings).expect("settings are plain data");
        let event = match download("settings.json", json.as_bytes(), "application/json") {
            Ok(()) => Event::Note("Downloaded the settings as settings.json.".into()),
            Err(e) => Event::Failed(format!("Could not download the settings: {e}")),
        };
        self.shared.borrow_mut().events.push(event);
    }

    fn default_calibration(&self) -> Option<PathBuf> {
        stored(CALIBRATION_KEY).map(|_| CALIBRATION.into())
    }

    fn plan(&mut self, job: Job) {
        hand_over(&self.shared, &self.ctx, Work::Plan(job));
    }

    fn stop(&mut self, ticket: u64) {
        stop(&self.shared, &self.ctx, ticket);
    }

    fn export(&mut self, request: ExportRequest, path: Option<PathBuf>) {
        let name = path
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(|| format!("{}.3mf", request.title), |n| n.to_string_lossy().into_owned());
        hand_over(&self.shared, &self.ctx, Work::Export(request, name));
    }

    fn planning_note(&self) -> Option<String> {
        match &self.shared.borrow().helper.state {
            State::Unavailable(why) => Some(format!("Planning runs on the page itself, which freezes while it plans: {why}")),
            _ => None,
        }
    }

    fn own_library_path(&self) -> Option<PathBuf> {
        Some(OWN_LIBRARY.into())
    }

    fn hueforge_library_path(&self) -> Option<PathBuf> {
        None
    }

    fn save_library(&mut self, library: Library, path: PathBuf) {
        let shared = self.shared.clone();
        let result = (|| {
            if let Some(key) = kept_key(&path) {
                let json = photogen_io::library_json_to_save(&library, stored(key).as_deref(), &path)
                    .map_err(|e| format!("{e:#}"))?;
                store(key, &json)?;
            } else {
                // A library opened in the page is changed there, for this
                // visit; "Export a copy…" keeps it.
                let existing = shared.borrow().files.get(&path).map(|b| String::from_utf8_lossy(b).into_owned());
                let json = photogen_io::library_json_to_save(&library, existing.as_deref(), &path)
                    .map_err(|e| format!("{e:#}"))?;
                shared.borrow_mut().files.insert(path.clone(), Rc::new(json.into_bytes()));
            }
            Ok(path)
        })();
        self.shared.borrow_mut().events.push(Event::LibrarySaved(result));
    }

    fn start_library(&mut self, library: Library, into: PathBuf) {
        // Kept in this browser's storage, the calibration under its own key.
        let result = (|| {
            let key = kept_key(&into).ok_or_else(|| format!("{} is not kept in this browser", into.display()))?;
            let started =
                photogen_io::start::start_library_json(&library, stored(key).as_deref(), stored(CALIBRATION_KEY).as_deref(), &into)
                    .map_err(|e| format!("{e:#}"))?;
            let calibration_written = started.calibration.is_some();
            if let Some(json) = &started.calibration {
                store(CALIBRATION_KEY, json)?;
            }
            store(key, &started.library)?;
            let count = library.filaments.len();
            log(&format!("made {} with {count} filaments; calibration written: {calibration_written}", into.display()));
            Ok(Started { library: into, calibration: CALIBRATION.into(), calibration_written })
        })();
        self.shared.borrow_mut().events.push(Event::LibraryStarted(result));
    }

    fn read_library_file(&mut self, path: PathBuf) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let result = match read(&shared, &path).await {
                Ok(bytes) => Library::read(&text(bytes)).map_err(|e| format!("Could not read {}: {e}", path.display())),
                Err(e) => Err(e),
            };
            Some(Event::LibraryRead { path, result })
        });
    }

    fn import_library(&mut self, from: PathBuf, into: PathBuf, owned_only: bool) {
        let shared = self.shared.clone();
        self.spawn(async move {
            let result = async {
                let theirs = text(read(&shared, &from).await?);
                let key = kept_key(&into).ok_or_else(|| format!("{} is not kept in this browser", into.display()))?;
                let mine = stored(key);
                let (json, done) = photogen_io::import_library_json(&theirs, mine.as_deref(), owned_only, &into)
                    .map_err(|e| format!("{e:#}"))?;
                store(key, &json)?;
                log(&format!(
                    "brought {} filaments into {} ({} were there already); {} KB kept",
                    done.added,
                    into.display(),
                    done.already_there,
                    json.len() / 1024
                ));
                Ok((done, into))
            };
            Some(Event::LibraryImported(result.await))
        });
    }

    fn export_library(&mut self, library: Library) {
        let event = match download("photogen-library.json", library.to_json().as_bytes(), "application/json") {
            Ok(()) => Event::Note("Downloaded the library as photogen-library.json.".into()),
            Err(e) => Event::Failed(format!("Could not download the library: {e}")),
        };
        self.shared.borrow_mut().events.push(event);
    }

    // The models run in a worker of their own (`web/models.rs`), all but
    // the subject model.
    fn why_no_model(&self, model_use: ModelUse) -> Option<String> {
        models::why_not(model_use)
    }

    fn takes_model_files(&self) -> bool {
        true
    }

    fn take_model_file(&mut self, model: &'static ModelFile) {
        models::take_file(&self.shared, &self.ctx, model);
    }

    fn model_note(&self) -> Option<String> {
        Some(models::note(&self.shared))
    }

    fn suggest(&mut self, job: SuggestJob) {
        hand_over(&self.shared, &self.ctx, Work::Rank(job));
    }

    fn model_state(&self, model: &'static ModelFile) -> ModelState {
        models::state(&self.shared, model)
    }

    fn make_map(&mut self, job: MapJob) {
        models::make_map(&self.shared, &self.ctx, job);
    }

    fn stop_map(&mut self, ticket: u64) {
        models::stop(&self.shared, &self.ctx, ticket);
    }

    fn see_for_picking(&mut self, job: PickJob) {
        models::see(&self.shared, &self.ctx, job);
    }

    fn stop_seeing(&mut self, ticket: u64) {
        models::stop(&self.shared, &self.ctx, ticket);
    }

    fn answer_clicks(&mut self, ticket: u64, request: u64, clicks: Vec<Click>, before: Option<Vec<f32>>) {
        models::answer_clicks(&self.shared, &self.ctx, ticket, request, clicks, before);
    }

    fn make_picked(&mut self, pick: UsePick) {
        models::use_guess(&self.shared, &self.ctx, pick);
    }

    // The TD1S over Web Serial, where the browser has it (`web/meter.rs`).
    fn can_read_meter(&self) -> bool {
        meter::available()
    }

    fn watch_meter(&mut self, _: Option<String>) {
        self.meter.watch(&self.shared, &self.ctx);
    }

    fn stop_meter(&mut self) {
        self.meter.stop();
    }

    fn meter_chosen_by_hand(&self) -> bool {
        true
    }

    fn choose_meter(&mut self) {
        self.meter.choose(&self.shared, &self.ctx);
    }

    fn why_no_meter(&self) -> String {
        meter::why_not()
    }

    fn load_levels(&mut self, path: PathBuf) {
        self.load(path, |path, bytes| {
            let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            Ok(Event::Levels { levels: photogen_io::levels::levels_from_bytes(&bytes, &name)?, path })
        });
    }

    fn save_levels(&mut self, levels: LevelsOut, name: String) {
        let (bytes, kind) = match &levels {
            LevelsOut::File(levels) => (photogen_io::levels::levels_json(levels).into_bytes(), "application/json"),
            LevelsOut::Mask(mask) => (photogen_io::mask_png(mask), "image/png"),
        };
        let result = download(&name, &bytes, kind).map(|()| PathBuf::from(format!("{name} (downloaded)")));
        self.shared.borrow_mut().events.push(Event::LevelsSaved(result));
    }

    fn save_map(&mut self, map: Made, name: String) {
        let (kind, bytes) = match &map {
            Made::Depth(depth) => (MapKind::Depth, photogen_io::depth_png(depth)),
            Made::Mask(mask) => (MapKind::Subject, photogen_io::mask_png(mask)),
        };
        let result = download(&name, &bytes, "image/png").map(|()| PathBuf::from(format!("{name} (downloaded)")));
        self.shared.borrow_mut().events.push(Event::MapSaved { kind, result });
    }

    fn poll(&mut self) -> Vec<Event> {
        let mut shared = self.shared.borrow_mut();
        if !shared.drawn {
            shared.drawn = true;
            log(&format!("first frame {:.2} s after the page was opened", now_s()));
        }
        std::mem::take(&mut shared.events)
    }
}

/// A file opened in the page: a calibration is kept in the browser's
/// storage, to be used on later visits; anything else is known by its name
/// for as long as the page is open.
fn opened(shared: &Rc<RefCell<Shared>>, kind: FileKind, name: &str, bytes: Vec<u8>) -> Event {
    if kind == FileKind::Calibration {
        return match store(CALIBRATION_KEY, &text(bytes)) {
            Ok(()) => Event::Picked(kind, CALIBRATION.into()),
            Err(e) => Event::Failed(format!("Could not keep the calibration: {e}")),
        };
    }
    let path = Path::new(OPENED).join(name);
    shared.borrow_mut().files.insert(path.clone(), Rc::new(bytes));
    Event::Picked(kind, path)
}

/// What the page's address asks to open, from the page's own server, as the
/// desktop's command line does: `?image=frog.jpg&library=library.json&
/// calibration=calibration.json&filaments=a,b,c&depth=…&keep=…&shading=…&settings=…
/// &export=frog.3mf&pictures=Predicted print,3D&suggest&import=library.json
/// &make=depth&pick=0.59,0.51&threads=4&fresh&noworker`. Paths are relative to the
/// page; nothing else is fetched from anywhere but the page's server, but
/// for the model files, after the same question "Make" asks.
pub fn startup_from_address() -> (Startup, bool) {
    let search = window().location().search().unwrap_or_default();
    let mut startup = Startup::default();
    let mut fresh = false;
    for pair in search.trim_start_matches('?').split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let value = js_sys::decode_uri_component(&value.replace('+', " ")).map(String::from).unwrap_or_default();
        let path = || Some(PathBuf::from(&value));
        match key {
            "image" => startup.image = path(),
            "depth" => startup.depth = path(),
            "keep" => startup.mask = path(),
            "shading" => startup.shading = path(),
            "levels" => startup.levels = path(),
            "library" => startup.library = path(),
            "calibration" => startup.calibration = path(),
            "settings" => startup.settings_file = path(),
            "export" => startup.export = path(),
            "filaments" => startup.filaments = value.split(',').map(str::to_string).collect(),
            "pictures" => {
                let named = |name: &str| Picture::ALL.into_iter().find(|p| p.name().eq_ignore_ascii_case(name.trim()));
                if let Some((left, right)) = value.split_once(',')
                    && let (Some(left), Some(right)) = (named(left), named(right))
                {
                    startup.pictures = Some([left, right]);
                }
            }
            "fresh" => fresh = true,
            "suggest" => startup.suggest = true,
            "import" => startup.import = path(),
            "make" => {
                startup.make = match value.as_str() {
                    "depth" => Some(MapKind::Depth),
                    "subject" => Some(MapKind::Subject),
                    _ => None,
                }
            }
            "pick" => {
                let numbers: Vec<f32> = value.split(',').filter_map(|v| v.trim().parse().ok()).collect();
                startup.pick = <[f32; 2]>::try_from(numbers).ok();
            }
            // Read by the host when it starts.
            "noworker" | "threads" => {}
            _ => log(&format!("the address's {key} is not understood, and is left alone")),
        }
    }
    (startup, fresh)
}

/// Starts the screen on the page's canvas, `photogen`.
pub fn start() {
    let (startup, fresh) = startup_from_address();
    spawn_local(async move {
        let document = window().document().expect("the page has a document");
        let Some(canvas) = document.get_element_by_id("photogen").and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            log("the page has no canvas called photogen");
            return;
        };
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    let remembered: Option<Remembered> =
                        if fresh { None } else { cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)) };
                    let host = Web::new(cc.egui_ctx.clone());
                    Ok(Box::new(App::new(Box::new(host), remembered, startup)))
                }),
            )
            .await;
        if let Some(loading) = document.get_element_by_id("loading") {
            match started {
                Ok(()) => loading.remove(),
                Err(e) => loading.set_text_content(Some(&format!("photogen could not start: {}", js_error(e)))),
            }
        }
    });
}
