//! What a browser page hands to the worker that plans for it, and what
//! comes back, as plain data; and the worker's side of it. A page has one
//! thread, so planning there holds the screen; a worker runs beside it and
//! answers in messages. Nothing here touches the browser, so it is tested
//! on the desktop; `web.rs` and `web_worker.rs` carry the messages.
//!
//! The image and the maps are the large parts. They are sent once and kept
//! by the worker under a number that changes when they do, so a plan asks
//! only for its filaments and settings, and the worker keeps the last plan
//! it made, to export it without planning again.

use std::sync::Arc;

use photogen_core::cutout::SubjectMask;
use photogen_core::filament::Filament;
use photogen_core::job::{Maps, Settings};
use photogen_core::raster::LinearImage;
use photogen_core::recipe::StackConfig;
use photogen_core::suggest::SuggestOptions;
use photogen_core::texture::DepthMap;
use photogen_core::watch::Stage;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::host::{Job, Printed, Summary};
use crate::pictures::printed_extent;
use crate::suggestions::{SuggestJob, Suggested};

/// The bytes of `value`, compactly (postcard).
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    postcard::to_allocvec(value).expect("plain data always encodes")
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    postcard::from_bytes(bytes).map_err(|e| format!("a message between the page and its worker was garbled: {e}"))
}

/// One map of the image: its size and a value per pixel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapData {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

/// A picture in linear light: its size and a color per pixel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureData {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 3]>,
}

/// The depth map, shading map, subject mask and the masks of objects on
/// levels that go with the image, as plain data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapsData {
    pub depth: Option<MapData>,
    pub shading: Option<PictureData>,
    pub keep: Option<MapData>,
    pub objects: Vec<MapData>,
}

impl MapsData {
    pub fn of(maps: &Maps) -> Self {
        Self {
            depth: maps.depth.as_ref().map(|d| MapData { width: d.width, height: d.height, values: d.nearness.clone() }),
            shading: maps.shading.as_ref().map(|s| PictureData { width: s.width, height: s.height, pixels: s.pixels.clone() }),
            keep: maps.keep.as_ref().map(mask_data),
            objects: maps.objects.iter().map(mask_data).collect(),
        }
    }

    pub fn into_maps(self) -> Result<Maps, String> {
        let depth = self.depth.map(|d| DepthMap::new(d.width, d.height, d.values)).transpose();
        let keep = self.keep.map(|k| SubjectMask::new(k.width, k.height, k.values)).transpose();
        let shading = match self.shading {
            Some(s) if s.width == 0 || s.pixels.len() != s.width * s.height => {
                return Err("the shading map's pixels do not fill its size".into());
            }
            Some(s) => Some(LinearImage { width: s.width, height: s.height, pixels: s.pixels }),
            None => None,
        };
        let objects = self.objects.into_iter().map(|o| SubjectMask::new(o.width, o.height, o.values)).collect::<Result<_, _>>();
        Ok(Maps {
            depth: depth.map_err(|e| e.to_string())?,
            shading,
            keep: keep.map_err(|e| e.to_string())?,
            objects: objects.map_err(|e| e.to_string())?,
        })
    }
}

fn mask_data(mask: &SubjectMask) -> MapData {
    MapData { width: mask.width, height: mask.height, values: mask.coverage.clone() }
}

/// A plan asked for: the image and maps are the ones the worker holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanRequest {
    pub set: Vec<Filament>,
    #[serde(with = "as_json")]
    pub settings: Settings,
}

/// Settings cross as the text of a settings file. Some of their fields
/// are left out when empty, as a settings file leaves them out (how many
/// filaments are the print's own, a level's name and own filaments), and
/// postcard, which reads fields by their place, would read the next field
/// in a missing one's place.
mod as_json {
    use photogen_core::job::Settings;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(settings: &Settings, to: S) -> Result<S::Ok, S::Error> {
        serde_json::to_string(settings).map_err(serde::ser::Error::custom)?.serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Settings, D::Error> {
        serde_json::from_str(&String::deserialize(from)?).map_err(serde::de::Error::custom)
    }
}

/// A ranking of filament sets asked for, of the image the worker holds,
/// judged by its subject mask when `keep` says so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankRequest {
    pub library: Vec<Filament>,
    pub candidates: Vec<usize>,
    pub config: StackConfig,
    pub set_size: usize,
    pub results: usize,
    pub required: Vec<usize>,
    pub sample_size: usize,
    pub crop: Option<[f64; 4]>,
    pub keep: bool,
    pub buy: bool,
    pub offered: Vec<Filament>,
}

impl RankRequest {
    pub fn of(job: &SuggestJob) -> Self {
        let o = &job.options;
        Self {
            library: job.library.clone(),
            candidates: job.candidates.clone(),
            config: job.config,
            set_size: o.set_size,
            results: o.results,
            required: o.required.clone(),
            sample_size: o.sample_size,
            crop: o.crop,
            keep: o.keep.is_some(),
            buy: job.buy,
            offered: job.offered.clone(),
        }
    }

    /// The ranking as the screen asked it, of `image` and `keep`.
    pub fn into_job(self, ticket: u64, image: Arc<LinearImage>, keep: Option<SubjectMask>) -> SuggestJob {
        let options = SuggestOptions {
            set_size: self.set_size,
            results: self.results,
            required: self.required,
            sample_size: self.sample_size,
            crop: self.crop,
            keep: if self.keep { keep } else { None },
        };
        SuggestJob { ticket, library: self.library, candidates: self.candidates, image, config: self.config, options, buy: self.buy, offered: self.offered }
    }
}

/// The subject mask a ranking is judged by, as plain data to send.
pub fn ranking_mask(job: &SuggestJob) -> MapsData {
    MapsData { depth: None, shading: None, keep: job.options.keep.as_ref().map(mask_data), objects: Vec::new() }
}

/// An exported print as the page hands it to the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportedFile {
    pub threemf: Vec<u8>,
    /// Width and depth of what is printed, and its height, in mm.
    pub size_mm: [f64; 3],
    /// For a print that pauses for filaments to be changed, the sheet the
    /// person printing it follows, as text (`Sheet::text`).
    pub sheet: Option<String>,
}

impl ExportedFile {
    /// What the page hands the user of `exported`.
    pub fn of(exported: photogen_core::job::Exported) -> Self {
        let volume = &exported.volume;
        let [width, depth] = printed_extent(volume);
        Self {
            size_mm: [width as f64 * volume.pixel_mm, depth as f64 * volume.pixel_mm, volume.thickness_mm()],
            sheet: exported.sheet.as_ref().map(photogen_core::swaps::Sheet::text),
            threemf: exported.threemf,
        }
    }
}

/// What the worker is asked to do.
pub enum Request {
    /// Keep this image for the plans and rankings that follow.
    Image { generation: u64, image: LinearImage },
    /// Keep these maps for the plans and rankings that follow.
    Maps { generation: u64, maps: MapsData },
    Plan { ticket: u64, image: u64, maps: u64, plan: PlanRequest },
    /// Export the plan made with `ticket`, planning it again as `again`
    /// says if it is no longer kept.
    Export { ticket: u64, title: String, framed: bool, again: Option<Again> },
    /// Rank filament sets of the image held; `maps` matters only when the
    /// ranking is judged by the subject mask.
    Rank { ticket: u64, image: u64, maps: u64, rank: RankRequest },
}

/// How to make a plan again: the image and maps held, and what was asked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Again {
    pub image: u64,
    pub maps: u64,
    pub plan: PlanRequest,
}

/// What the worker answers.
#[derive(Serialize, Deserialize)]
pub enum Reply {
    /// The image or maps sent as `generation` are held, after `seconds`
    /// taking them in.
    Held { generation: u64, seconds: f64 },
    /// The plan with `ticket` has reached `stage`.
    Stage { ticket: u64, stage: Stage },
    Planned { ticket: u64, seconds: f64, result: Result<Box<Summary>, String> },
    Exported { ticket: u64, result: Result<ExportedFile, String> },
    Ranked { ticket: u64, seconds: f64, result: Result<Vec<Suggested>, String> },
}

/// The worker: what it holds between messages, and what it does with each.
#[derive(Default)]
pub struct Worker {
    image: Option<(u64, Arc<LinearImage>)>,
    maps: Option<(u64, Arc<Maps>)>,
    /// The last plan made, with its ticket and the filaments it was made
    /// with, for exporting it.
    kept: Option<(u64, Printed, Vec<Filament>)>,
}

impl Worker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Does what `request` asks, telling `reply` each answer as it comes,
    /// and reading the time in seconds from `now`.
    pub fn handle(&mut self, request: Request, now: &dyn Fn() -> f64, reply: &mut dyn FnMut(Reply)) {
        match request {
            Request::Image { generation, image } => self.image = Some((generation, Arc::new(image))),
            Request::Maps { generation, maps } => match maps.into_maps() {
                Ok(maps) => self.maps = Some((generation, Arc::new(maps))),
                // A plan of these maps will say they are missing.
                Err(_) => self.maps = None,
            },
            Request::Plan { ticket, image, maps, plan } => {
                let started = now();
                let result = self.plan(ticket, image, maps, plan, reply).map(Box::new);
                reply(Reply::Planned { ticket, seconds: now() - started, result });
            }
            Request::Export { ticket, title, framed, again } => {
                let kept = matches!(&self.kept, Some((kept, ..)) if *kept == ticket);
                let ready = match (kept, again) {
                    (true, _) => Ok(()),
                    // Planning is repeatable: the same request makes the same plan.
                    (false, Some(again)) => self.plan(ticket, again.image, again.maps, again.plan, &mut |_| {}).map(|_| ()),
                    (false, None) => Err("this plan is no longer kept for exporting; change a setting to plan it again".into()),
                };
                let result = ready.and_then(|()| {
                    let (_, planned, set) = self.kept.as_ref().ok_or("nothing is planned to export")?;
                    planned.export_file(set, &title, framed).map_err(|e| e.to_string())
                });
                reply(Reply::Exported { ticket, result });
            }
            Request::Rank { ticket, image, maps, rank } => {
                let started = now();
                let keep = match rank.keep {
                    true => self.held_maps(maps).map(|maps| maps.keep.clone()),
                    false => Ok(None),
                };
                let result = match (self.held_image(image), keep) {
                    (Ok(image), Ok(keep)) => rank.into_job(ticket, image, keep).run(),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                };
                reply(Reply::Ranked { ticket, seconds: now() - started, result });
            }
        }
    }

    fn held_image(&self, generation: u64) -> Result<Arc<LinearImage>, String> {
        match &self.image {
            Some((held, image)) if *held == generation => Ok(image.clone()),
            _ => Err("the planning worker does not hold this image".into()),
        }
    }

    fn held_maps(&self, generation: u64) -> Result<Arc<Maps>, String> {
        match &self.maps {
            Some((held, maps)) if *held == generation => Ok(maps.clone()),
            _ => Err("the planning worker does not hold these maps".into()),
        }
    }

    fn plan(
        &mut self,
        ticket: u64,
        image: u64,
        maps: u64,
        plan: PlanRequest,
        reply: &mut dyn FnMut(Reply),
    ) -> Result<Summary, String> {
        let job = Job { ticket, image: self.held_image(image)?, maps: self.held_maps(maps)?, set: plan.set, settings: plan.settings };
        // Each stage once, as the desktop shows them.
        let last = std::cell::Cell::new(None);
        let reply = std::cell::RefCell::new(reply);
        let watch = |stage: Stage| {
            if last.replace(Some(stage)) != Some(stage) {
                (reply.borrow_mut())(Reply::Stage { ticket, stage });
            }
            true
        };
        let planned = Printed::plan(&job, &watch).map_err(|e| e.to_string())?;
        let summary = planned.summary(&job);
        // Kept for exporting; the one before goes.
        self.kept = Some((ticket, planned, job.set));
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Outcome;
    use crate::pictures::tests::{filaments, image, middle};

    fn worker_with(image: &LinearImage, maps: &Maps) -> Worker {
        let mut worker = Worker::new();
        let none = &mut |_: Reply| {};
        worker.handle(Request::Image { generation: 1, image: image.clone() }, &|| 0.0, none);
        let maps = decode(&encode(&MapsData::of(maps))).unwrap();
        worker.handle(Request::Maps { generation: 1, maps }, &|| 0.0, none);
        worker
    }

    #[test]
    fn a_shading_map_crosses_to_the_worker_as_it_is() {
        let light = LinearImage { width: 3, height: 2, pixels: (0..6).map(|i| [i as f32 / 8.0, 0.5, 1.0]).collect() };
        let maps = Maps { shading: Some(light), keep: Some(middle(60, 45)), ..Maps::default() };
        let crossed: MapsData = decode(&encode(&MapsData::of(&maps))).unwrap();
        assert_eq!(crossed.clone().into_maps().unwrap(), maps);
        // One whose pixels do not fill its size is refused, not planned with.
        let short = MapsData { shading: crossed.shading.map(|s| PictureData { width: 4, ..s }), ..MapsData::default() };
        assert!(short.into_maps().is_err());
    }

    #[test]
    fn a_print_lit_from_behind_is_planned_and_exported_in_the_worker_as_beside_the_screen() {
        use crate::pictures::Picture;
        use photogen_core::job::Mode;
        use photogen_core::rearlit_job::RearLitSettings;
        let image = image(60, 45);
        let maps = Maps::default();
        // A small holder, with the white, the second filament, as the carrier.
        let rear_lit = RearLitSettings { opening_mm: [24.0, 16.0], thickness_mm: 1.5, frame_mm: 2.0, ..RearLitSettings::default() };
        let settings = Settings { mode: Mode::RearLit, base: 1, rear_lit, ..Settings::default() };
        let job = Job { ticket: 5, image: Arc::new(image.clone()), maps: Arc::new(maps.clone()), set: filaments(), settings };
        let here = Outcome::plan(&job, &photogen_core::watch::unwatched).unwrap();
        let print = here.rear_lit.clone().expect("a plan of its own kind");
        assert!(here.planned.is_none() && here.summary.rear_lit && !here.summary.cutout);

        // Its pictures are the print lit and unlit, its heights and its
        // layers from the bed up; no photo of one is read, so none "as measured".
        let pictures = &here.summary.pictures;
        assert_eq!([pictures.predicted.width(), pictures.predicted.height()], [60, 40]);
        assert!(pictures.has(Picture::Unlit) && pictures.has(Picture::Height) && pictures.has(Picture::Solid));
        assert!(!pictures.has(Picture::Measured) && !pictures.has(Picture::Shaded) && !pictures.has(Picture::Ramps));
        assert_eq!((here.summary.cells.depth, here.summary.cells.stacks.len()), (print.plan.depth, print.plan.stacks.len()));
        assert_eq!(here.summary.cells.layer(0).filter(|&f| f == 1).count(), 60 * 40, "the first layer is all carrier");

        // Its report says what `photogen rearlit` prints.
        let report = &here.summary.report;
        assert!(report.headline.starts_with("24 x 16 x 1.48 mm, lit from behind; color error "), "{}", report.headline);
        assert!(report.headline.ends_with(" tool changes"));
        assert_eq!(
            report.print,
            "Print: 24 x 16 x 1.48 mm to be lit from behind, 60 x 40 px at 0.4 mm, up to 17 layers of 0.08 mm on a 0.52 mm base of White, in a 2 mm frame"
        );
        assert!(report.filaments[1].contains("(carrier, toward the light)") && !report.filaments[0].contains("carrier"));
        assert!(report.detail[0].starts_with("The bare base passes ") && report.detail[2] == "Mount it bed side toward the light");
        assert!(report.detail[3].starts_with("No measured optics for "));
        assert_eq!((report.errors.len(), report.layers.len()), (1, 17));
        assert!(report.layers[0].shares.starts_with("White 100%") && report.layers[16].shares.contains("empty"));
        assert!(report.no_loading.is_none() && report.lines().iter().any(|l| l.starts_with("Total: ")));

        let mut worker = worker_with(&image, &maps);
        let request: PlanRequest = decode(&encode(&PlanRequest { set: job.set.clone(), settings: job.settings.clone() })).unwrap();
        let mut replies = Vec::new();
        worker.handle(Request::Plan { ticket: 5, image: 1, maps: 1, plan: request }, &|| 0.0, &mut |r| replies.push(encode(&r)));
        let replies: Vec<Reply> = replies.iter().map(|r| decode(r).unwrap()).collect();
        assert!(matches!(replies.first(), Some(Reply::Stage { stage: Stage::Sizing, .. })));
        let Some(Reply::Planned { ticket: 5, result: Ok(there), .. }) = replies.last() else { panic!("no plan came back") };
        assert_eq!(there.report, here.summary.report);
        assert_eq!(there.cells, here.summary.cells);
        assert_eq!(there.pictures.predicted, here.summary.pictures.predicted);
        assert_eq!(there.pictures.unlit, here.summary.pictures.unlit);
        assert!(there.rear_lit);

        // The worker's file is the one made beside the screen, and no
        // frame for photographing is added to it.
        let mut exported = None;
        worker.handle(Request::Export { ticket: 5, title: "frog".into(), framed: true, again: None }, &|| 0.0, &mut |r| {
            exported = Some(decode::<Reply>(&encode(&r)).unwrap());
        });
        let Some(Reply::Exported { result: Ok(file), .. }) = exported else { panic!("not exported") };
        let (volume, threemf) = print.export(&job.set, "frog").unwrap();
        assert_eq!(file.threemf, threemf);
        assert_eq!(file.size_mm, [24.0, 16.0, volume.thickness_mm()]);
        assert_eq!(file.sheet, None);
    }

    #[test]
    fn a_plan_made_in_the_worker_shows_as_one_made_beside_the_screen() {
        let image = image(60, 45);
        let maps = Maps { depth: Some(DepthMap::new(60, 45, vec![0.5; 2700]).unwrap()), keep: Some(middle(60, 45)), ..Maps::default() };
        let settings = Settings { width_mm: 16.0, texture_mm: 0.4, cutout: true, ..Settings::default() };
        let job = Job { ticket: 3, image: Arc::new(image.clone()), maps: Arc::new(maps.clone()), set: filaments(), settings };
        let here = Outcome::plan(&job, &photogen_core::watch::unwatched).unwrap();

        let mut worker = worker_with(&image, &maps);
        let request: PlanRequest = decode(&encode(&PlanRequest { set: job.set.clone(), settings: job.settings.clone() })).unwrap();
        let mut replies = Vec::new();
        worker.handle(Request::Plan { ticket: 3, image: 1, maps: 1, plan: request }, &|| 0.0, &mut |r| {
            replies.push(encode(&r));
        });
        let replies: Vec<Reply> = replies.iter().map(|r| decode(r).unwrap()).collect();
        // The stages arrive as they are reached, each once, then the plan.
        let stages: Vec<Stage> = replies.iter().filter_map(|r| match r { Reply::Stage { stage, .. } => Some(*stage), _ => None }).collect();
        assert_eq!(stages.first(), Some(&Stage::Sizing));
        assert!(stages.contains(&Stage::Texture) && stages.contains(&Stage::Cutting));
        assert!(stages.windows(2).all(|w| w[0] != w[1]));
        let Some(Reply::Planned { ticket: 3, result: Ok(there), .. }) = replies.last() else { panic!("no plan came back") };
        // What crosses is what the screen would show of a plan made beside it.
        assert_eq!(there.report, here.summary.report);
        assert_eq!(there.cells, here.summary.cells);
        assert_eq!(there.pictures.predicted, here.summary.pictures.predicted);
        assert_eq!(there.pictures.cutout, here.summary.pictures.cutout);
        assert_eq!(there.pictures.solid.size_mm, here.summary.pictures.solid.size_mm);
        assert_eq!((there.layer_height_mm, there.first_layer_mm, there.cutout), (0.08, here.summary.first_layer_mm, true));

        // The plan it keeps exports the same file as the plan made beside the screen.
        let mut exported = None;
        worker.handle(Request::Export { ticket: 3, title: "frog".into(), framed: false, again: None }, &|| 0.0, &mut |r| {
            exported = Some(decode::<Reply>(&encode(&r)).unwrap());
        });
        let Some(Reply::Exported { result: Ok(file), .. }) = exported else { panic!("not exported") };
        let direct = here.planned.unwrap().export(&job.set, "frog", false).unwrap();
        assert_eq!(file.threemf, direct.threemf);
        // A plan it no longer keeps is not exported, and says why.
        worker.handle(Request::Export { ticket: 2, title: "frog".into(), framed: false, again: None }, &|| 0.0, &mut |r| {
            assert!(matches!(r, Reply::Exported { ticket: 2, result: Err(_) }));
        });
        // A fresh worker, as after a stop, plans it again for the same file.
        let mut fresh = worker_with(&image, &maps);
        let again = Again { image: 1, maps: 1, plan: PlanRequest { set: job.set.clone(), settings: job.settings.clone() } };
        let mut replies = Vec::new();
        let export = Request::Export { ticket: 3, title: "frog".into(), framed: false, again: Some(again) };
        fresh.handle(export, &|| 0.0, &mut |r| replies.push(r));
        assert_eq!(replies.len(), 1, "no stages are told of a plan made for exporting");
        let Some(Reply::Exported { result: Ok(file), .. }) = replies.pop() else { panic!("not exported again") };
        assert_eq!(file.threemf, direct.threemf);
    }

    #[test]
    fn objects_on_levels_cross_to_the_worker_and_plan_as_beside_the_screen() {
        use photogen_core::levels::Level;
        let image = image(60, 45);
        let maps = Maps { objects: vec![middle(60, 45)], ..Maps::default() };
        let levels = vec![Level::named(0.8, "middle")];
        let settings = Settings { width_mm: 16.0, levels, ..Settings::default() };
        let job = Job { ticket: 5, image: Arc::new(image.clone()), maps: Arc::new(maps.clone()), set: filaments(), settings };
        let here = Outcome::plan(&job, &photogen_core::watch::unwatched).unwrap();
        assert!(here.summary.report.levels.is_some());

        let mut worker = worker_with(&image, &maps);
        let plan = PlanRequest { set: job.set.clone(), settings: job.settings.clone() };
        let mut there = None;
        worker.handle(Request::Plan { ticket: 5, image: 1, maps: 1, plan }, &|| 0.0, &mut |r| {
            if let Reply::Planned { result: Ok(summary), .. } = decode::<Reply>(&encode(&r)).unwrap() {
                there = Some(summary);
            }
        });
        let there = there.expect("planned in the worker");
        assert_eq!(there.report, here.summary.report);
        assert_eq!(there.pictures.levels, here.summary.pictures.levels);
        assert_eq!(there.cells, here.summary.cells);
    }

    #[test]
    fn a_level_with_filaments_of_its_own_crosses_to_the_worker_and_its_sheet_comes_back() {
        let image = image(120, 90);
        let (maps, settings) = crate::report::tests::own_level();
        let set = crate::report::tests::six();
        let job = Job { ticket: 6, image: Arc::new(image.clone()), maps: Arc::new(maps.clone()), set: set.clone(), settings };
        let here = Outcome::plan(&job, &photogen_core::watch::unwatched).unwrap();
        assert_eq!(here.summary.report.pauses.len(), 1);

        // The settings cross whole, the level's own filaments and how many
        // are the print's among them.
        let plan = PlanRequest { set: job.set.clone(), settings: job.settings.clone() };
        let crossed: PlanRequest = decode(&encode(&plan)).unwrap();
        assert_eq!(crossed, plan);
        let mut worker = worker_with(&image, &maps);
        let mut there = None;
        worker.handle(Request::Plan { ticket: 6, image: 1, maps: 1, plan: crossed }, &|| 0.0, &mut |r| {
            if let Reply::Planned { result: Ok(summary), .. } = decode::<Reply>(&encode(&r)).unwrap() {
                there = Some(summary);
            }
        });
        assert_eq!(there.expect("planned in the worker").report, here.summary.report);

        // The export comes back with the sheet of its filament changes.
        let mut exported = None;
        worker.handle(Request::Export { ticket: 6, title: "own".into(), framed: false, again: None }, &|| 0.0, &mut |r| {
            exported = Some(decode::<Reply>(&encode(&r)).unwrap());
        });
        let Some(Reply::Exported { result: Ok(file), .. }) = exported else { panic!("not exported") };
        let direct = here.planned.unwrap().export(&set, "own", false).unwrap();
        assert_eq!(file.threemf, direct.threemf);
        assert_eq!(file.sheet, direct.sheet.as_ref().map(photogen_core::swaps::Sheet::text));
        assert!(file.sheet.as_ref().is_some_and(|text| text.contains("put in Test Red")), "{:?}", file.sheet);
    }

    #[test]
    fn a_plan_of_an_image_the_worker_does_not_hold_is_refused() {
        let mut worker = Worker::new();
        let plan = PlanRequest { set: filaments(), settings: Settings::default() };
        let mut answer = None;
        worker.handle(Request::Plan { ticket: 1, image: 7, maps: 7, plan }, &|| 0.0, &mut |r| answer = Some(r));
        assert!(matches!(answer, Some(Reply::Planned { ticket: 1, result: Err(_), .. })));
    }

    #[test]
    fn a_ranking_in_the_worker_is_the_ranking_beside_the_screen() {
        let image = image(60, 45);
        let library = photogen_core::filament::Library { filaments: filaments() };
        let settings = Settings { cutout: true, crop: Some([0.1, 0.0, 0.9, 1.0]), ..Settings::default() };
        // What could be bought is asked too, and crosses with the rest.
        let ask = crate::suggestions::Ask { set_size: 2, buy: true, ..crate::suggestions::Ask::new(4) };
        let job = SuggestJob::new(&library, &ask, Arc::new(image.clone()), &settings, Some(&middle(60, 45))).unwrap();
        let here = job.run().unwrap();
        assert!(here.iter().any(|s| s.buy.is_some()));

        let mut worker = Worker::new();
        let none = &mut |_: Reply| {};
        worker.handle(Request::Image { generation: 1, image }, &|| 0.0, none);
        worker.handle(Request::Maps { generation: 4, maps: ranking_mask(&job) }, &|| 0.0, none);
        let rank = decode(&encode(&RankRequest::of(&job))).unwrap();
        let mut answer = None;
        worker.handle(Request::Rank { ticket: 9, image: 1, maps: 4, rank }, &|| 0.0, &mut |r| answer = Some(r));
        let Some(Reply::Ranked { ticket: 9, result: Ok(there), .. }) = answer else { panic!("not ranked") };
        assert_eq!(there, here);
    }
}
