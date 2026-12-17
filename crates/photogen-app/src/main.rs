//! The planning screen: a window on the desktop, or a page in a browser.

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use std::path::PathBuf;

    use clap::Parser;
    use eframe::egui;
    use photogen_app::app::{App, Remembered, Startup};
    use photogen_app::native::{MULTISAMPLING, Native, read_settings};

    #[derive(Parser)]
    #[command(name = "photogen-app", version, about = "Plan multi-filament photo prints on screen")]
    struct Args {
        /// Image to open
        image: Option<PathBuf>,
        /// A depth map of the image, as a grayscale picture in which lighter is
        /// nearer; flat prints can then rise to follow the scene
        #[arg(long, value_name = "FILE")]
        depth: Option<PathBuf>,
        /// Print only the subject, cut to its outline: a grayscale picture of
        /// the same view as the image, white where the subject is and black
        /// elsewhere
        #[arg(long, value_name = "FILE")]
        keep: Option<PathBuf>,
        /// A shading map of the image, a picture of the light on the scene
        /// (`uv run tools/shading_map.py` makes one); hard shadows are then
        /// lifted before planning
        #[arg(long, value_name = "FILE")]
        shading: Option<PathBuf>,
        /// Objects on levels of their own: a levels file saved by the app, or
        /// one object's mask as a level
        #[arg(long, value_name = "FILE")]
        levels: Option<PathBuf>,
        /// Filament library, photogen's own or a HueForge library JSON
        /// [default: your own library, or HueForge's personal one if you have not made one]
        #[arg(long, value_name = "FILE")]
        library: Option<PathBuf>,
        /// Measured filament optics to use in place of estimates from color and
        /// TD [default: calibration.json here, if there is one]
        #[arg(long, value_name = "FILE")]
        calibration: Option<PathBuf>,
        /// Filaments to print with, comma separated; each must match one library entry
        #[arg(long, value_delimiter = ',')]
        filaments: Vec<String>,
        /// Settings to start from, as saved by the app (JSON); fields left out
        /// take their defaults
        #[arg(long, value_name = "FILE")]
        settings: Option<PathBuf>,
        /// Export the first plan made to this 3MF, as "Export 3MF…" would
        #[arg(long, value_name = "FILE")]
        export: Option<PathBuf>,
        /// Start from the defaults, ignoring what was remembered from the last run
        #[arg(long)]
        fresh: bool,
    }

    pub fn main() -> anyhow::Result<()> {
        let args = Args::parse();
        let settings = args.settings.as_deref().map(read_settings).transpose()?;
        let startup = Startup {
            image: args.image,
            depth: args.depth,
            mask: args.keep,
            shading: args.shading,
            levels: args.levels,
            library: args.library,
            calibration: args.calibration,
            filaments: args.filaments,
            settings,
            export: args.export,
            ..Startup::default()
        };
        let fresh = args.fresh;
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("photogen")
                .with_inner_size([1600.0, 1000.0])
                .with_min_inner_size([1000.0, 600.0])
                .with_drag_and_drop(true),
            // Four samples a pixel smooth the 3D view's edges, which egui
            // draws as plain triangles with no blending of their own;
            // everything else egui already smooths itself.
            multisampling: MULTISAMPLING,
            ..Default::default()
        };
        eframe::run_native(
            "photogen",
            options,
            Box::new(move |cc| {
                let remembered: Option<Remembered> =
                    if fresh { None } else { cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)) };
                let host = Native::new(cc.egui_ctx.clone());
                Ok(Box::new(App::new(Box::new(host), remembered, startup)))
            }),
        )
        .map_err(|e| anyhow::anyhow!("{e}"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> anyhow::Result<()> {
    desktop::main()
}

/// In a browser the page's script calls this once the program is loaded.
#[cfg(target_arch = "wasm32")]
fn main() {
    photogen_app::web::start();
}
