//! The browser worker that plans beside the page, so the page stays live:
//! it reads the page's messages into [`crossing::Request`]s, hands them to
//! a [`crossing::Worker`] and posts back its replies. The page starts it
//! from `worker.js`, which loads `photogen-worker.js` and calls [`handle`]
//! with each message.

use std::cell::RefCell;

use js_sys::{Float32Array, Reflect, Uint8Array};
use photogen_core::printer::SNAPMAKER_U1;
use photogen_core::raster::LinearImage;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::crossing::{self, Reply, Request, Worker};

thread_local! {
    static WORKER: RefCell<Worker> = RefCell::new(Worker::new(SNAPMAKER_U1));
}

fn field(message: &JsValue, name: &str) -> JsValue {
    Reflect::get(message, &name.into()).unwrap_or(JsValue::UNDEFINED)
}

fn number(message: &JsValue, name: &str) -> u64 {
    field(message, name).as_f64().unwrap_or(0.0) as u64
}

fn bytes(message: &JsValue, name: &str) -> Vec<u8> {
    field(message, name).dyn_into::<Uint8Array>().map(|a| a.to_vec()).unwrap_or_default()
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

/// The request a message from the page carries.
fn request(message: &JsValue) -> Result<Request, String> {
    let kind = field(message, "kind").as_string().unwrap_or_default();
    Ok(match kind.as_str() {
        "image" => {
            let (width, height) = (number(message, "width") as usize, number(message, "height") as usize);
            let array: Float32Array = field(message, "pixels").dyn_into().map_err(|_| "the image came without pixels")?;
            let mut pixels = vec![[0.0f32; 3]; width * height];
            if array.length() as usize != pixels.len() * 3 {
                return Err("the image's pixels do not fill its size".into());
            }
            array.copy_to(pixels.as_flattened_mut());
            Request::Image { generation: number(message, "generation"), image: LinearImage { width, height, pixels } }
        }
        "maps" => Request::Maps { generation: number(message, "generation"), maps: crossing::decode(&bytes(message, "bytes"))? },
        "plan" => Request::Plan {
            ticket: number(message, "ticket"),
            image: number(message, "image"),
            maps: number(message, "maps"),
            plan: crossing::decode(&bytes(message, "bytes"))?,
        },
        "rank" => Request::Rank {
            ticket: number(message, "ticket"),
            image: number(message, "image"),
            maps: number(message, "maps"),
            rank: crossing::decode(&bytes(message, "bytes"))?,
        },
        "export" => Request::Export {
            ticket: number(message, "ticket"),
            title: field(message, "title").as_string().unwrap_or_default(),
            framed: field(message, "framed").as_bool().unwrap_or(false),
            again: match bytes(message, "bytes") {
                again if again.is_empty() => None,
                again => Some(crossing::decode(&again)?),
            },
        },
        other => return Err(format!("the worker was asked to {other}, which it does not do")),
    })
}

/// Does what one message from the page asks.
#[wasm_bindgen]
pub fn handle(message: JsValue) {
    let started = now();
    match request(&message) {
        Ok(request) => {
            // Taking in the image copies its pixels: the page is told how long.
            let held = match &request {
                Request::Image { generation, .. } | Request::Maps { generation, .. } => Some(*generation),
                _ => None,
            };
            WORKER.with(|worker| worker.borrow_mut().handle(request, &now, &mut |reply| post(&reply)));
            if let Some(generation) = held {
                post(&Reply::Held { generation, seconds: now() - started });
            }
        }
        // A request the page waits on is answered, so it does not wait on.
        Err(e) => {
            let ticket = number(&message, "ticket");
            match field(&message, "kind").as_string().as_deref() {
                Some("plan") => post(&Reply::Planned { ticket, seconds: 0.0, result: Err(e) }),
                Some("rank") => post(&Reply::Ranked { ticket, seconds: 0.0, result: Err(e) }),
                Some("export") => post(&Reply::Exported { ticket, result: Err(e) }),
                _ => web_sys::console::error_1(&e.into()),
            }
        }
    }
}
