//! The inference runtime, behind the little this crate needs from one: read
//! an ONNX file, run it on one image-shaped input, hand back the first
//! output's values. Kept private so another runtime can replace it.

use std::path::Path;
use std::sync::{Arc, Mutex};

use tract_onnx::prelude::*;
use tract_onnx::tract_core::transform::{NodeFilter, build_float_translator};

use crate::{Error, Step, Watch};

type Plan = Arc<TypedRunnableModel>;

/// A model read from its file. The graph is fixed to an input size when it
/// first runs at that size, and the result kept for the next photo of the
/// same size.
pub struct Model {
    graph: InferenceModel,
    ready: Mutex<Option<((usize, usize), Plan)>>,
}

fn model_error(error: impl std::fmt::Display) -> Error {
    Error::Model(format!("{error:#}"))
}

impl Model {
    pub fn read(path: &Path) -> Result<Self, Error> {
        // The files carry the shapes they were exported at; the real ones
        // follow from the input's size, so those hints are left out.
        let graph = tract_onnx::onnx()
            .with_ignore_output_shapes(true)
            .with_ignore_value_info(true)
            .model_for_path(path)
            .map_err(|e| Error::Model(format!("reading {}: {e:#}", path.display())))?;
        Ok(Self { graph, ready: Mutex::new(None) })
    }

    fn plan(&self, width: usize, height: usize) -> Result<Plan, Error> {
        let mut ready = self.ready.lock().expect("a run panicked");
        if let Some((size, plan)) = ready.as_ref()
            && *size == (width, height)
        {
            return Ok(plan.clone());
        }
        let mut graph = self
            .graph
            .clone()
            .with_input_fact(0, f32::fact([1, 3, height, width]).into())
            .map_err(model_error)?
            .into_typed()
            .map_err(model_error)?;
        // A file stored at 16 bits (BiRefNet's) is worked in 32: on a
        // desktop processor 16-bit arithmetic here is ten times slower, and
        // it strays from what the model gives in other runtimes.
        build_float_translator(DatumType::F16, DatumType::F32, NodeFilter::default())
            .transform(&mut graph)
            .map_err(model_error)?;
        let graph = graph.into_optimized().map_err(model_error)?;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let options = RunOptions {
            executor: Some(tract_linalg::multithread::Executor::multithread(threads)),
            ..RunOptions::default()
        };
        let plan = graph.into_runnable_with_options(&options).map_err(model_error)?;
        *ready = Some(((width, height), plan.clone()));
        Ok(plan)
    }

    /// Runs the model on `input`, laid out (1, 3, `height`, `width`), and
    /// returns its first output's values in order. Asks `watch` after each
    /// operation whether to go on.
    pub fn run(&self, input: Vec<f32>, width: usize, height: usize, watch: Watch) -> Result<Vec<f32>, Error> {
        let plan = self.plan(width, height)?;
        let total = plan.order_without_consts().len();
        let input: Tensor = tract_ndarray::Array4::from_shape_vec((1, 3, height, width), input)
            .map_err(model_error)?
            .into();
        let mut state = plan.spawn().map_err(model_error)?;
        let mut done = 0;
        let mut stopped = false;
        let outputs = state.run_plan_with_eval(tvec!(input.into()), |context, op_state, node, inputs| {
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
        let outputs = outputs.map_err(model_error)?;
        let first = outputs.first().ok_or_else(|| Error::Model("the model gave no output".into()))?;
        Ok(first.to_plain_array_view::<f32>().map_err(model_error)?.iter().copied().collect())
    }
}
