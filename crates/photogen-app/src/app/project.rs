//! A print's project on the planning screen: what an export keeps in its
//! 3MF of the plan's photo, maps, levels, filaments and settings
//! (`photogen_io::project`), and the opening of such a file again, which
//! puts all of it back on screen as it was when the print was exported.
//!
//! The filaments come back by label and are planned with the library's
//! values as they are now; where those are not the values the print was
//! planned with, the screen says which have changed and how.

use photogen_core::filament::Filament;

use super::*;
use crate::host::{Opened, Photo, Project};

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
        Some(Project {
            title: title.to_string(),
            photo,
            depth: self.depth.as_ref().map(|(_, depth)| depth.clone()),
            mask: self.mask.as_ref().map(|(_, mask)| mask.clone()),
            shading: self.shading.as_ref().map(|(_, light)| light.clone()),
            levels: self.levels_on_screen(),
            filaments: shown.outcome.set.clone(),
            settings: inputs.settings.clone(),
            framed,
        })
    }

    /// Puts the project of an exported print, read from the 3MF at `path`,
    /// on screen in place of what is there: its photo, maps, levels,
    /// filaments and settings.
    pub(super) fn open_project(&mut self, ctx: &egui::Context, path: PathBuf, opened: Opened) {
        let Opened { project, image, preview } = opened;
        let Project { photo, depth, mask, shading, levels, filaments, settings, framed, .. } = project;
        self.image_preview = Some(ctx.load_texture("image", preview, texture_options()));
        self.image = Some((PathBuf::from(&photo.name), image));
        self.image_source = Some(photo.bytes);
        self.loads[0] += 1;
        self.view = View::FIT;
        self.map_said.remove(&MapKind::Depth);
        self.map_said.remove(&MapKind::Subject);
        self.set_depth(depth.map(|depth| (MapSource::File(path.clone()), depth)));
        self.set_mask(mask.map(|mask| (MapSource::File(path.clone()), mask)));
        self.set_shading(shading.map(|light| (path.clone(), light)));
        self.take_levels(levels, &path, true);

        // The print's own filaments, by label; those only a level uses
        // came with the levels.
        let own = settings.print_set.unwrap_or(filaments.len()).min(filaments.len());
        self.choice = Choice { chosen: filaments[..own].iter().map(Filament::label).collect(), ..Choice::default() };
        self.choice.take_positions(&settings);
        self.positions = None;
        if settings.printer != self.settings.printer {
            self.note(false, format!("This print was exported for the {}, which is now the printer", settings.printer.name));
        }
        // The levels are on screen with their masks, which is where the
        // job takes them from.
        self.settings = Settings { levels: Vec::new(), print_set: None, ..settings };
        self.framed = framed;
        self.opened_with = Some(filaments);
        self.rebuild_maps();
        self.note(false, format!("Opened {} as it was exported", file_name(&path)));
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
                    "The library's values are not those this print was planned with, and it is planned here with the library's: {}",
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
        answer(&calls, crate::host::opened("frog.png".into(), file.clone()).unwrap());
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
        assert_eq!((project.title.as_str(), project.photo.name.as_str(), project.framed), ("frog", "frog.png", true));
        assert_eq!(*project.photo.bytes, file);
        assert_eq!((&project.settings, &project.filaments), (&job.settings, &job.set));
        assert_eq!((&project.depth, &project.shading), (&job.maps.depth, &job.maps.shading));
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
        answer(&calls, crate::host::opened("prints/frog.3mf".into(), written.clone()).unwrap());
        let again = job_after(&ctx, &mut app, &calls, 1.0);
        assert_eq!((&again.settings, &again.set), (&job.settings, &job.set));
        assert_eq!((&*again.image, &*again.maps), (&*job.image, &*job.maps));
        assert!(app.framed);
        assert_eq!(app.messages.last().unwrap().1, "Opened frog.3mf as it was exported");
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
        answer(&calls, crate::host::opened("frog.3mf".into(), written).unwrap());
        frame(&ctx, &mut app, 0.05);
        let said = &app.messages.last().unwrap().1;
        assert!(said.contains(&format!("Test Cyan (TD {was} then, {} now)", was + 1.0)), "{said}");
        assert!(said.contains("Test Red is not in the library"), "{said}");
        assert!(!said.contains("Test Black"), "{said}");

        // A 3MF that holds no project is refused, and says why.
        let plain = crate::host::opened("plain.3mf".into(), exported.threemf).err().map(|e| format!("{e:#}")).unwrap();
        assert!(plain.contains("opening plain.3mf") && plain.contains("holds no photogen project"), "{plain}");
    }
}
