//! The Statistics panel on the right: the plan's numbers in groups under
//! headings, the same numbers `photogen simulate` prints.

use super::*;
use crate::report::{Facts, HangFacts, Kind as Made};
use crate::ui::table::{self, Column};
use crate::ui::{self, Kind, Section, theme};
use egui::{Align, Label, Layout};
use photogen_core::job::SMALL_REGION_MM2;
use theme::color;

impl App {
    pub(super) fn statistics_panel(&mut self, ui: &mut Ui) {
        let Some(shown) = &self.shown else {
            ui::notice(ui, Kind::Note, "No plan yet.");
            return;
        };
        if self.schedule.stale() || self.plan_error.is_some() {
            ui::notice(ui, Kind::Warning, "These are from earlier settings. The current ones are not planned yet.");
            ui.add_space(theme::PAD / 2.0);
        }
        let r = &shown.outcome.summary.report;
        let f = &r.facts;
        print_section(ui, f);
        color_section(ui, r);
        work_section(ui, r);
        filaments_section(ui, f);
        levels_section(ui, f);
        cutout_section(ui, r);
        texture_section(ui, f);
        relief_section(ui, f);
        light_section(ui, f);
        layers_section(ui, r);
    }
}

/// The print's size, resolution and layers.
fn print_section(ui: &mut Ui, f: &Facts) {
    let p = &f.print;
    Section::new("stats print", "Print").show(ui, |ui| {
        let mode = match f.kind {
            Made::Flat => "Flat",
            Made::Relief => "Relief",
            Made::RearLit => "Rear-lit",
        };
        value(ui, "Mode", "", mode);
        let size_help = match (p.cut_from_mm, p.height_mm) {
            (Some(_), Some(_)) => "The piece's width, depth and height, its border and tallest point included.",
            (Some(_), None) => "The piece's width and depth, its border included.",
            (None, Some(_)) => "The print's width, depth and height, its tallest point included.",
            (None, None) => "The print's width and depth.",
        };
        value(ui, "Size", size_help, &size_words(f));
        if let Some([w, h]) = p.cut_from_mm {
            value(ui, "Cut from", "The picture the piece is cut from.", &format!("{w:.0} x {h:.0} mm"));
        }
        value(ui, "Pixels", "Pixels across and down.", &format!("{} x {} px", p.pixels[0], p.pixels[1]));
        value(ui, "Pixel size", "The width of each square pixel.", &format!("{} mm", p.pixel_mm));
        match f.kind {
            Made::Flat => value(ui, "Color layers", "Layers that hold color, over the base.", &p.layers.to_string()),
            Made::Relief => value(ui, "Color layers", "The most layers any column has over the base.", &format!("up to {}", p.layers)),
            Made::RearLit => value(ui, "Layers", "The most layers any column has, the base's among them.", &format!("up to {}", p.layers)),
        }
        value(ui, "Layer height", "", &format!("{} mm", p.layer_mm));
        match &p.base_of {
            Some(of) => {
                value(ui, "Base", "", &format!("{:.2} mm", p.base_mm));
                value(ui, "Carrier", "The filament of the base, which lies toward the light.", of);
            }
            None => value(ui, "Base", "", &format!("{} mm", p.base_mm)),
        }
        if let Some(frame) = p.frame_mm {
            value(ui, "Frame", "The frame around the picture, for the holder's slots.", &format!("{frame} mm"));
        }
    });
}

/// The size as the status bar's headline gives it: a cutout's piece to a
/// tenth of a mm, a rectangle to the mm, and the height where it varies.
fn size_words(f: &Facts) -> String {
    let p = &f.print;
    let tall = p.height_mm.map_or(String::new(), |t| format!(" x {t:.2}"));
    match p.cut_from_mm {
        Some(_) => format!("{:.1} x {:.1}{tall} mm", p.size_mm[0], p.size_mm[1]),
        None => format!("{:.0} x {:.0}{tall} mm", p.size_mm[0], p.size_mm[1]),
    }
}

/// How near the print's colors come to the picture's, and what colors it
/// can print.
fn color_section(ui: &mut Ui, r: &Report) {
    let c = &r.facts.color;
    let help = "How far the print's predicted colors are from the photo's, pixel by pixel. About 2 is just noticeable.";
    Section::new("stats color", "Color error").help(help).show(ui, |ui| {
        let figure = |v: f32| format!("{v:.1}");
        let widths: Vec<f32> = [("Mean", 0), ("Median", 1), ("95%", 2), ("Worst", 3)]
            .iter()
            .map(|&(heading, i)| {
                let values = r.errors.iter().map(|(_, e)| figure([e.mean, e.median, e.p95, e.max][i]));
                width_of(ui, heading, values)
            })
            .collect();
        let mut builder = table::table(ui, "stats errors").vscroll(false).column(Column::remainder().clip(true));
        for width in widths {
            builder = builder.column(Column::exact(width));
        }
        builder
            .header(table::HEADING, |mut row| {
                row.col(|ui| table::heading(ui, "Against"));
                row.col(|ui| heading_right(ui, "Mean", "The mean, pixel by pixel."));
                row.col(|ui| heading_right(ui, "Median", "Half the pixels are under this."));
                row.col(|ui| heading_right(ui, "95%", "95% of the pixels are under this."));
                row.col(|ui| heading_right(ui, "Worst", "The largest of any pixel."));
            })
            .body(|mut body| {
                for (i, (name, e)) in r.errors.iter().enumerate() {
                    let short = c.against.get(i).map_or(name.as_str(), String::as_str);
                    let help = match short {
                        "Photo" => "The photo, cropped to the print's pixels, with the shading the settings keep.",
                        "Target" => "The photo with its lightness fitted to the printable range, which the planner aims for.",
                        _ => "The picture with its tones fitted to the light the columns pass.",
                    };
                    body.row(table::ROW, |mut row| {
                        row.col(|ui| {
                            ui.add(Label::new(short).truncate()).on_hover_text(help);
                        });
                        for v in [e.mean, e.median, e.p95, e.max] {
                            row.col(|ui| number(ui, &figure(v)));
                        }
                    });
                }
            });
        ui.add_space(ui.spacing().item_spacing.y);
        if let (Some(colors), Some([dark, light])) = (c.colors, c.lightness) {
            value(ui, "Printable colors", "Distinct colors the filaments can print as they are arranged.", &colors.to_string());
            value(ui, "Lightness", "The darkest and lightest of them, as seen, out of 100.", &format!("{dark:.0} to {light:.0}"));
        }
        match c.black {
            Some(black) => {
                let help = format!(
                    "The print's darkest tone reflects {:.1}% of the light. Colors are judged as the print is seen, with that taken for black.",
                    100.0 * black
                );
                value(ui, "Black level", &help, &format!("{:.1}%", 100.0 * black));
            }
            None => {
                let words = "Colors are judged lit from behind. The bare base is taken for white, and the picture's tones are fitted to the light the columns pass.";
                ui::notice(ui, Kind::Note, words);
            }
        }
        match r.facts.kind {
            Made::RearLit => value(ui, "Columns used", "Distinct columns of filament the picture uses.", &c.stacks.to_string()),
            _ => value(ui, "Stacks used", "Distinct stacks of filament the picture uses.", &c.stacks.to_string()),
        }
    });
}

/// The tool changes and regions, what changes cost on this printer, and
/// each pause for filaments to be changed.
fn work_section(ui: &mut Ui, r: &Report) {
    let f = &r.facts;
    let w = &f.work;
    let title = if f.pauses.is_empty() { "Tool changes" } else { "Tool changes and pauses" };
    Section::new("stats work", title).show(ui, |ui| {
        let help = match f.kind {
            Made::RearLit => "One for each filament in each layer.",
            _ => "One for each filament in each color layer.",
        };
        value(ui, "Changes", help, &w.tool_changes.to_string());
        value(ui, "Regions", "Patches of one filament, counted layer by layer.", &w.regions.to_string());
        value(ui, "Small regions", &format!("Regions under {SMALL_REGION_MM2} mm²."), &w.small.to_string());
        if let Some(changes) = &r.changes {
            ui::notice(ui, Kind::Warning, changes);
        }
        if let Some(none) = &r.no_loading {
            ui::notice(ui, Kind::Warning, none);
        }
        if !f.pauses.is_empty() {
            ui::notice(ui, Kind::Note, "Filaments are numbered as in the slicer.");
        }
        let count = f.pauses.len();
        for (i, pause) in f.pauses.iter().enumerate() {
            let label = format!("Pause {} of {count}", i + 1);
            value(ui, &label, "The height the print stands at when it pauses for filaments to be changed.", &format!("{:.2} mm", pause.height_mm));
            for (number, out, put_in) in &pause.changes {
                let (text, help) = match out {
                    Some(out) => (format!("{out} to {put_in}"), "Take the first out and put the second in."),
                    None => (put_in.clone(), "Put this in."),
                };
                words(ui, &format!("Filament {number}"), help, &text);
            }
        }
    });
}

/// The filaments, in the order they were given, and how they are arranged.
fn filaments_section(ui: &mut Ui, f: &Facts) {
    let rear_lit = f.kind == Made::RearLit;
    Section::new("stats filaments", "Filaments").show(ui, |ui| {
        let fils = &f.filaments;
        // The first column needs no room before it.
        let place = width_of(ui, "#", [fils.len().to_string()]) - theme::PAD;
        let td = width_of(ui, "TD", fils.iter().map(|fil| fil.td_mm.to_string()));
        let material = width_of(ui, "Material", fils.iter().map(|fil| fil.material.clone()));
        // A mark in the middle of its column needs no room before it.
        let base = width_of(ui, "Base", []) - theme::PAD;
        // Filaments all of one material say it once, under the list, which
        // leaves their names the room.
        let one_material = fils.first().map(|first| &first.material).filter(|m| fils.iter().all(|fil| &fil.material == *m));
        let layers = width_of(ui, "Layers", fils.iter().map(|fil| format!("{:.1}", fil.layers.unwrap_or(0.0))));
        let mut builder = table::table(ui, "stats filaments")
            .vscroll(false)
            .column(Column::exact(place))
            .column(Column::exact(theme::SMALL))
            .column(Column::remainder().clip(true))
            .column(Column::exact(theme::SMALL))
            .column(Column::exact(td));
        if one_material.is_none() {
            builder = builder.column(Column::exact(material));
        }
        builder = builder.column(Column::exact(base));
        if rear_lit {
            builder = builder.column(Column::exact(layers));
        }
        let base_help = if rear_lit { "The carrier, the base, which lies toward the light." } else { "The base slab under the colors." };
        builder
            .header(table::HEADING, |mut row| {
                row.col(|ui| heading_right(ui, "#", "Its place among the print's filaments."));
                row.col(|_| {});
                row.col(|ui| table::heading(ui, "Name"));
                row.col(|_| {});
                row.col(|ui| heading_right(ui, "TD", "Its transmission distance, in mm. Higher lets more light through."));
                if one_material.is_none() {
                    row.col(|ui| heading_apart(ui, "Material", ""));
                }
                row.col(|ui| heading_centred(ui, "Base", base_help));
                if rear_lit {
                    row.col(|ui| heading_right(ui, "Layers", "Its layers under a pixel, on average."));
                }
            })
            .body(|mut body| {
                for (i, fil) in fils.iter().enumerate() {
                    body.row(table::ROW, |mut row| {
                        row.col(|ui| number(ui, &(i + 1).to_string()));
                        row.col(|ui| swatch(ui, fil.color, &fil.name));
                        row.col(|ui| {
                            let whole = format!("{}\n{}", fil.label, photogen_core::color::to_hex(fil.color));
                            ui.add(Label::new(fil.name.as_str()).truncate()).on_hover_text(whole);
                        });
                        row.col(|ui| {
                            if fil.measured {
                                measured_mark(ui);
                            }
                        });
                        row.col(|ui| number(ui, &fil.td_mm.to_string()));
                        if one_material.is_none() {
                            row.col(|ui| {
                                ui.add_space(theme::PAD);
                                ui.add(Label::new(RichText::new(&fil.material).color(color::WEAK)).truncate());
                            });
                        }
                        row.col(|ui| {
                            if fil.base {
                                base_mark(ui, if rear_lit { "carrier" } else { "base" });
                            }
                        });
                        if let Some(layers) = fil.layers {
                            row.col(|ui| number(ui, &format!("{layers:.1}")));
                        }
                    });
                }
            });
        ui.add_space(ui.spacing().item_spacing.y);
        if let Some(material) = one_material {
            value(ui, "Material", "The material of every filament.", material);
        }
        let c = &f.color;
        if let Some(order) = &c.slab_order {
            words(ui, "Slab order", "The filaments in slabs, bottom to top.", &order.join(", "));
        }
        if f.kind == Made::Flat && !c.never_on_top.is_empty() {
            words(ui, "Never on top", "Filaments kept under others, never on the surface.", &c.never_on_top.join(", "));
        }
        if let Some(lit) = &f.rear_lit
            && !lit.unmeasured.is_empty()
        {
            let said = format!(
                "No measured optics for {}. Its colors here come from its library color and TD.",
                lit.unmeasured.join(", ")
            );
            ui::notice(ui, Kind::Note, &said);
        }
    });
}

/// For a print with levels: each level's share, height and color error,
/// then the filaments of each level that has its own.
fn levels_section(ui: &mut Ui, f: &Facts) {
    if f.levels.is_empty() {
        return;
    }
    let of = if f.cutout.is_some() { "subject" } else { "picture" };
    let errors = f.levels.iter().any(|l| l.error.is_some());
    Section::new("stats levels", "Levels").show(ui, |ui| {
        let levels = &f.levels;
        let share = width_of(ui, "Share", levels.iter().map(|l| share_words(l.share)));
        let height = width_of(ui, "Height", levels.iter().map(|l| format!("{:.2} mm", l.height_mm)));
        let layers = width_of(ui, "Layers", levels.iter().map(|l| l.layers.to_string()));
        let error = width_of(ui, "Error", levels.iter().map(|l| format!("{:.1}", l.error.unwrap_or(0.0))));
        let mut builder = table::table(ui, "stats levels")
            .vscroll(false)
            .column(Column::exact(theme::SMALL))
            .column(Column::remainder().clip(true))
            .column(Column::exact(share))
            .column(Column::exact(height))
            .column(Column::exact(layers));
        if errors {
            builder = builder.column(Column::exact(error));
        }
        builder
            .header(table::HEADING, |mut row| {
                row.col(|_| {});
                row.col(|ui| table::heading(ui, "Level"));
                row.col(|ui| heading_right(ui, "Share", &format!("Its share of the {of}.")));
                row.col(|ui| heading_right(ui, "Height", "How far it rises above the ground."));
                row.col(|ui| heading_right(ui, "Layers", "Its height in layers."));
                if errors {
                    row.col(|ui| heading_right(ui, "Error", "The mean color error against the photo over it."));
                }
            })
            .body(|mut body| {
                for (i, level) in f.levels.iter().enumerate() {
                    let name = level_title(i, &level.name);
                    body.row(table::ROW, |mut row| {
                        row.col(|ui| {
                            if i > 0 {
                                swatch(ui, pictures::level_color(i), &name);
                            }
                        });
                        row.col(|ui| {
                            ui.add(Label::new(name.as_str()).truncate());
                        });
                        row.col(|ui| number(ui, &share_words(level.share)));
                        let (_, height) = row.col(|ui| number(ui, &format!("{:.2} mm", level.height_mm)));
                        if let Some(texture) = level.texture_mm {
                            height.on_hover_text(format!("Texture rises up to {texture:.2} mm over it."));
                        }
                        row.col(|ui| number(ui, &level.layers.to_string()));
                        if errors {
                            row.col(|ui| number(ui, &level.error.map_or(String::new(), |e| format!("{e:.1}"))));
                        }
                    });
                }
            });
        ui.add_space(ui.spacing().item_spacing.y);
        let textured: Vec<String> = f
            .levels
            .iter()
            .enumerate()
            .filter_map(|(i, level)| level.texture_mm.map(|mm| format!("{} up to {mm:.2} mm", level_name(i, &level.name))))
            .collect();
        if !textured.is_empty() {
            ui::notice(ui, Kind::Note, &format!("Texture rises over {}.", textured.join(", ")));
        }
        for (i, set) in f.sets.iter().enumerate() {
            let title = format!("Filaments of {}", set.level);
            Section::new(&format!("stats set {i}"), &title).show(ui, |ui| {
                words(ui, "Filaments", "", &set.filaments.join(", "));
                value(ui, "Colors", "Distinct colors they print on its slab.", &set.colors.to_string());
                let [dark, light] = set.lightness;
                value(ui, "Lightness", "The darkest and lightest of them, as seen, out of 100.", &format!("{dark:.0} to {light:.0}"));
                match &set.slab {
                    Some(slab) => {
                        value(ui, "Slab", "The level's base, under its colors.", &format!("{:.2} mm of {}", slab.mm, set.base));
                        value(ui, "Slab lies on", "What shows through a slab too thin to hide it.", &slab.over);
                        let help = "How light the bare slab looks, as seen, out of 100.";
                        value(ui, "Slab lightness", help, &format!("{:.0}", slab.lightness));
                        let help = format!(
                            "How light a whole base of {} looks, as seen, out of 100. The further the slab is from it, the more of what is under the slab shows.",
                            set.base
                        );
                        value(ui, "Whole base", &help, &format!("{:.0}", slab.whole));
                    }
                    None => value(ui, "Base", "It stands on the print's base.", &set.base),
                }
                if let Some(order) = &set.slab_order {
                    words(ui, "Slab order", "Its filaments in slabs, bottom to top.", &order.join(", "));
                }
            });
        }
    });
}

/// What the panel calls the level at `i`, the ground being 0, named `name`
/// ("" for none).
fn level_name(i: usize, name: &str) -> String {
    match (i, name) {
        (0, _) => "the ground".to_string(),
        (_, "") => format!("level {i}"),
        (_, name) => name.to_string(),
    }
}

/// The level at `i` as the head of its row: "Ground", "Level 2", or its name.
fn level_title(i: usize, name: &str) -> String {
    match (i, name) {
        (0, _) => "Ground".to_string(),
        (_, "") => format!("Level {i}"),
        (_, name) => name.to_string(),
    }
}

/// For a cutout: how much it keeps, its border, and what it hangs by.
fn cutout_section(ui: &mut Ui, r: &Report) {
    let Some(c) = &r.facts.cutout else { return };
    Section::new("stats cutout", "Cutout").show(ui, |ui| {
        value(ui, "Subject", "The subject's share of the photo.", &format!("{:.1}%", 100.0 * c.share));
        value(ui, "Pieces", "The separate pieces it prints as, border included.", &c.pieces.to_string());
        let border = match &c.border_of {
            Some(of) => format!("{} mm of {of}", c.border_mm),
            None => "none".to_string(),
        };
        value(ui, "Border", "", &border);
        value(ui, "Narrowest part", "Parts of the subject narrower than this are dropped.", &format!("{} mm", c.min_width_mm));
        if let Some(hang) = &r.facts.hang {
            hang_rows(ui, hang);
        }
        if let Some((_, words)) = &r.tab_warning {
            ui::notice(ui, Kind::Warning, words);
        }
    });
}

/// What a cutout hangs by, and where.
fn hang_rows(ui: &mut Ui, h: &HangFacts) {
    let by = match h.kind {
        Hang::Hole => "a hole",
        Hang::Loop => "a loop",
        Hang::Tab => "a tab",
        Hang::None => return,
    };
    value(ui, "Hangs by", "", by);
    let opening = if h.kind == Hang::Loop { "Opening" } else { "Hole" };
    value(ui, opening, "Its diameter.", &format!("{:.1} mm", h.hole_mm));
    let at = format!("{:.1}, {:.1} mm", h.at_mm[0], h.at_mm[1]);
    value(ui, "Center", "From the piece's left and its top.", &at);
    match h.kind {
        Hang::Hole => value(ui, "Wall", "The narrowest wall between the hole and the outline.", &format!("{:.1} mm", h.wall_mm)),
        Hang::Loop => value(ui, "Ring", "The width of the ring around the opening.", &format!("{:.1} mm", h.wall_mm)),
        _ => value(ui, "Tab", "The width of the tab around the hole.", &format!("{:.1} mm", h.wall_mm)),
    }
    if h.kind != Hang::Hole {
        let help = if h.kind == Hang::Loop {
            format!("How tall the loop stands where it is clear of the piece, base included. That is {} layers on the base.", h.layers)
        } else {
            format!("How tall the tab's top stands, base included. That is {} layers on the base.", h.layers)
        };
        value(ui, "Stands", &help, &format!("{:.2} mm", h.stands_mm));
    }
    if h.moved {
        ui::notice(ui, Kind::Note, "There was no room on the line toward the subject's center, so the hole is at the nearest place with room.");
    }
}

/// How far the base rises under the colors.
fn texture_section(ui: &mut Ui, f: &Facts) {
    let Some(t) = &f.texture else { return };
    let title = if t.levels { "Levels and texture" } else { "Texture" };
    Section::new("stats texture", title).help("How far the base rises under the colors.").show(ui, |ui| {
        let help = format!("The most it rises, {} layers.", t.tallest_layers);
        value(ui, "Tallest rise", &help, &format!("{:.2} mm", t.tallest_mm));
        let help = if f.cutout.is_some() { "Its mean rise over the subject." } else { "" };
        value(ui, "Mean rise", help, &format!("{:.2} mm", t.mean_mm));
    });
}

/// For a relief: its ramps and how tall it stands.
fn relief_section(ui: &mut Ui, f: &Facts) {
    let Some(relief) = &f.relief else { return };
    Section::new("stats relief", "Relief").show(ui, |ui| {
        let ramps = &relief.ramps;
        let layers_of = |slabs: &[(String, usize)]| slabs.iter().map(|(_, n)| n).sum::<usize>();
        let tallest = ramps.iter().map(|ramp| layers_of(&ramp.slabs)).max().unwrap_or(0).max(1);
        let place = width_of(ui, "Ramp", [ramps.len().to_string()]) - theme::PAD;
        let share = width_of(ui, "Share", ramps.iter().map(|ramp| format!("{:.0}%", 100.0 * ramp.share)));
        let layers = width_of(ui, "Layers", ramps.iter().map(|ramp| layers_of(&ramp.slabs).to_string()));
        table::table(ui, "stats ramps")
            .vscroll(false)
            .column(Column::exact(place))
            .column(Column::exact(share))
            .column(Column::exact(layers))
            .column(Column::remainder())
            .header(table::HEADING, |mut row| {
                row.col(|ui| heading_right(ui, "Ramp", "Counted from the bottom."));
                row.col(|ui| heading_right(ui, "Share", "Its share of the photo."));
                row.col(|ui| heading_right(ui, "Layers", "Its layers up to the tallest column that uses it."));
                row.col(|ui| heading_apart(ui, "Filaments", "Its filaments bottom to top, in their colors. Hover for the numbers."));
            })
            .body(|mut body| {
                for (i, ramp) in ramps.iter().enumerate() {
                    let said: Vec<String> = ramp.slabs.iter().map(|(name, n)| format!("{n} x {name}")).collect();
                    let said = if said.is_empty() { "bare base".to_string() } else { said.join(", ") };
                    let color_of = |name: &str| f.filaments.iter().find(|fil| fil.name == name).map_or([0, 0, 0], |fil| fil.color);
                    let parts: Vec<([u8; 3], f64)> =
                        ramp.slabs.iter().map(|(name, n)| (color_of(name), *n as f64 / tallest as f64)).collect();
                    body.row(table::ROW, |mut row| {
                        row.col(|ui| number(ui, &(i + 1).to_string()));
                        row.col(|ui| number(ui, &format!("{:.0}%", 100.0 * ramp.share)));
                        row.col(|ui| number(ui, &layers_of(&ramp.slabs).to_string()));
                        row.col(|ui| {
                            ui.add_space(theme::PAD);
                            bar(ui, &parts, &said);
                        });
                    });
                }
            });
        ui.add_space(ui.spacing().item_spacing.y);
        value(ui, "Mean height", "Over the base.", &format!("{:.2} mm", relief.mean_mm));
        value(ui, "Tallest", "Over the base.", &format!("{:.2} mm", relief.tallest_mm));
    });
}

/// For a print lit from behind: the light it passes and how tall it
/// stands.
fn light_section(ui: &mut Ui, f: &Facts) {
    let Some(lit) = &f.rear_lit else { return };
    Section::new("stats light", "Light").show(ui, |ui| {
        let [red, green, blue] = lit.passes.map(|p| 100.0 * p);
        let passes = format!("{red:.0}%, {green:.0}%, {blue:.0}%");
        value(ui, "Base passes", "The share of red, green and blue light the bare base passes.", &passes);
        let help = "How many times darker in green the frame, the darkest column, is than the bare base.";
        value(ui, "Frame contrast", help, &format!("{:.0} x", lit.contrast));
        value(ui, "Mean height", "", &format!("{:.2} mm", lit.mean_mm));
        value(ui, "Tallest", "", &format!("{:.2} mm", lit.most_mm));
        ui::notice(ui, Kind::Note, "Mount it bed side toward the light.");
    });
}

/// Each printed layer, bottom to top: its regions, and its filaments as a
/// bar of their shares.
fn layers_section(ui: &mut Ui, r: &Report) {
    let title = format!("Layers ({})", r.layers.len());
    Section::new("stats layers", &title).default_open(false).show(ui, |ui| {
        let lines = &r.layers;
        let layer = width_of(ui, "Layer", lines.iter().map(|l| l.number.to_string()));
        let regions = width_of(ui, "Regions", lines.iter().map(|l| l.regions.to_string()));
        let small = width_of(ui, "Small", lines.iter().map(|l| l.small.to_string()));
        table::table(ui, "stats layers")
            .vscroll(false)
            .column(Column::exact(layer))
            .column(Column::exact(regions))
            .column(Column::exact(small))
            .column(Column::remainder())
            .header(table::HEADING, |mut row| {
                row.col(|ui| heading_right(ui, "Layer", "Counted from the bottom."));
                row.col(|ui| heading_right(ui, "Regions", "Patches of one filament."));
                row.col(|ui| heading_right(ui, "Small", &format!("Regions under {SMALL_REGION_MM2} mm².")));
                row.col(|ui| heading_apart(ui, "Filaments", "Each filament's share of the layer, in its color. Hover for the numbers."));
            })
            .body(|mut body| {
                for line in &r.layers {
                    body.row(table::ROW, |mut row| {
                        row.col(|ui| number(ui, &line.number.to_string()));
                        row.col(|ui| number(ui, &line.regions.to_string()));
                        row.col(|ui| number(ui, &line.small.to_string()));
                        let colors = &r.facts.filaments;
                        let parts: Vec<([u8; 3], f64)> =
                            line.parts.iter().map(|&(fil, share)| (colors.get(fil).map_or([0, 0, 0], |fil| fil.color), share)).collect();
                        row.col(|ui| {
                            ui.add_space(theme::PAD);
                            bar(ui, &parts, &line.shares);
                        });
                    });
                }
            });
    });
}

/// A row of the panel: what a number is, in the label column, and the
/// number at the right, where the numbers above and below it end too.
fn value(ui: &mut Ui, label: &str, help: &str, text: &str) {
    ui::prop::row(ui, label, help, |ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Label::new(text).truncate());
        });
    });
}

/// A row whose value is a list of names, which may take more than one
/// line: it wraps within the value's column and keeps to its right edge.
fn words(ui: &mut Ui, label: &str, help: &str, text: &str) {
    let width = ui.available_width();
    let label_width = theme::LABEL.min(width * 0.45);
    let gap = ui.spacing().item_spacing.x;
    let line = ui.text_style_height(&egui::TextStyle::Body);
    let response = ui
        .horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(label_width, theme::ROW), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(vec2(label_width, theme::ROW));
                ui.add(Label::new(RichText::new(label).color(color::WEAK)).truncate().selectable(false));
            });
            ui.allocate_ui_with_layout(vec2(width - label_width - gap, theme::ROW), Layout::top_down(Align::Max), |ui| {
                ui.set_min_size(vec2(width - label_width - gap, theme::ROW));
                ui.add_space(((theme::ROW - line) / 2.0).max(0.0));
                ui.add(Label::new(text).wrap());
            });
        })
        .response;
    if !help.is_empty() {
        response.on_hover_text(help);
    }
}

/// A level's share of the picture, as the levels' line words it.
fn share_words(share: f64) -> String {
    format!("{:.1}%", 100.0 * share)
}

/// The width of a column that holds `texts` under `heading`, with the
/// cell's margins and, before it, room to keep it apart from the column
/// at its left.
fn width_of(ui: &Ui, heading: &str, texts: impl IntoIterator<Item = String>) -> f32 {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let measure = |text: String, font: egui::FontId| ui.painter().layout_no_wrap(text, font, color::TEXT).size().x;
    let widest = texts.into_iter().map(|text| measure(text, body.clone())).fold(measure(heading.to_string(), theme::small_font()), f32::max);
    widest.ceil() + 2.0 * f32::from(table::CELL_MARGIN) + theme::PAD
}

/// A number in a column, at the column's right.
fn number(ui: &mut Ui, text: &str) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(text);
    });
}

/// A column's heading at the right of its column, as its numbers are.
fn heading_right(ui: &mut Ui, text: &str, help: &str) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| table::heading_with_help(ui, text, help));
}

/// A column's heading set apart from a column of numbers at its left, as
/// the text under it is.
fn heading_apart(ui: &mut Ui, text: &str, help: &str) {
    ui.add_space(theme::PAD);
    match help {
        "" => table::heading(ui, text),
        help => table::heading_with_help(ui, text, help),
    }
}

/// A column's heading in the middle of its column, over a mark.
fn heading_centred(ui: &mut Ui, text: &str, help: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    if ui.is_rect_visible(rect) {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, theme::small_font(), color::WEAK);
    }
    response.on_hover_text(help);
}

/// The mark of the filament that makes the base, in the middle of its
/// column; `name` is what a screen reader calls it.
fn base_mark(ui: &mut Ui, name: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::ROW), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), theme::SMALL / 3.0, color::ACCENT);
    }
    response.on_hover_text(format!("The {name}."));
}

/// A square of a filament's or a level's color, named for a screen reader.
fn swatch(ui: &mut Ui, [r, g, b]: [u8; 3], name: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(theme::SMALL, theme::SMALL), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("color of {name}")));
    if ui.is_rect_visible(rect) {
        let corner = egui::CornerRadius::same(2);
        ui.painter().rect_filled(rect, corner, Color32::from_rgb(r, g, b));
        // A rim, so that a black filament shows on the dark panel.
        ui.painter().rect_stroke(rect, corner, egui::Stroke::new(1.0, color::BORDER), egui::StrokeKind::Inside);
    }
}

/// The mark of a filament measured from a printed chart, as the Filaments
/// panel marks it.
fn measured_mark(ui: &mut Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(theme::SMALL, theme::ROW), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "measured"));
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), theme::SMALL / 4.0, color::GOOD);
    }
    response.on_hover_text("Measured from a printed chart.");
}

/// Filaments as a bar, each as wide as its share of the whole in its own
/// color, what is left bare; `said` gives the numbers on hovering.
fn bar(ui: &mut Ui, parts: &[([u8; 3], f64)], said: &str) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), theme::SMALL), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, color::WELL);
        let mut left = rect.left();
        for &([r, g, b], share) in parts {
            let right = left + rect.width() * share as f32;
            painter.rect_filled(Rect::from_x_y_ranges(left..=right, rect.y_range()), 0.0, Color32::from_rgb(r, g, b));
            left = right;
        }
        painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, color::BORDER), egui::StrokeKind::Inside);
    }
    response.on_hover_text(said);
}
