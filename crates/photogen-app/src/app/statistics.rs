//! The Statistics panel on the right: everything `photogen simulate`
//! says about the plan.

use super::*;

impl App {
    pub(super) fn statistics_panel(&mut self, ui: &mut Ui) {
        ui.heading("Statistics");
        let Some(shown) = &self.shown else {
            ui.weak("No plan yet.");
            return;
        };
        if self.schedule.stale() || self.plan_error.is_some() {
            ui.colored_label(ui.visuals().warn_fg_color, "From earlier settings: the current ones are not planned yet.");
        }
        let r = &shown.outcome.summary.report;
        egui::ScrollArea::vertical().id_salt("statistics").show(ui, |ui| {
            // Keep text clear of the scroll bar.
            ui.set_max_width(ui.available_width() - 12.0);
            ui.label(&r.print);
            ui.label("Filaments:");
            for f in &r.filaments {
                ui.label(format!("    {f}"));
            }
            if let Some(levels) = &r.levels {
                ui.label(levels);
            }
            for line in r.sets.iter().chain(&r.level_errors) {
                ui.label(line);
            }
            if let Some(texture) = &r.texture {
                ui.label(texture);
            }
            if let Some(cutout) = &r.cutout {
                ui.label(cutout);
            }
            if let Some(hang) = &r.hang {
                ui.label(hang);
            }
            if let Some((_, words)) = &r.tab_warning {
                ui.colored_label(ui.visuals().warn_fg_color, format!("Warning: {words}"));
            }
            for line in &r.detail {
                ui.label(line);
            }
            ui.label(&r.black);
            ui.label(&r.stacks);
            ui.add_space(4.0);
            ui.label("Color error");
            egui::Grid::new("errors").num_columns(5).striped(true).show(ui, |ui| {
                for heading in ["vs", "mean", "median", "95% under", "worst"] {
                    ui.weak(heading);
                }
                ui.end_row();
                for (name, e) in &r.errors {
                    ui.label(name.as_str());
                    for value in [e.mean, e.median, e.p95, e.max] {
                        ui.label(format!("{value:.1}"));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.label(&r.total);
            if let Some(changes) = &r.changes {
                ui.add(egui::Label::new(RichText::new(changes).color(ui.visuals().warn_fg_color)).wrap());
            }
            for line in &r.pauses {
                ui.label(line);
            }
            if let Some(none) = &r.no_loading {
                ui.add(egui::Label::new(RichText::new(none).color(ui.visuals().warn_fg_color)).wrap());
            }
            egui::CollapsingHeader::new(format!("Layers ({})", r.layers.len())).id_salt("layers").show(ui, |ui| {
                ui.label(&r.layers_heading);
                for l in &r.layers {
                    ui.label(format!("{}: {} regions, {} small; {}", l.number, l.regions, l.small, l.shares));
                }
            });
        });
    }
}
