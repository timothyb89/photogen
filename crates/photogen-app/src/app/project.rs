//! A print's project on the planning screen: what an export keeps in its
//! 3MF of the plan's photo, maps, levels, filaments and settings
//! (`photogen_io::project`), and the opening of such a file again, which
//! puts all of it back on screen as it was when the print was exported.
//!
//! The filaments come back by label and are planned with the library's
//! values as they are now; where those are not the values the print was
//! planned with, the screen says which have changed and how.
//!
//! A file exported without its pictures names its photo, depth map and
//! shading map and holds the rest. Opened, it waits for its photo: the
//! next photo opened, if it is the very one, brings the print back; and a
//! depth map or shading map opened after that is said to be, or not to be,
//! the one the print was planned with.

use photogen_core::filament::Filament;

use super::*;
use crate::host::{Kept, Opened, Photo, Project, Reference};

/// The maps a print opened from a file without its pictures was planned
/// with, as that file names them, until each is opened.
#[derive(Default)]
pub(super) struct Expected {
    /// The file the print was opened from.
    from: String,
    depth: Option<Reference>,
    shading: Option<Reference>,
}

/// The pictures of `project` that an export without them names and does
/// not hold, in words for its report.
pub(super) fn pictures_of(project: &Project) -> Vec<String> {
    let named = |what: &str, name: Option<&String>| match name {
        Some(name) => format!("{what} ({name})"),
        None => what.to_string(),
    };
    let mut pictures = vec![named("the photo", project.photo.here().map(|photo| &photo.name))];
    if project.depth.is_some() {
        pictures.push(named("the depth map", project.depth_name.as_ref()));
    }
    if project.shading.is_some() {
        pictures.push(named("the shading map", project.shading_name.as_ref()));
    }
    pictures
}

/// The name of the file a map was opened from or saved to.
fn map_name(path: &Path) -> String {
    // A browser's download is known by its name and a word saying so.
    file_name(path).trim_end_matches(" (downloaded)").to_string()
}

impl App {
    /// What the plan on screen was made from, to keep in its exported file
    /// under `title`: none unless that plan is of the inputs as they are.
    pub(super) fn project(&self, title: &str, framed: bool) -> Option<Project> {
        if !self.planned_and_current() {
            return None;
        }
        let (path, image) = self.image.as_ref()?;
        let (inputs, shown) = (self.inputs.as_ref()?, self.shown.as_ref()?);
        let name = file_name(path);
        // The photo's own file where it is at hand; the picture otherwise.
        let photo = match &self.image_source {
            Some(bytes) => Photo { name, bytes: bytes.clone() },
            None => Photo::of_image(name, image),
        };
        let depth_name = match self.depth.as_ref().map(|(source, _)| source) {
            Some(MapSource::File(path)) | Some(MapSource::Made { saved: Some(path), .. }) => Some(map_name(path)),
            _ => None,
        };
        Some(Project {
            title: title.to_string(),
            photo: Kept::Here(photo),
            depth: self.depth.as_ref().map(|(_, depth)| Kept::Here(depth.clone())),
            depth_name,
            mask: self.mask.as_ref().map(|(_, mask)| mask.clone()),
            shading: self.shading.as_ref().map(|(_, light)| Kept::Here(light.clone())),
            shading_name: self.shading.as_ref().map(|(path, _)| map_name(path)),
            levels: self.levels_on_screen(),
            filaments: shown.outcome.set.clone(),
            settings: inputs.settings.clone(),
            framed,
        })
    }

    /// Whether exports leave the photo, the depth map and the shading map
    /// out of their files, which then only name them.
    pub fn set_leave_out_pictures(&mut self, leave_out: bool) {
        self.leave_out_pictures = leave_out;
    }

    /// Takes a photo opened by itself, in place of the one on screen.
    pub(super) fn take_image(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        image: Arc<LinearImage>,
        preview: egui::ColorImage,
        source: Option<Arc<Vec<u8>>>,
    ) {
        self.image_preview = Some(ctx.load_texture("image", preview, texture_options()));
        self.image = Some((path, image));
        self.image_source = source;
        self.loads[0] += 1;
        self.view = View::FIT;
    }

    /// Takes a photo opened while a print waits for its own: the very
    /// photo brings the print back, and any other is opened by itself,
    /// with the reason said.
    pub(super) fn photo_while_waiting(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        image: Arc<LinearImage>,
        preview: egui::ColorImage,
        source: Option<Arc<Vec<u8>>>,
    ) {
        let Some((from, mut project)) = self.waiting.take() else {
            return self.take_image(ctx, path, image, preview, source);
        };
        if source.as_ref().is_some_and(|bytes| project.take_photo(bytes)) {
            return self.open_project(ctx, from, Opened { project: *project, photo: Some((image, preview)) });
        }
        let wanted = project.photo.named().map(Reference::words).unwrap_or_default();
        self.note(
            true,
            format!(
                "{} is not {wanted}, the photo {} was planned from, so it was opened on its own. To continue the print, open the 3MF again and then its photo.",
                file_name(&path),
                file_name(&from)
            ),
        );
        self.take_image(ctx, path, image, preview, source);
    }

    /// Puts the project of an exported print, read from the 3MF at `path`,
    /// on screen in place of what is there: its photo, maps, levels,
    /// filaments and settings. A print whose file names its photo and does
    /// not hold it waits for that photo to be opened, the screen as it was.
    pub(super) fn open_project(&mut self, ctx: &egui::Context, path: PathBuf, opened: Opened) {
        let Opened { project, photo } = opened;
        let (Some((image, preview)), Kept::Here(_)) = (photo, &project.photo) else {
            let wanted = project.photo.named().map(Reference::words).unwrap_or_default();
            self.note(false, format!("{} was exported without its photo. Open {wanted} to continue this print.", file_name(&path)));
            self.waiting = Some((path, Box::new(project)));
            return;
        };
        let Project { photo, depth, depth_name, mask, shading, shading_name, levels, filaments, settings, framed, .. } = project;
        let Kept::Here(photo) = photo else { return };
        self.waiting = None;
        self.expected = Expected::default();
        self.take_image(ctx, PathBuf::from(&photo.name), image, preview, Some(photo.bytes));
        self.map_said.remove(&MapKind::Depth);
        self.map_said.remove(&MapKind::Subject);
        // Each map under the name of the file it came from, where it had
        // one; a map the file only names is waited for.
        let mut expected = Expected { from: file_name(&path), ..Expected::default() };
        let depth = match depth {
            Some(Kept::Here(depth)) => {
                let source = match depth_name {
                    Some(name) => MapSource::File(name.into()),
                    None => MapSource::Made { crop: None, saved: None, picked: false },
                };
                Some((source, depth))
            }
            Some(Kept::Named(reference)) => {
                expected.depth = Some(reference);
                None
            }
            None => None,
        };
        self.set_depth(depth);
        self.set_mask(mask.map(|mask| (MapSource::File(path.clone()), mask)));
        let shading = match shading {
            Some(Kept::Here(light)) => Some((shading_name.map_or_else(|| path.clone(), PathBuf::from), light)),
            Some(Kept::Named(reference)) => {
                expected.shading = Some(reference);
                None
            }
            None => None,
        };
        self.set_shading(shading);
        self.take_levels(levels, &path, true);

        // The print's own filaments, by label; those only a level uses
        // came with the levels.
        let own = settings.print_set.unwrap_or(filaments.len()).min(filaments.len());
        self.choice = Choice { chosen: filaments[..own].iter().map(Filament::label).collect(), ..Choice::default() };
        self.choice.take_positions(&settings);
        self.positions = None;
        if settings.printer != self.settings.printer {
            self.note(false, format!("Switched the printer to the {}, which this print was exported for.", settings.printer.name));
        }
        // The levels are on screen with their masks, which is where the
        // job takes them from.
        self.settings = Settings { levels: Vec::new(), print_set: None, ..settings };
        self.framed = framed;
        self.opened_with = Some(filaments);
        self.rebuild_maps();
        let maps: Vec<String> = [("depth map", &expected.depth), ("shading map", &expected.shading)]
            .iter()
            .filter_map(|(what, reference)| Some(format!("the {what} {}", reference.as_ref()?.words())))
            .collect();
        self.expected = expected;
        match maps.is_empty() {
            true => self.note(false, format!("Opened {} as it was exported.", file_name(&path))),
            false => self.note(
                false,
                format!(
                    "Opened {}, which names {} but does not hold {them}. Open {them} to plan this print as it was exported.",
                    file_name(&path),
                    maps.join(" and "),
                    them = if maps.len() == 1 { "it" } else { "them" }
                ),
            ),
        }
    }

    /// Says whether a depth map just taken is the one a print opened
    /// without it was planned with.
    pub(super) fn say_if_expected_depth(&mut self) {
        let (Some(reference), Some((_, depth))) = (&self.expected.depth, &self.depth) else {
            return;
        };
        let same = (reference.width, reference.height) == (depth.width, depth.height)
            && photogen_io::project::depth_digest(depth) == reference.sha256;
        let said = self.say_expected("depth map", same, reference.words());
        if same {
            self.expected.depth = None;
        }
        self.note(!same, said);
    }

    /// Says whether a shading map just taken is the one a print opened
    /// without it was planned with.
    pub(super) fn say_if_expected_shading(&mut self) {
        let (Some(reference), Some((_, light))) = (&self.expected.shading, &self.shading) else {
            return;
        };
        let same = (reference.width, reference.height) == (light.width, light.height)
            && photogen_io::project::picture_digest(light) == reference.sha256;
        let said = self.say_expected("shading map", same, reference.words());
        if same {
            self.expected.shading = None;
        }
        self.note(!same, said);
    }

    fn say_expected(&self, what: &str, same: bool, wanted: String) -> String {
        let from = &self.expected.from;
        match same {
            true => format!("This is the {what} {from} was planned with."),
            false => format!("This is not {wanted}, the {what} {from} was planned with, so the plan will differ from the exported one."),
        }
    }

    /// Once the library is read, says which filaments of a print just
    /// opened have other values in it now than the print was planned with.
    pub(super) fn step_opened(&mut self) {
        if self.library.is_none() {
            return;
        }
        let (Some(then), Some(library)) = (self.opened_with.take(), &self.library) else {
            return;
        };
        let changed = changed_since(&then, library);
        if !changed.is_empty() {
            self.note(
                false,
                format!(
                    "Some filaments in the library have changed since this print was planned, and it is now planned with the library's values: {}.",
                    changed.join("; ")
                ),
            );
        }
    }
}

/// For each filament of `then`, the filaments a print was planned with,
/// whose values in `library` are now others, what has changed, in words:
/// its TD, its color, its measured optics, or that it is not there at all.
pub(super) fn changed_since(then: &[Filament], library: &Library) -> Vec<String> {
    then.iter()
        .filter_map(|was| {
            let label = was.label();
            let Some(now) = library.filaments.iter().find(|f| f.label() == label) else {
                return Some(format!("{label} is not in the library"));
            };
            let mut what = Vec::new();
            if now.td_mm != was.td_mm {
                what.push(format!("TD {} then, {} now", was.td_mm, now.td_mm));
            }
            if now.color != was.color {
                what.push(format!("color {} then, {} now", to_hex(was.color), to_hex(now.color)));
            }
            if now.measured != was.measured {
                what.push(
                    match (&was.measured, &now.measured) {
                        (Some(_), None) => "measured optics then, none now",
                        (None, Some(_)) => "no measured optics then, measured now",
                        _ => "measured again since",
                    }
                    .to_string(),
                );
            }
            (!what.is_empty()).then(|| format!("{label} ({})", what.join(", ")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Calls, answer, frame, own_library, planned, started};
    use super::*;
    use photogen_io::levels::{SavedLevel, SavedSet};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The job planned once the screen has settled after `time`.
    fn job_after(ctx: &egui::Context, app: &mut App, calls: &Rc<RefCell<Calls>>, time: f64) -> Job {
        frame(ctx, app, time);
        frame(ctx, app, time + 0.5);
        calls.borrow().jobs.last().cloned().expect("planned")
    }

    #[test]
    fn an_exported_print_keeps_what_it_was_planned_from_and_opens_again_as_it_was() {
        // A print from a photo's own file, with a depth map, a shading map
        // too large to keep whole, a level with filaments of its own, a
        // crop and settings that are not the defaults.
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        let six = crate::report::tests::six();
        answer(&calls, own_library(six.clone()));
        let file = photogen_io::picture_png(&crate::pictures::tests::image(60, 45));
        answer(&calls, crate::host::opened("frog.png".into(), file.clone(), None).unwrap());
        let nearness = (0..108).map(|i| (i * 601) as f32 / 65535.0).collect();
        answer(&calls, Event::Depth { path: "depth.png".into(), depth: DepthMap::new(12, 9, nearness).unwrap() });
        answer(&calls, Event::Shading { path: "light.png".into(), shading: crate::pictures::tests::image(1024, 768) });
        let own = SavedSet { filaments: vec!["Test White".into(), "Test Red".into()], base: Some("Test Red".into()), cover: Vec::new() };
        let level = SavedLevel { filaments: Some(own), ..SavedLevel::new("top", 0.96, crate::pictures::tests::middle(60, 45)) };
        answer(&calls, Event::Levels { path: "levels.json".into(), levels: vec![level] });
        frame(&ctx, &mut app, 0.05);
        app.settings_mut().crop = Some([0.1, 0.0, 0.9, 1.0]);
        app.settings_mut().dither = 0.4;
        app.set_framed(true);
        let job = job_after(&ctx, &mut app, &calls, 1.0);
        assert!(job.maps.depth.is_some() && job.maps.shading.is_some() && job.maps.objects.len() == 1);

        // Nothing is kept of a plan that is not on screen yet.
        app.export(Some("early.3mf".into()));
        assert!(calls.borrow().export_projects.is_empty());
        let result = planned(&job);
        answer(&calls, result);
        frame(&ctx, &mut app, 1.6);
        assert!(app.planned_and_current(), "{:?}, {} jobs", app.plan_error(), calls.borrow().jobs.len());
        app.export(Some("frog.3mf".into()));
        let project = calls.borrow().export_projects.last().cloned().flatten().expect("the export keeps its project");
        let photo = project.photo.here().unwrap();
        assert_eq!((project.title.as_str(), photo.name.as_str(), project.framed), ("frog", "frog.png", true));
        assert_eq!(*photo.bytes, file);
        assert_eq!((&project.settings, &project.filaments), (&job.settings, &job.set));
        let held = |depth: &Option<Kept<DepthMap>>| depth.as_ref().and_then(Kept::here).cloned();
        assert_eq!((held(&project.depth), project.shading.as_ref().and_then(Kept::here)), (job.maps.depth.clone(), job.maps.shading.as_ref()));
        assert_eq!((project.depth_name.as_deref(), project.shading_name.as_deref()), (Some("depth.png"), Some("light.png")));
        assert_eq!(calls.borrow().export_pictures, [true]);
        assert_eq!(project.levels.iter().map(|l| l.mask.clone()).collect::<Vec<_>>(), job.maps.objects);

        // The file, as the host writes it: the print, what was planned and
        // the project.
        let outcome = app.outcome().unwrap();
        let exported = outcome.planned.as_ref().unwrap().export(&outcome.set, "frog", false).unwrap();
        let request = ExportRequest {
            ticket: 0,
            planned: None,
            set: outcome.set.clone(),
            title: "frog".into(),
            framed: false,
            project: Some(project.clone()),
            pictures: true,
        };
        let written = request.with_project(exported.threemf.clone()).unwrap();
        assert_eq!(photogen_io::project::description_from_3mf(&written).unwrap(), Some(exported.description));

        // Opened on another screen, which has another photo, other
        // filaments and the default settings, it is planned as it was.
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        answer(&calls, own_library(six.clone()));
        frame(&ctx, &mut app, 0.05);
        app.settings_mut().texture_mm = 1.5;
        answer(&calls, crate::host::opened("prints/frog.3mf".into(), written.clone(), None).unwrap());
        let again = job_after(&ctx, &mut app, &calls, 1.0);
        assert_eq!((&again.settings, &again.set), (&job.settings, &job.set));
        assert_eq!((&*again.image, &*again.maps), (&*job.image, &*job.maps));
        assert!(app.framed);
        assert_eq!(app.messages.last().unwrap().1, "Opened frog.3mf as it was exported.");
        // Exported again, it keeps the photo's own file under its own name.
        let result = planned(&again);
        answer(&calls, result);
        frame(&ctx, &mut app, 1.6);
        app.export(Some("again.3mf".into()));
        let kept = calls.borrow().export_projects.last().cloned().flatten().unwrap();
        assert_eq!(*kept, *project);

        // Where the library's values are no longer those it was planned
        // with, the screen says which, and plans with the library's.
        let (ctx, mut app, calls) = started();
        let mut now: Vec<Filament> = six.into_iter().filter(|f| f.name != "Red").collect();
        let cyan = now.iter_mut().find(|f| f.name == "Cyan").unwrap();
        let was = cyan.td_mm;
        cyan.td_mm = was + 1.0;
        answer(&calls, own_library(now));
        frame(&ctx, &mut app, 0.0);
        answer(&calls, crate::host::opened("frog.3mf".into(), written, None).unwrap());
        frame(&ctx, &mut app, 0.05);
        let said = &app.messages.last().unwrap().1;
        assert!(said.contains(&format!("Test Cyan (TD {was} then, {} now)", was + 1.0)), "{said}");
        assert!(said.contains("Test Red is not in the library"), "{said}");
        assert!(!said.contains("Test Black"), "{said}");

        // A 3MF that holds no project is refused, and says why.
        let plain = crate::host::opened("plain.3mf".into(), exported.threemf, None).err().map(|e| format!("{e:#}")).unwrap();
        assert!(plain.contains("Could not open plain.3mf") && plain.contains("holds no photogen project"), "{plain}");
    }

    #[test]
    fn a_print_exported_without_its_pictures_comes_back_when_its_own_photo_and_maps_are_opened() {
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        let file = photogen_io::picture_png(&crate::pictures::tests::image(60, 45));
        answer(&calls, crate::host::opened("frog.png".into(), file.clone(), None).unwrap());
        let depth = DepthMap::new(12, 9, (0..108).map(|i| (i * 601) as f32 / 65535.0).collect()).unwrap();
        answer(&calls, Event::Depth { path: "depth.png".into(), depth: depth.clone() });
        let light = crate::pictures::tests::image(1024, 768);
        answer(&calls, Event::Shading { path: "light.png".into(), shading: light.clone() });
        frame(&ctx, &mut app, 0.05);
        app.settings_mut().dither = 0.4;
        let job = job_after(&ctx, &mut app, &calls, 1.0);
        let result = planned(&job);
        answer(&calls, result);
        frame(&ctx, &mut app, 1.6);

        // Asked to leave the pictures out, which is remembered.
        app.set_leave_out_pictures(true);
        assert!(app.remembered().leave_out_pictures);
        app.export(Some("lean.3mf".into()));
        assert_eq!(calls.borrow().export_pictures, [false]);
        let project = calls.borrow().export_projects.last().cloned().flatten().unwrap();
        let outcome = app.outcome().unwrap();
        let exported = outcome.planned.as_ref().unwrap().export(&outcome.set, "frog", false).unwrap();
        let request = |pictures: bool| ExportRequest {
            ticket: 0,
            planned: None,
            set: outcome.set.clone(),
            title: "frog".into(),
            framed: false,
            project: Some(project.clone()),
            pictures,
        };
        let lean = request(false).with_project(exported.threemf.clone()).unwrap();
        assert!(lean.len() < request(true).with_project(exported.threemf.clone()).unwrap().len());
        assert_eq!(
            pictures_of(&project),
            ["the photo (frog.png)", "the depth map (depth.png)", "the shading map (light.png)"]
        );

        // Opened on another screen, it waits for its photo, the screen as
        // it was; another photo is opened by itself and ends the wait.
        let (ctx, mut app, calls) = started();
        frame(&ctx, &mut app, 0.0);
        let said = |app: &App| app.messages.last().unwrap().1.clone();
        answer(&calls, crate::host::opened("lean.3mf".into(), lean.clone(), None).unwrap());
        frame(&ctx, &mut app, 0.05);
        assert_eq!(said(&app), "lean.3mf was exported without its photo. Open frog.png (60 x 45 px) to continue this print.");
        assert_eq!(app.image.as_ref().unwrap().0, PathBuf::from("frog.jpg"));
        let other = photogen_io::picture_png(&crate::pictures::tests::image(64, 48));
        answer(&calls, crate::host::opened("other.png".into(), other, None).unwrap());
        frame(&ctx, &mut app, 0.1);
        assert!(said(&app).starts_with("other.png is not frog.png (60 x 45 px), the photo lean.3mf was planned from"), "{}", said(&app));
        assert!(app.waiting.is_none() && app.image.as_ref().unwrap().0 == Path::new("other.png"));
        assert_eq!(app.settings.dither, Settings::default().dither);

        // Opened again and given its photo, under whatever name: the print
        // is back, but for the maps the file only names.
        answer(&calls, crate::host::opened("lean.3mf".into(), lean, None).unwrap());
        answer(&calls, crate::host::opened("elsewhere/renamed.png".into(), file, None).unwrap());
        frame(&ctx, &mut app, 0.2);
        assert_eq!(
            said(&app),
            "Opened lean.3mf, which names the depth map depth.png (12 x 9 px) and the shading map light.png (768 x 576 px) \
             but does not hold them. Open them to plan this print as it was exported."
        );
        assert_eq!(app.image.as_ref().unwrap().0, PathBuf::from("frog.png"));
        let partial = job_after(&ctx, &mut app, &calls, 1.0);
        assert_eq!((partial.settings.dither, partial.maps.depth.is_some(), partial.maps.shading.is_some()), (0.4, false, false));
        assert_eq!((*partial.image == *job.image, &partial.set), (true, &job.set));
        let result = planned(&partial);
        answer(&calls, result);

        // Another depth map is said not to be the one; the very maps are
        // known, and the print is then planned as it was exported.
        answer(&calls, Event::Depth { path: "wrong.png".into(), depth: DepthMap::new(12, 9, vec![0.5; 108]).unwrap() });
        frame(&ctx, &mut app, 2.0);
        assert!(said(&app).starts_with("This is not depth.png (12 x 9 px), the depth map lean.3mf was planned with"), "{}", said(&app));
        answer(&calls, Event::Depth { path: "depth.png".into(), depth });
        frame(&ctx, &mut app, 2.1);
        assert_eq!(said(&app), "This is the depth map lean.3mf was planned with.");
        answer(&calls, Event::Shading { path: "light.png".into(), shading: light });
        frame(&ctx, &mut app, 2.2);
        assert_eq!(said(&app), "This is the shading map lean.3mf was planned with.");
        let again = job_after(&ctx, &mut app, &calls, 3.0);
        assert_eq!((&again.settings, &again.set), (&job.settings, &job.set));
        assert!(*again.image == *job.image && *again.maps == *job.maps);
        // A map opened after that is no longer measured against the print.
        answer(&calls, Event::Depth { path: "wrong.png".into(), depth: DepthMap::new(12, 9, vec![0.5; 108]).unwrap() });
        frame(&ctx, &mut app, 4.0);
        assert_eq!(said(&app), "This is the shading map lean.3mf was planned with.");
    }
}
