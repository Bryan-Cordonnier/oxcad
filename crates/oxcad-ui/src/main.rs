use oxcad_ui::app::App;

fn main() -> eframe::Result {
    let part = std::env::args_os().nth(1);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("oxcad")
            .with_inner_size([1280., 800.])
            // Below, the panels leave no room for the view.
            .with_min_inner_size([800., 560.]),
        ..Default::default()
    };
    eframe::run_native(
        "Oxcad",
        options,
        Box::new(|cc| {
            let mut app = App::new(cc);
            if let Some(part) = part {
                app.open(part.as_ref());
            }
            Ok(Box::new(app))
        }),
    )
}
