//! The inference runtime, behind the little this crate needs from one: read
//! an ONNX file, run it on inputs of given shapes, hand back the outputs'
//! values. Kept private so another runtime can replace it.

use std::path::Path;
use std::sync::{Arc, Mutex};

use tract_onnx::prelude::*;
use tract_onnx::tract_core::transform::{NodeFilter, build_float_translator};

use crate::{Error, Step, Watch};

type Plan = Arc<TypedRunnableModel>;

/// One input's or output's values, in order, with its shape.
pub struct Values {
    pub shape: Vec<usize>,
    pub values: Vec<f32>,
}

/// A model read from its file. The graph is fixed to its inputs' shapes when
/// it first runs at them, and the result kept for the next run at the same
/// shapes: the last `keep` of them.
pub struct Model {
    graph: InferenceModel,
    threads: usize,
    keep: usize,
    ready: Mutex<Vec<(Vec<Vec<usize>>, Plan)>>,
}

/// Every processor the system offers: one in a browser without threads.
fn all_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

fn model_error(error: impl std::fmt::Display) -> Error {
    Error::Model(format!("{error:#}"))
}

impl Model {
    /// Reads a model of one image input that runs on every processor the
    /// system offers and keeps one prepared size.
    pub fn read(path: &Path) -> Result<Self, Error> {
        Self::read_with(path, &[], all_threads(), 1)
    }

    /// [`Model::read`] from the file's bytes.
    pub fn read_bytes(bytes: &[u8]) -> Result<Self, Error> {
        Self::from_bytes(bytes, &[], all_threads(), 1)
    }

    /// Reads a model that gives only the outputs named in `outputs` (all of
    /// them when it is empty), runs on `threads` threads and keeps `keep`
    /// prepared shapes.
    pub fn read_with(path: &Path, outputs: &[&str], threads: usize, keep: usize) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        Self::from_bytes(&bytes, outputs, threads, keep).map_err(|e| match e {
            Error::Model(why) => Error::Model(format!("reading {}: {why}", path.display())),
            e => e,
        })
    }

    /// [`Model::read_with`] from the file's bytes, already in memory, as a
    /// browser has them.
    pub fn from_bytes(mut bytes: &[u8], outputs: &[&str], threads: usize, keep: usize) -> Result<Self, Error> {
        // The files carry the shapes they were exported at; the real ones
        // follow from the inputs, so those hints are left out.
        let mut graph = tract_onnx::onnx()
            .with_ignore_output_shapes(true)
            .with_ignore_value_info(true)
            .model_for_read(&mut bytes)
            .map_err(model_error)?;
        if !outputs.is_empty() {
            graph = graph.with_outputs_by_name(outputs).map_err(model_error)?;
        }
        Ok(Self { graph, threads: threads.max(1), keep: keep.max(1), ready: Mutex::new(Vec::new()) })
    }

    fn plan(&self, shapes: &[Vec<usize>]) -> Result<Plan, Error> {
        let mut ready = self.ready.lock().expect("a run panicked");
        if let Some(at) = ready.iter().position(|(s, _)| s == shapes) {
            let found = ready.remove(at);
            let plan = found.1.clone();
            ready.push(found);
            return Ok(plan);
        }
        let mut graph = self.graph.clone();
        for (ix, shape) in shapes.iter().enumerate() {
            graph.set_input_fact(ix, f32::fact(shape).into()).map_err(model_error)?;
        }
        let mut graph = graph.into_typed().map_err(model_error)?;
        // A file stored at 16 bits (BiRefNet's) is worked in 32: on a
        // desktop processor 16-bit arithmetic here is ten times slower, and
        // it strays from what the model gives in other runtimes.
        build_float_translator(DatumType::F16, DatumType::F32, NodeFilter::default())
            .transform(&mut graph)
            .map_err(model_error)?;
        let graph = graph.into_optimized().map_err(model_error)?;
        let options = RunOptions {
            executor: Some(tract_linalg::multithread::Executor::multithread(self.threads)),
            ..RunOptions::default()
        };
        let plan = graph.into_runnable_with_options(&options).map_err(model_error)?;
        if ready.len() >= self.keep {
            ready.remove(0);
        }
        ready.push((shapes.to_vec(), plan.clone()));
        Ok(plan)
    }

    /// Runs the model on `input`, laid out (1, 3, `height`, `width`), and
    /// returns its first output's values in order. Asks `watch` after each
    /// operation whether to go on.
    pub fn run(&self, input: Vec<f32>, width: usize, height: usize, watch: Watch) -> Result<Vec<f32>, Error> {
        let input = Values { shape: vec![1, 3, height, width], values: input };
        let mut outputs = self.run_all(vec![input], watch)?;
        if outputs.is_empty() {
            return Err(Error::Model("the model gave no output".into()));
        }
        Ok(outputs.swap_remove(0).values)
    }

    /// Runs the model on `inputs`, in the order the file declares them, and
    /// returns every output it gives. Asks `watch` after each operation
    /// whether to go on.
    pub fn run_all(&self, inputs: Vec<Values>, watch: Watch) -> Result<Vec<Values>, Error> {
        let shapes: Vec<Vec<usize>> = inputs.iter().map(|i| i.shape.clone()).collect();
        let plan = self.plan(&shapes)?;
        let total = plan.order_without_consts().len();
        let tensors = inputs
            .into_iter()
            .map(|i| {
                tract_ndarray::ArrayD::from_shape_vec(tract_ndarray::IxDyn(&i.shape), i.values)
                    .map(|a| Tensor::from(a).into())
                    .map_err(model_error)
            })
            .collect::<Result<TVec<TValue>, Error>>()?;
        let mut state = plan.spawn().map_err(model_error)?;
        let mut done = 0;
        let mut stopped = false;
        let outputs = state.run_plan_with_eval(tensors, |context, op_state, node, inputs| {
            if !watch(Step::Running { done, total }) {
                stopped = true;
                anyhow::bail!("stopped");
            }
            done += 1;
            tract_onnx::tract_core::plan::eval(context, op_state, node, inputs)
        });
        if stopped {
            return Err(Error::Stopped);
        }
        outputs
            .map_err(model_error)?
            .iter()
            .map(|output| {
                let view = output.to_plain_array_view::<f32>().map_err(model_error)?;
                Ok(Values { shape: view.shape().to_vec(), values: view.iter().copied().collect() })
            })
            .collect()
    }
}
