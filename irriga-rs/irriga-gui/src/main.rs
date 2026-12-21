//! irriga-gui – interface gráfica (egui 0.38). DONO: Codex C.
struct App;
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.label("irriga-gui: em construção (Codex C)");
    }
}
fn main() -> eframe::Result<()> {
    eframe::run_native("irriga", eframe::NativeOptions::default(), Box::new(|_cc| Ok(Box::new(App))))
}
