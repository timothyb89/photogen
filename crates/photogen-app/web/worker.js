// The worker that plans beside the page, so the page stays live. Messages
// that arrive while its program loads wait for it. The page is told when
// it is ready, or that it could not load, and then plans on its own thread.
import init, { handle } from "./photogen-worker.js";

const ready = init();
ready.then(
  () => self.postMessage({ ready: true }),
  (error) => self.postMessage({ failed: String(error) }),
);
self.onmessage = (event) => ready.then(() => handle(event.data));
