//! The TD1S meter in a browser, over Web Serial, where the browser has it
//! (Chrome, Edge and Opera on the desktop, served over https or from this
//! machine). The page reaches it through `navigator.serial` by name, so
//! that no unstable bindings are needed. The browser asks the user to choose
//! the port the first time; after that it lets the page open it again on
//! later visits without asking. What the meter sends is understood by the
//! same code as on the desktop (`photogen_td1s`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use eframe::egui;
use js_sys::{Array, Function, Object, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::Shared;
use crate::host::{Event, MeterNews};
use photogen_td1s::{Found, Heard, Lines, PRODUCT_ID, VENDOR_ID};

/// What the page holds of the meter while it is read.
#[derive(Default)]
pub struct WebMeter {
    /// Counts listening sessions; a session ends when this moves on.
    session: Rc<Cell<u64>>,
    /// The reader of the session running, to cancel when it is stopped.
    reader: Rc<RefCell<Option<JsValue>>>,
}

/// The browser's Web Serial, if it has one.
fn serial() -> Option<JsValue> {
    let navigator = Reflect::get(&js_sys::global(), &"navigator".into()).ok()?;
    let serial = Reflect::get(&navigator, &"serial".into()).ok()?;
    (!serial.is_undefined() && !serial.is_null()).then_some(serial)
}

/// Whether this browser can read a serial port at all.
pub fn available() -> bool {
    serial().is_some()
}

/// Why the meter cannot be read in this browser.
pub fn why_not() -> String {
    let secure = Reflect::get(&js_sys::global(), &"isSecureContext".into()).ok().and_then(|v| v.as_bool()).unwrap_or(false);
    match secure {
        false => "Reading the TD1S needs the page served over https, or from this machine.".into(),
        true => "This browser cannot read a serial port (Web Serial), so the TD1S cannot be read here: Chrome, Edge \
                 and Opera on the desktop can. The desktop app and `photogen library read` can too."
            .into(),
    }
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

/// Calls `object.method(args…)`.
fn call(object: &JsValue, method: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let function: Function = get(object, method).dyn_into()?;
    function.apply(object, &args.iter().cloned().collect::<Array>())
}

/// Waits for what a call answered, if it is a promise.
async fn settled(value: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(Promise::resolve(&value)).await
}

fn object(fields: &[(&str, JsValue)]) -> JsValue {
    let object = Object::new();
    for (key, value) in fields {
        let _ = Reflect::set(&object, &(*key).into(), value);
    }
    object.into()
}

fn words(error: JsValue) -> String {
    match error.dyn_ref::<js_sys::Error>() {
        Some(e) => String::from(e.message()),
        None => error.as_string().unwrap_or_else(|| format!("{error:?}")),
    }
}

/// Whether a port the browser knows is the TD1S, by its USB ids.
fn is_meter(port: &JsValue) -> bool {
    let info = call(port, "getInfo", &[]).unwrap_or(JsValue::UNDEFINED);
    let id = |key| get(&info, key).as_f64().map(|v| v as u16);
    id("usbVendorId") == Some(VENDOR_ID) && id("usbProductId") == Some(PRODUCT_ID)
}

fn tell(shared: &Rc<RefCell<Shared>>, ctx: &egui::Context, news: MeterNews) {
    shared.borrow_mut().events.push(Event::Meter(news));
    ctx.request_repaint();
}

/// How the meter is named on screen in a browser, which gives no port names.
const PORT: &str = "the TD1S (USB E4B2:0045)";

impl WebMeter {
    /// Reads the meter if the browser has let this page open it before;
    /// otherwise says that it must be chosen.
    pub fn watch(&self, shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) {
        let session = self.begin();
        let (shared, ctx, this) = (shared.clone(), ctx.clone(), self.clone_handles());
        spawn_local(async move {
            let Some(serial) = serial() else { return };
            let granted = match call(&serial, "getPorts", &[]) {
                Ok(promise) => settled(promise).await.map(|v| Array::from(&v)).unwrap_or_default(),
                Err(_) => Array::new(),
            };
            match granted.iter().find(is_meter) {
                Some(port) => this.read(port, session, &shared, &ctx).await,
                None => {
                    let note = "choose it once with \u{201c}Choose the meter\u{2026}\u{201d}; the browser lists the ports it may open";
                    tell(&shared, &ctx, MeterNews::Looked(Found { port: None, ports: Vec::new(), note: Some(note.into()) }));
                }
            }
        });
    }

    /// Asks the browser to show its list of serial ports, the TD1S's first,
    /// and reads the one chosen. The browser shows the list only in answer to
    /// a click.
    pub fn choose(&self, shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) {
        let session = self.begin();
        let (shared, ctx, this) = (shared.clone(), ctx.clone(), self.clone_handles());
        let Some(serial) = serial() else { return };
        let filter = object(&[("usbVendorId", VENDOR_ID.into()), ("usbProductId", PRODUCT_ID.into())]);
        let options = object(&[("filters", Array::of1(&filter).into())]);
        // Called at once, while the click that asked for it still counts.
        let asked = call(&serial, "requestPort", &[options]);
        spawn_local(async move {
            let chosen = match asked {
                Ok(promise) => settled(promise).await,
                Err(e) => Err(e),
            };
            match chosen {
                Ok(port) => this.read(port, session, &shared, &ctx).await,
                Err(e) => {
                    let note = format!("no port was chosen ({})", words(e));
                    tell(&shared, &ctx, MeterNews::Looked(Found { port: None, ports: Vec::new(), note: Some(note) }));
                }
            }
        });
    }

    /// Ends the session running, letting the port go.
    pub fn stop(&self) {
        self.session.set(self.session.get() + 1);
        if let Some(reader) = self.reader.borrow_mut().take()
            && let Ok(promise) = call(&reader, "cancel", &[])
        {
            spawn_local(async move {
                let _ = settled(promise).await;
            });
        }
    }

    /// Starts a new session, ending any running.
    fn begin(&self) -> u64 {
        self.stop();
        self.session.get()
    }

    fn clone_handles(&self) -> Self {
        Self { session: self.session.clone(), reader: self.reader.clone() }
    }

    /// Opens `port` at the meter's speed with DTR and RTS raised and tells
    /// what it sends until the session ends or the port does.
    async fn read(&self, port: JsValue, session: u64, shared: &Rc<RefCell<Shared>>, ctx: &egui::Context) {
        let lost = |why: String| MeterNews::Lost { port: PORT.into(), why };
        let opened = match call(&port, "open", &[object(&[("baudRate", photogen_td1s::BAUD_RATE.into())])]) {
            Ok(promise) => settled(promise).await,
            Err(e) => Err(e),
        };
        if let Err(e) = opened {
            return tell(shared, ctx, lost(format!("it could not be opened: {}", words(e))));
        }
        let signals = object(&[("dataTerminalReady", true.into()), ("requestToSend", true.into())]);
        if let Ok(promise) = call(&port, "setSignals", &[signals]) {
            let _ = settled(promise).await;
        }
        let reader = match call(&get(&port, "readable"), "getReader", &[]) {
            Ok(reader) => reader,
            Err(e) => return tell(shared, ctx, lost(words(e))),
        };
        *self.reader.borrow_mut() = Some(reader.clone());
        tell(shared, ctx, MeterNews::Listening(PORT.into()));
        let mut lines = Lines::default();
        let why = loop {
            if self.session.get() != session {
                break None;
            }
            let read = match call(&reader, "read", &[]) {
                Ok(promise) => settled(promise).await,
                Err(e) => Err(e),
            };
            let chunk = match read {
                Ok(chunk) => chunk,
                Err(e) => break Some(words(e)),
            };
            if get(&chunk, "done").as_bool() == Some(true) {
                break (self.session.get() == session).then(|| "the port closed; was the meter unplugged?".to_string());
            }
            let bytes = Uint8Array::new(&get(&chunk, "value")).to_vec();
            for line in lines.push(&bytes) {
                match photogen_td1s::parse_line(&line) {
                    Heard::Reading(reading) => {
                        let taken = photogen_td1s::timestamp((js_sys::Date::now() / 1000.0) as u64);
                        tell(shared, ctx, MeterNews::Reading(reading.taken(taken)));
                    }
                    Heard::Unreadable { line, why } => tell(shared, ctx, MeterNews::Unreadable { line, why }),
                    Heard::Message(_) => {}
                }
            }
        };
        let _ = call(&reader, "releaseLock", &[]);
        if let Ok(promise) = call(&port, "close", &[]) {
            let _ = settled(promise).await;
        }
        if let Some(why) = why {
            tell(shared, ctx, lost(why));
        }
    }
}
