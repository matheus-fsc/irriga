use egui::{Color32, Frame, Margin, RichText, Stroke, Ui, Vec2};

pub const FUNDO: Color32 = Color32::from_rgb(21, 25, 30);
pub const PAINEL: Color32 = Color32::from_rgb(29, 35, 41);
pub const CARTAO: Color32 = Color32::from_rgb(37, 44, 52);
pub const BORDA: Color32 = Color32::from_rgb(54, 64, 75);
pub const TEXTO: Color32 = Color32::from_rgb(232, 236, 239);
pub const SUAVE: Color32 = Color32::from_rgb(160, 172, 185);
pub const VERDE: Color32 = Color32::from_rgb(76, 175, 122);
pub const AMARELO: Color32 = Color32::from_rgb(230, 181, 74);
pub const VERMELHO: Color32 = Color32::from_rgb(224, 96, 90);
pub const AZUL: Color32 = Color32::from_rgb(74, 163, 223);

pub fn aplicar(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = FUNDO;
    v.window_fill = PAINEL;
    v.window_stroke = Stroke::new(1.0, BORDA);
    v.widgets.noninteractive.bg_fill = PAINEL;
    v.widgets.noninteractive.fg_stroke.color = SUAVE;
    v.override_text_color = Some(TEXTO);
    v.widgets.inactive.bg_fill = CARTAO;
    v.widgets.inactive.weak_bg_fill = CARTAO;
    v.widgets.hovered.bg_fill = BORDA;
    v.widgets.hovered.weak_bg_fill = BORDA;
    v.extreme_bg_color = FUNDO;
    v.selection.bg_fill = Color32::from_rgb(37, 75, 105);
    v.selection.stroke = Stroke::new(1.0, TEXTO);
    v.hyperlink_color = AZUL;
    v.warn_fg_color = AMARELO;
    v.error_fg_color = VERMELHO;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(7.0, 6.0);
        s.spacing.button_padding = Vec2::new(8.0, 4.0);
        s.interaction.selectable_labels = false;
    });
}

pub fn painel() -> Frame {
    Frame::new().fill(PAINEL).inner_margin(Margin::same(13))
}

pub fn secao(ui: &mut Ui, titulo: &str) {
    ui.add_space(7.0);
    ui.label(RichText::new(titulo).size(13.0).strong().color(TEXTO));
    ui.separator();
}

pub fn suave(texto: impl Into<String>) -> RichText {
    RichText::new(texto).size(11.5).color(SUAVE)
}

/// Textos vindos de projetos e catálogos (nome, fonte, observação) sem travessão na tela.
pub fn sem_travessao(texto: &str) -> String {
    texto
        .replace(" – ", ", ")
        .replace(" — ", ", ")
        .replace(['–', '—'], "-")
}

pub fn nivel(valor: f64, bom: f64, aceitavel: f64) -> Color32 {
    if valor >= bom {
        VERDE
    } else if valor >= aceitavel {
        AMARELO
    } else {
        VERMELHO
    }
}

pub fn pressao(p: f64, minima: f64) -> Color32 {
    nivel(p, 25.0, minima)
}

pub fn cadeado(ui: &mut Ui) {
    let (r, resposta) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    pintar_cadeado(ui.painter(), r.center());
    resposta.on_hover_text("Travado");
}

pub fn pintar_cadeado(p: &egui::Painter, c: egui::Pos2) {
    let arco = egui::Rect::from_center_size(c - Vec2::new(0.0, 2.5), Vec2::new(6.0, 6.0));
    p.rect_stroke(arco, 3, Stroke::new(1.2, AMARELO), egui::StrokeKind::Inside);
    let corpo = egui::Rect::from_center_size(c + Vec2::new(0.0, 2.0), Vec2::new(10.0, 7.0));
    p.rect_filled(corpo, 1, AMARELO);
    p.circle_filled(corpo.center(), 1.0, FUNDO);
}
