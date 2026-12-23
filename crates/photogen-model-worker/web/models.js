// The worker that runs photogen's image models beside the planning page.
// The page starts it only when a model is first asked for, so the models'
// runtime is downloaded by no one else. It fetches the pinned model files
// from Hugging Face (or takes them as picked from disk), checks each
// against its size and SHA-256, keeps them in the page's private file
// system (the origin's own storage) for the next visit, and hands their
// bytes to the program (photogen-model-worker), which reads the model and
// runs it. The page stops a run by ending the worker.
//
// There are two builds of the program. With threads
// (photogen-model-worker-threads), the models run on the pool of threads
// the page asks for in this script's address (`models.js?threads=4`); it
// needs memory shared between workers, which a browser gives only a page
// that is cross-origin isolated (served with the headers in `_headers`).
// Without (photogen-model-worker), they run on this worker's one thread,
// about three to five times as slowly; it is used whenever the threaded one
// cannot be.
//
// To the page it posts: { ready, threads, why } or { failed } once; for a
// run with `ticket`, { ticket, checking }, { ticket, fetched, total, name },
// { ticket, warning }, { ticket, task, request, error } from here and
// { ticket, memory } after it, and the program's own replies as { bytes };
// { held } once it holds an image; { kept: [key, ...] } in answer to
// "kept"; { stored: key } or { stored: key, error } in answer to "store".

// The folder of the page's private file system the files are kept in, each
// under its pinned name, which carries its digest.
const FOLDER = "photogen-models";

// Files taken in this visit where the browser would not keep them.
const held = new Map();

// The program's functions, and its instance (for its memory).
let models = null;
let program = null;

// The threads asked for, and why the program runs on one, if it does.
const asked = Math.max(1, Math.floor(Number(new URL(import.meta.url).searchParams.get("threads")) || 1));
let why = null;

async function load() {
  if (asked > 1) {
    if (!self.crossOriginIsolated || typeof SharedArrayBuffer !== "function") {
      why = "the page is not cross-origin isolated, so its workers cannot share memory";
    } else {
      try {
        const threaded = await import("./photogen-model-worker-threads.js");
        const exports = await threaded.default();
        await threaded.initThreadPool(asked);
        models = threaded;
        return { exports, threads: asked };
      } catch (error) {
        why = `the program with threads could not start (${error.message || error})`;
      }
    }
  }
  models = await import("./photogen-model-worker.js");
  return { exports: await models.default(), threads: 1 };
}

const ready = load();
ready.then(
  ({ exports, threads }) => {
    program = exports;
    self.postMessage({ ready: true, threads, why });
  },
  (error) => self.postMessage({ failed: String(error) }),
);

// One request at a time, in the order they came.
let queue = ready;
self.onmessage = (event) => {
  const message = event.data;
  queue = queue
    .then(() => handle(message))
    .catch((error) =>
      self.postMessage({ ticket: message.ticket, task: message.task, request: message.request, error: said(error) }),
    );
};

// What a failure says. When the program itself failed, as when a model
// needs more memory than a browser gives one page, the browser says only
// "unreachable", and the program is asked what it said; after that the
// page must end this worker and start another.
function said(error) {
  if (error instanceof WebAssembly.RuntimeError) {
    let inside = null;
    try {
      inside = models.failure();
    } catch {
      // The program is past answering.
    }
    return `the model failed inside the browser (${inside || error.message}); the page may have too little memory for it`;
  }
  return error.message || String(error);
}

async function handle(message) {
  switch (message.kind) {
    case "image":
      models.hold_image(message.width, message.height, message.pixels);
      self.postMessage({ held: message.generation });
      return;
    case "image-file":
      models.hold_image_file(new Uint8Array(message.bytes));
      self.postMessage({ held: message.generation });
      return;
    case "kept":
      self.postMessage({ kept: await kept(message.files) });
      return;
    case "store":
      try {
        await take(message.file, new Uint8Array(message.bytes));
        self.postMessage({ stored: message.file.key });
      } catch (error) {
        self.postMessage({ stored: message.file.key, error: error.message || String(error) });
      }
      return;
    case "run":
      await run(message);
      // How much memory the program holds now, which only grows.
      self.postMessage({ ticket: message.ticket, task: message.task, memory: program.memory.buffer.byteLength });
      return;
    default:
      throw new Error(`the model worker was asked to ${message.kind}, which it does not do`);
  }
}

async function run(message) {
  const ticket = message.ticket;
  if (message.model && !models.loaded(message.model)) {
    const bytes = [];
    for (const file of message.files) {
      bytes.push(await file_bytes(ticket, file));
    }
    models.load(ticket, message.model, bytes[0], bytes[1]);
  }
  switch (message.task) {
    case "depth":
      return models.depth(ticket);
    case "subject":
      return models.subject(ticket, message.crop);
    case "see":
      return models.see(ticket, message.crop);
    case "answer":
      return models.answer(ticket, message.request, new Float32Array(message.clicks), new Float32Array(message.before ?? []));
    case "use":
      return models.use_guess(ticket, new Uint8Array(message.bytes));
    default:
      throw new Error(`there is no task ${message.task}`);
  }
}

// Why the page's own storage could not be opened, the last time it could
// not.
let no_folder = "this browser offers the page no storage of its own here";

async function folder() {
  try {
    const root = await navigator.storage.getDirectory();
    return await root.getDirectoryHandle(FOLDER, { create: true });
  } catch (error) {
    no_folder = `this browser's storage for the page could not be opened: ${error.message || error}`;
    return null;
  }
}

// A kept file's bytes, if it is kept.
async function kept_bytes(store, file) {
  try {
    const handle = await store.getFileHandle(file.key);
    return new Uint8Array(await (await handle.getFile()).arrayBuffer());
  } catch {
    return null;
  }
}

// Which of `files` this browser keeps already, by their keys.
async function kept(files) {
  const store = await folder();
  const found = [];
  for (const file of files) {
    if (held.has(file.key)) {
      found.push(file.key);
      continue;
    }
    try {
      const handle = store && (await store.getFileHandle(file.key));
      if (handle && (await handle.getFile()).size === file.size) found.push(file.key);
    } catch {
      // Not kept.
    }
  }
  return found;
}

async function sha256(bytes) {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
}

// Whether `bytes` are the pinned file, or why not.
async function check(file, bytes) {
  if (bytes.length !== file.size) {
    return `${file.name} is ${bytes.length} bytes, not ${file.size}`;
  }
  const digest = await sha256(bytes);
  return digest === file.sha256 ? null : `${file.name} has SHA-256 ${digest}, not ${file.sha256}`;
}

// Keeps a checked file for the next visit, or for this one where the
// browser will not keep it, and tells the page it need not be fetched.
async function keep(ticket, file, bytes) {
  await keep_for_later(ticket, file, bytes);
  self.postMessage({ kept: [file.key] });
}

async function keep_for_later(ticket, file, bytes) {
  const store = await folder();
  try {
    if (!store) throw new Error(no_folder);
    const handle = await store.getFileHandle(file.key, { create: true });
    const writable = await handle.createWritable();
    try {
      await writable.write(bytes);
      await writable.close();
    } catch (error) {
      await writable.abort().catch(() => {});
      await store.removeEntry(file.key).catch(() => {});
      throw error;
    }
  } catch (error) {
    held.set(file.key, bytes);
    const why =
      error && error.name === "QuotaExceededError" ? "the browser's storage for this page is full" : error.message || String(error);
    if (ticket !== undefined) {
      self.postMessage({ ticket, warning: `${file.name} could not be kept for next time (${why}); it is used for this visit only` });
    }
  }
}

// A file picked from disk: kept if it is the pinned one.
async function take(file, bytes) {
  const wrong = await check(file, bytes);
  if (wrong) throw new Error(`${wrong}; the file is not the pinned model and was not used`);
  await keep(undefined, file, bytes);
}

// The bytes of a pinned file: kept, or fetched and kept.
async function file_bytes(ticket, file) {
  if (held.has(file.key)) return held.get(file.key);
  const store = await folder();
  const found = store && (await kept_bytes(store, file));
  if (found) {
    self.postMessage({ ticket, checking: file.name });
    if (!(await check(file, found))) return found;
    await store.removeEntry(file.key).catch(() => {});
  }
  const bytes = await fetched(ticket, file);
  const wrong = await check(file, bytes);
  if (wrong) throw new Error(`${wrong}; the file is not the pinned model and was not used`);
  await keep(ticket, file, bytes);
  return bytes;
}

// Fetches a file, telling the page how much has come.
async function fetched(ticket, file) {
  self.postMessage({ ticket, fetched: 0, total: file.size, name: file.name });
  let response;
  try {
    response = await fetch(file.url);
  } catch (error) {
    throw new Error(`could not fetch ${file.name} (${error.message || error}). Download ${file.url} by hand and use "Pick the files…"`);
  }
  if (!response.ok) {
    throw new Error(`could not fetch ${file.name} (${response.status} ${response.statusText}). Download ${file.url} by hand and use "Pick the files…"`);
  }
  const bytes = new Uint8Array(file.size);
  const reader = response.body.getReader();
  let done = 0;
  let told = 0;
  for (;;) {
    const { value, done: ended } = await reader.read();
    if (ended) break;
    if (done + value.length > bytes.length) throw new Error(`${file.name} is longer than ${file.size} bytes`);
    bytes.set(value, done);
    done += value.length;
    const percent = Math.floor((done * 100) / file.size);
    if (percent !== told) {
      told = percent;
      self.postMessage({ ticket, fetched: done, total: file.size, name: file.name });
    }
  }
  return done === bytes.length ? bytes : bytes.subarray(0, done);
}
