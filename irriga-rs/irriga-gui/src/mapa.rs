use egui::{
    pos2, vec2, Align2, Color32, ColorImage, FontId, Mesh, Painter, PointerButton, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use irriga_core::{
    geo::Pt, gotejo::ResultadoGotejo, gravidade::ResultadoGravidade, Dados, Projeto, Resultado,
};
use serde::Deserialize;
use std::{f64::consts::TAU, path::Path};

use crate::tema;

/// Cores dos canos (com contorno escuro por baixo).
const COR_CANO_75: Color32 = Color32::from_rgb(245, 245, 250);
const COR_CANO_50: Color32 = Color32::from_rgb(255, 176, 32);
const AGUA: [Color32; 5] = [
    Color32::from_rgb(217, 242, 255),
    Color32::from_rgb(124, 196, 240),
    Color32::from_rgb(47, 134, 209),
    Color32::from_rgb(23, 63, 143),
    Color32::from_rgb(11, 31, 85),
];
/// Cores dos setores de gotejo (mapa e lista).
pub const CORES_SETOR: [Color32; 8] = [
    Color32::from_rgb(102, 194, 165),
    Color32::from_rgb(252, 141, 98),
    Color32::from_rgb(141, 160, 203),
    Color32::from_rgb(231, 138, 195),
    Color32::from_rgb(166, 216, 84),
    Color32::from_rgb(255, 217, 47),
    Color32::from_rgb(229, 196, 148),
    Color32::from_rgb(179, 179, 179),
];
const LAVOURA: Color32 = Color32::from_rgb(245, 230, 99);
const CORREGO: Color32 = Color32::from_rgb(95, 208, 255);
const FUNDO_MAPA: Color32 = Color32::from_rgb(14, 18, 23);

#[derive(Clone, Copy)]
struct Extensao([f64; 4]);

impl Extensao {
    fn ajustar(self, rect: Rect) -> Camera {
        let [x0, x1, y0, y1] = self.0;
        Camera {
            centro: [(x0 + x1) * 0.5, (y0 + y1) * 0.5],
            escala: (rect.width() as f64 / (x1 - x0)).min(rect.height() as f64 / (y1 - y0)) * 0.90,
        }
    }

    fn tela(self, camera: Camera, rect: Rect) -> Rect {
        let [x0, x1, y0, y1] = self.0;
        Rect::from_min_max(camera.tela(rect, [x0, y1]), camera.tela(rect, [x1, y0]))
    }
}

#[derive(Clone, Copy)]
struct Camera {
    centro: Pt,
    escala: f64,
}

impl Camera {
    fn tela(self, rect: Rect, p: Pt) -> Pos2 {
        rect.center()
            + vec2(
                ((p[0] - self.centro[0]) * self.escala) as f32,
                ((self.centro[1] - p[1]) * self.escala) as f32,
            )
    }

    fn utm(self, rect: Rect, p: Pos2) -> Pt {
        let delta = p - rect.center();
        [
            self.centro[0] + delta.x as f64 / self.escala,
            self.centro[1] - delta.y as f64 / self.escala,
        ]
    }

    fn mover(&mut self, delta: Vec2) {
        self.centro[0] -= delta.x as f64 / self.escala;
        self.centro[1] += delta.y as f64 / self.escala;
    }

    fn zoom(&mut self, rect: Rect, cursor: Pos2, escala: f64) {
        let ancora = self.utm(rect, cursor);
        self.escala = escala;
        let deslocado = self.utm(rect, cursor);
        self.centro[0] += ancora[0] - deslocado[0];
        self.centro[1] += ancora[1] - deslocado[1];
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Alvo {
    Bomba,
    Canhao(usize),
    /// reservatório escavado (modo gravidade) – só na aba Gotejo
    Reservatorio,
}

pub enum AcaoMapa {
    Selecionar(Option<usize>),
    Adicionar(Pt),
    Remover(usize),
    Mover(Alvo, Pt),
    Travado(usize),
    /// desenho de área fora: novo vértice, fechar, cancelar
    Vertice(Pt),
    FecharArea,
    CancelarArea,
    RemoverFora(usize),
}

enum Arraste {
    Mapa(Pos2),
    Objeto {
        alvo: Alvo,
        deslocamento: Pt,
        fantasma: Pt,
    },
}

pub struct Vista<'a> {
    pub dados: &'a Dados,
    pub projeto: &'a Projeto,
    pub resultado: Option<&'a Resultado>,
    pub selecionado: Option<usize>,
    pub satelite: bool,
    pub alcance: bool,
    pub adicionar: bool,
    /// vértices da área fora sendo desenhada (Some = modo desenho)
    pub desenhando: Option<&'a [Pt]>,
    pub gotejo: Option<&'a ResultadoGotejo>,
    /// gotejo por gravidade (reservatório, mangueira, recorte) – só na aba Gotejo
    pub gravidade: Option<&'a ResultadoGravidade>,
}

pub struct MapaUi {
    camera: Option<Camera>,
    extensao: Extensao,
    satelite: Option<(TextureHandle, Extensao)>,
    pub aviso_satelite: Option<String>,
    lamina: Option<TextureHandle>,
    triangulos_brejo: Vec<[usize; 3]>,
    arraste: Option<Arraste>,
    /// zoom pedido pelos botões (+/−), aplicado no centro do mapa no próximo quadro
    zoom_pedido: f64,
    /// vértice ativo do ímã, em coordenadas de tela
    ima_vertice: Option<Pos2>,
    inicio_arraste: bool,
    fim_arraste: bool,
}

impl MapaUi {
    pub fn novo(ctx: &egui::Context, pasta: &Path, dados: &Dados) -> Self {
        let (x0, x1, y0, y1) = dados.grade.extensao();
        let (satelite, aviso_satelite) = match carregar_satelite(ctx, pasta) {
            Ok(sat) => (Some(sat), None),
            Err(erro) => (None, Some(format!("Satélite indisponível · {erro}"))),
        };
        Self {
            camera: None,
            extensao: Extensao([x0, x1, y0, y1]),
            satelite,
            aviso_satelite,
            lamina: None,
            triangulos_brejo: triangular(&dados.geo.brejo.0),
            arraste: None,
            zoom_pedido: 1.0,
            ima_vertice: None,
            inicio_arraste: false,
            fim_arraste: false,
        }
    }

    pub fn consumir_inicio_arraste(&mut self) -> bool {
        std::mem::take(&mut self.inicio_arraste)
    }

    pub fn consumir_fim_arraste(&mut self) -> bool {
        std::mem::take(&mut self.fim_arraste)
    }

    /// Aproxima (fator > 1) ou afasta (fator < 1) em torno do centro do mapa.
    pub fn zoom_por(&mut self, fator: f64) {
        self.zoom_pedido *= fator;
    }

    pub fn reenquadrar(&mut self) {
        self.camera = None;
        self.arraste = None;
        self.ima_vertice = None;
        self.inicio_arraste = false;
        self.fim_arraste = false;
    }

    pub fn atualizar_lamina(&mut self, ctx: &egui::Context, imagem: ColorImage) {
        if let Some(textura) = &mut self.lamina {
            textura.set(imagem, TextureOptions::LINEAR);
        } else {
            self.lamina = Some(ctx.load_texture("Lâmina da rega", imagem, TextureOptions::LINEAR));
        }
    }

    pub fn mostrar(&mut self, ui: &mut Ui, vista: &Vista<'_>) -> Option<AcaoMapa> {
        let (resposta, painter) = ui.allocate_painter(
            ui.available_size().max(vec2(1.0, 1.0)),
            Sense::click_and_drag(),
        );
        let rect = resposta.rect;
        let ajuste = self.extensao.ajustar(rect);
        let mut camera = self.camera.unwrap_or(ajuste);
        // atalhos de teclado (só quando nenhum campo de texto está com o foco): + / − / 0
        if !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().input(|i| i.modifiers.command) {
            let (mais, menos, zero) = ui.ctx().input(|i| {
                (
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                )
            });
            if mais {
                self.zoom_pedido *= 1.4;
            }
            if menos {
                self.zoom_pedido /= 1.4;
            }
            if zero {
                camera = ajuste;
                self.zoom_pedido = 1.0;
            }
        }
        if self.zoom_pedido != 1.0 {
            let maxima = (f64::from(rect.width() - 32.0) / 50.0).max(ajuste.escala);
            let nova = (camera.escala * self.zoom_pedido).clamp(ajuste.escala * 0.4, maxima);
            camera.zoom(rect, rect.center(), nova);
            self.zoom_pedido = 1.0;
        }
        let acao = self.interacao(&resposta, vista, &mut camera, ajuste.escala);
        self.camera = Some(camera);

        painter.rect_filled(rect, 0, FUNDO_MAPA);
        if vista.satelite {
            if let Some((textura, extensao)) = &self.satelite {
                desenhar_textura(&painter, textura, extensao.tela(camera, rect));
            }
        }
        let so_gotejo = vista.gotejo.is_some();
        if let (Some(textura), Some(_), false) = (&self.lamina, vista.resultado, so_gotejo) {
            desenhar_textura(&painter, textura, self.extensao.tela(camera, rect));
        }
        self.desenhar_geo(&painter, camera, rect, vista.dados);
        desenhar_fora(&painter, camera, rect, vista, self.ima_vertice);
        if let Some(g) = vista.gotejo {
            desenhar_gotejo(&painter, camera, rect, g);
        }
        if !so_gotejo {
            self.desenhar_rede(&painter, camera, rect, vista);
        }
        self.desenhar_objetos(&painter, camera, rect, vista);
        if let Some(p) = self.ima_vertice {
            painter.circle_filled(p, 2.5, tema::AMARELO);
            painter.circle_stroke(p, 7.0, Stroke::new(1.8, tema::AMARELO));
        }
        legenda(
            &painter,
            rect,
            camera,
            vista.dados.demanda.lamina_bruta_mm,
            so_gotejo,
        );
        painter.rect_stroke(rect, 0, Stroke::new(1.0, tema::BORDA), StrokeKind::Inside);
        acao
    }

    fn interacao(
        &mut self,
        resposta: &Response,
        vista: &Vista<'_>,
        camera: &mut Camera,
        escala_base: f64,
    ) -> Option<AcaoMapa> {
        use PointerButton::{Middle, Primary, Secondary};

        let rect = resposta.rect;
        let ctx = &resposta.ctx;
        self.ima_vertice = None;
        if resposta.contains_pointer() && self.arraste.is_none() {
            let (pos, rolagem, zoom) = ctx.input(|i| {
                (
                    i.pointer.hover_pos(),
                    i.smooth_scroll_delta().y,
                    i.zoom_delta(),
                )
            });
            if let Some(pos) = pos {
                if rolagem != 0.0 || zoom != 1.0 {
                    let fator = (rolagem as f64 * 0.008).exp() * zoom as f64;
                    let maxima = (f64::from(rect.width() - 32.0) / 50.0).max(escala_base);
                    camera.zoom(
                        rect,
                        pos,
                        (camera.escala * fator).clamp(escala_base * 0.4, maxima),
                    );
                }
                let cursor = match alvo_vista(*camera, rect, vista, pos) {
                    Some(Alvo::Canhao(i)) if vista.projeto.canhoes[i].travado => {
                        egui::CursorIcon::PointingHand
                    }
                    Some(_) => egui::CursorIcon::Grab,
                    None if vista.adicionar && vista.gotejo.is_none() => {
                        egui::CursorIcon::Crosshair
                    }
                    None => egui::CursorIcon::Grab,
                };
                ctx.set_cursor_icon(cursor);
            }
        }

        let mut acao = None;
        if resposta.drag_started_by(Primary) || resposta.drag_started_by(Middle) {
            if let Some(origem) = ctx.input(|i| i.pointer.press_origin()) {
                let atingido = if resposta.drag_started_by(Middle) {
                    None
                } else {
                    alvo_vista(*camera, rect, vista, origem)
                };
                match atingido {
                    Some(Alvo::Canhao(i)) if vista.projeto.canhoes[i].travado => {
                        acao = Some(AcaoMapa::Travado(i));
                    }
                    Some(alvo) => {
                        if let Alvo::Canhao(i) = alvo {
                            acao = Some(AcaoMapa::Selecionar(Some(i)));
                        }
                        let inicial = coordenadas(vista.projeto, alvo);
                        let cursor = camera.utm(rect, origem);
                        self.inicio_arraste = true;
                        self.arraste = Some(Arraste::Objeto {
                            alvo,
                            deslocamento: [inicial[0] - cursor[0], inicial[1] - cursor[1]],
                            fantasma: inicial,
                        });
                    }
                    None => self.arraste = Some(Arraste::Mapa(origem)),
                }
            }
        }
        if let Some(arraste) = &mut self.arraste {
            if let Some(pos) = resposta.interact_pointer_pos() {
                match arraste {
                    Arraste::Mapa(anterior) => {
                        camera.mover(pos - *anterior);
                        *anterior = pos;
                    }
                    Arraste::Objeto {
                        alvo,
                        deslocamento,
                        fantasma,
                    } => {
                        let p = camera.utm(rect, pos);
                        // a bomba fica sempre na margem do córrego: sem ímã nos vértices
                        let alt = ctx.input(|i| i.modifiers.alt)
                            || matches!(*alvo, Alvo::Bomba | Alvo::Reservatorio);
                        let (destino, vertice) = ponto_ima(vista, *camera, rect, pos, alt);
                        if let Some(vertice) = vertice {
                            *fantasma = destino;
                            self.ima_vertice = Some(vertice);
                        } else {
                            let mut ponto = [p[0] + deslocamento[0], p[1] + deslocamento[1]];
                            if *alvo == Alvo::Bomba {
                                ponto = vista.dados.geo.margem_mais_proxima(ponto);
                            }
                            *fantasma = ponto;
                        }
                    }
                }
            }
            if resposta.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                let finalizado = self.arraste.take();
                if matches!(finalizado, Some(Arraste::Objeto { .. })) {
                    self.fim_arraste = true;
                }
                if resposta.drag_stopped_by(Primary) || resposta.drag_stopped_by(Middle) {
                    if let Some(Arraste::Objeto { alvo, fantasma, .. }) = finalizado {
                        return Some(AcaoMapa::Mover(alvo, fantasma));
                    }
                }
            }
        }

        if vista.desenhando.is_some() {
            let (enter, esc) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Enter),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if esc {
                return Some(AcaoMapa::CancelarArea);
            }
            if enter || resposta.double_clicked() {
                return Some(AcaoMapa::FecharArea);
            }
            if resposta.contains_pointer() {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                let alt = ctx.input(|i| i.modifiers.alt);
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    let (_, vertice) = ponto_ima(vista, *camera, rect, pos, alt);
                    self.ima_vertice = vertice;
                }
            }
            if resposta.clicked_by(Primary) {
                if let Some(pos) = resposta.interact_pointer_pos() {
                    let alt = ctx.input(|i| i.modifiers.alt);
                    let (ponto, _) = ponto_ima(vista, *camera, rect, pos, alt);
                    return Some(AcaoMapa::Vertice(ponto));
                }
            }
            if resposta.clicked_by(Secondary) {
                return Some(AcaoMapa::FecharArea);
            }
            return acao;
        }
        if let Some(pos) = resposta.interact_pointer_pos() {
            let atingido = alvo_vista(*camera, rect, vista, pos);
            if resposta.clicked_by(Secondary) && atingido.is_none() {
                let p = camera.utm(rect, pos);
                if let Some(k) = vista.projeto.fora.iter().position(|f| f.contem(p[0], p[1])) {
                    return Some(AcaoMapa::RemoverFora(k));
                }
            }
            if resposta.clicked_by(Secondary) {
                return match atingido {
                    Some(Alvo::Canhao(i)) => Some(AcaoMapa::Remover(i)),
                    Some(Alvo::Bomba | Alvo::Reservatorio) => None,
                    None if vista.gotejo.is_none() => {
                        Some(AcaoMapa::Adicionar(camera.utm(rect, pos)))
                    }
                    None => None,
                };
            }
            if resposta.clicked_by(Primary) {
                return match atingido {
                    Some(Alvo::Canhao(i)) => Some(AcaoMapa::Selecionar(Some(i))),
                    None if vista.adicionar && vista.gotejo.is_none() => {
                        Some(AcaoMapa::Adicionar(camera.utm(rect, pos)))
                    }
                    _ => Some(AcaoMapa::Selecionar(None)),
                };
            }
        }
        acao
    }

    fn desenhar_geo(&self, painter: &Painter, camera: Camera, rect: Rect, dados: &Dados) {
        let transformar = |p: &[Pt]| p.iter().map(|&p| camera.tela(rect, p)).collect::<Vec<_>>();
        let brejo = transformar(&dados.geo.brejo.0);
        let mut mesh = Mesh::default();
        for p in brejo {
            mesh.colored_vertex(p, CORREGO.gamma_multiply(0.30));
        }
        for &[a, b, c] in &self.triangulos_brejo {
            mesh.add_triangle(a as u32, b as u32, c as u32);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(
            transformar(&dados.geo.corrego.0),
            Stroke::new(2.2, CORREGO),
        ));
        painter.add(Shape::closed_line(
            transformar(&dados.geo.lavoura.0),
            Stroke::new(1.75, LAVOURA),
        ));
    }

    fn desenhar_rede(&self, painter: &Painter, camera: Camera, rect: Rect, vista: &Vista<'_>) {
        let Some(r) = vista.resultado else { return };
        let contorno = Color32::from_black_alpha(190);
        let mut rotulos = Vec::new();
        for trecho in &r.rede.trechos {
            let (Some(&pa), Some(&pb)) = (r.rede.pontos.get(trecho.i), r.rede.pontos.get(trecho.j))
            else {
                continue;
            };
            let a = camera.tela(rect, pa);
            let b = camera.tela(rect, pb);
            let f = if trecho.l_m > 0.0 {
                (trecho.l75_m / trecho.l_m).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let m = a.lerp(b, f);
            // contorno escuro por baixo: destaca o cano sobre o satélite e a lâmina
            if f > 0.0 {
                painter.line_segment([a, m], Stroke::new(7.5, contorno));
            }
            if f < 1.0 {
                painter.line_segment([m, b], Stroke::new(5.0, contorno));
            }
            if f > 0.0 {
                painter.line_segment([a, m], Stroke::new(4.5, COR_CANO_75));
            }
            if f < 1.0 {
                painter.line_segment([m, b], Stroke::new(2.6, COR_CANO_50));
            }
            if (b - a).length() > 70.0 {
                let (txt, cor) = if f >= 1.0 {
                    (format!("75 mm · {:.0} m", trecho.l75_m), COR_CANO_75)
                } else if f <= 0.0 {
                    (format!("50 mm · {:.0} m", trecho.l_m), COR_CANO_50)
                } else {
                    (
                        format!(
                            "75: {:.0} m + 50: {:.0} m",
                            trecho.l75_m,
                            trecho.l_m - trecho.l75_m
                        ),
                        COR_CANO_50,
                    )
                };
                rotulos.push((a.lerp(b, 0.5), txt, cor));
            }
        }
        for (c, txt, cor) in rotulos {
            let galley = painter.layout_no_wrap(txt, egui::FontId::proportional(11.0), cor);
            let caixa = Rect::from_center_size(c, galley.size() + vec2(8.0, 4.0));
            painter.rect(
                caixa,
                3,
                Color32::from_black_alpha(200),
                Stroke::new(1.0, cor.gamma_multiply(0.6)),
                StrokeKind::Inside,
            );
            painter.galley(caixa.min + vec2(4.0, 2.0), galley, cor);
        }
    }

    fn desenhar_objetos(&self, painter: &Painter, camera: Camera, rect: Rect, vista: &Vista<'_>) {
        let dados = vista.dados;
        let minima = dados.cfg.movel.pressao_minima_aceita_mca;
        let hid = |i| vista.resultado.and_then(|r| r.canhoes.get(i));
        let bomba = camera.tela(rect, vista.gotejo.map_or(vista.projeto.bomba, |g| g.bomba));
        let fantasma = match self.arraste {
            Some(Arraste::Objeto { alvo, fantasma, .. }) => Some((alvo, fantasma)),
            _ => None,
        };
        let setor = |i: usize, p: Pos2, realce: bool| {
            let c = &vista.projeto.canhoes[i];
            let r = hid(i).map_or_else(
                || vista.projeto.modelo(&c.modelo).map_or(28.0, |m| m.raio_m),
                |h| h.r_m,
            );
            let (ini, larg) = if c.setor_auto {
                hid(i).map_or((0.0, 360.0), |h| (h.setor_ini, h.setor_larg))
            } else {
                (c.ini, c.larg)
            };
            arco(painter, p, (r * camera.escala) as f32, ini, larg, realce);
        };
        // com a camada do gotejo, os canhões ficam escondidos (só a bomba aparece)
        let canhoes: &[irriga_core::projeto::Canhao] = if vista.gotejo.is_some() {
            &[]
        } else {
            &vista.projeto.canhoes
        };
        if vista.alcance {
            for (i, c) in canhoes.iter().enumerate() {
                setor(
                    i,
                    camera.tela(rect, [c.x, c.y]),
                    vista.selecionado == Some(i),
                );
            }
        }
        for (i, c) in canhoes.iter().enumerate() {
            let p = camera.tela(rect, [c.x, c.y]);
            let cor = hid(i).map_or(tema::SUAVE, |h| tema::pressao(h.p_mca, minima));
            if vista.selecionado == Some(i) {
                painter.circle_stroke(p, 14.0, Stroke::new(2.0, LAVOURA));
            }
            marcador(painter, p, Alvo::Canhao(i), c.travado, cor);
        }
        // na aba Gotejo com reservatório, o "ponto da bomba" do traçado é o reservatório
        let gravidade_na_tela = vista.gotejo.is_some() && vista.projeto.reservatorio.is_some();
        if !gravidade_na_tela || vista.gravidade.is_none() {
            marcador(painter, bomba, Alvo::Bomba, false, tema::AZUL);
            etiqueta(painter, bomba - vec2(0.0, 20.0), "BOMBA", tema::AZUL);
        }
        if let (true, Some(r)) = (gravidade_na_tela, &vista.projeto.reservatorio) {
            desenhar_reservatorio(painter, camera, rect, dados, [r.x, r.y], vista.gravidade);
        }

        if let Some((alvo, utm)) = fantasma {
            let p = camera.tela(rect, utm);
            if let Alvo::Canhao(i) = alvo {
                setor(i, p, true);
            }
            marcador(painter, p, alvo, false, tema::AZUL.gamma_multiply(0.68));
            etiqueta(
                painter,
                p - vec2(0.0, 21.0),
                &format!("Cota {:.1} m", dados.dem.cota(utm[0], utm[1])),
                tema::CARTAO,
            );
        }
    }
}

fn coordenadas(projeto: &Projeto, alvo: Alvo) -> Pt {
    match alvo {
        Alvo::Bomba => projeto.bomba,
        Alvo::Canhao(i) => [projeto.canhoes[i].x, projeto.canhoes[i].y],
        Alvo::Reservatorio => projeto
            .reservatorio
            .as_ref()
            .map_or(projeto.bomba, |r| [r.x, r.y]),
    }
}

/// Mangueira (da ponta atual até o reservatório), a cava em escala, o limite da água e as etiquetas.
fn desenhar_reservatorio(
    painter: &Painter,
    camera: Camera,
    rect: Rect,
    dados: &Dados,
    pos: Pt,
    g: Option<&ResultadoGravidade>,
) {
    let agua = Color32::from_rgb(90, 170, 235);
    if let Some(c) = &dados.cfg.gravidade {
        let ponta = camera.tela(rect, c.ponta_mangueira_utm);
        let centro = camera.tela(rect, pos);
        painter.extend(Shape::dashed_line(
            &[ponta, centro],
            Stroke::new(2.2, agua),
            8.0,
            5.0,
        ));
        painter.circle(ponta, 5.0, agua, Stroke::new(1.2, Color32::WHITE));
        etiqueta(painter, ponta - vec2(0.0, 16.0), "PONTA DA MANGUEIRA", agua);
    }
    if let Some(f) = g.and_then(|g| g.recorte.as_ref()) {
        if f.0.len() >= 2 {
            let (a, b) = (camera.tela(rect, f.0[0]), camera.tela(rect, f.0[1]));
            painter.extend(Shape::dashed_line(
                &[a, b],
                Stroke::new(1.6, tema::AMARELO),
                6.0,
                6.0,
            ));
        }
    }
    let lado = g.map_or(6.0, |g| g.lado_topo_m);
    let h = lado / 2.0;
    let cantos = [[-h, -h], [h, -h], [h, h], [-h, h]]
        .map(|[dx, dy]| camera.tela(rect, [pos[0] + dx, pos[1] + dy]));
    painter.add(Shape::convex_polygon(
        cantos.to_vec(),
        agua.gamma_multiply(0.55),
        Stroke::new(1.4, Color32::WHITE),
    ));
    let centro = camera.tela(rect, pos);
    marcador(painter, centro, Alvo::Reservatorio, false, agua);
    let texto = match g {
        Some(g) => format!(
            "RESERVATÓRIO · {:.0} m³ · água {:.0} m",
            g.volume_util_m3, g.cota_agua_min
        ),
        None => "RESERVATÓRIO".to_string(),
    };
    etiqueta(painter, centro - vec2(0.0, 22.0), &texto, agua);
}

/// Alvo sob o cursor respeitando a aba: no gotejo os canhões estão escondidos (só a bomba).
fn alvo_vista(camera: Camera, rect: Rect, vista: &Vista<'_>, pos: Pos2) -> Option<Alvo> {
    // no gotejo a bomba desenhada é a do traçado; só dá para arrastar quando ela é a do projeto
    let bomba_do_projeto = vista.gotejo.is_none_or(|g| {
        (g.bomba[0] - vista.projeto.bomba[0]).hypot(g.bomba[1] - vista.projeto.bomba[1]) < 0.5
    });
    alvo(camera, rect, vista.projeto, pos).filter(|a| match a {
        Alvo::Reservatorio => vista.gotejo.is_some(),
        _ => vista.gotejo.is_none() || (*a == Alvo::Bomba && bomba_do_projeto),
    })
}

fn alvo(camera: Camera, rect: Rect, projeto: &Projeto, pos: Pos2) -> Option<Alvo> {
    projeto
        .canhoes
        .iter()
        .enumerate()
        .rev()
        .map(|(i, c)| {
            (
                Alvo::Canhao(i),
                camera.tela(rect, [c.x, c.y]).distance_sq(pos),
            )
        })
        .chain([(
            Alvo::Bomba,
            camera.tela(rect, projeto.bomba).distance_sq(pos),
        )])
        .chain(projeto.reservatorio.as_ref().map(|r| {
            (
                Alvo::Reservatorio,
                camera.tela(rect, [r.x, r.y]).distance_sq(pos) - 1.0,
            )
        }))
        .filter(|(_, d)| *d <= 13.0_f32.powi(2))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(alvo, _)| alvo)
}

const RAIO_IMA: f32 = 10.0;

fn ima(pos_tela: Pos2, vertices_tela: &[Pos2], raio: f32) -> Option<usize> {
    if !raio.is_finite() || raio < 0.0 {
        return None;
    }
    let limite = raio * raio;
    vertices_tela
        .iter()
        .enumerate()
        .map(|(i, &v)| (i, v.distance_sq(pos_tela)))
        .filter(|&(_, d)| d <= limite)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn vertices_ancora(vista: &Vista<'_>) -> Vec<Pt> {
    let mut vertices = vista.dados.geo.lavoura.0.clone();
    for area in &vista.projeto.fora {
        vertices.extend_from_slice(&area.0);
    }
    vertices
}

fn ponto_ima(
    vista: &Vista<'_>,
    camera: Camera,
    rect: Rect,
    pos_tela: Pos2,
    alt: bool,
) -> (Pt, Option<Pos2>) {
    if !alt {
        let vertices = vertices_ancora(vista);
        let tela: Vec<Pos2> = vertices.iter().map(|&p| camera.tela(rect, p)).collect();
        if let Some(i) = ima(pos_tela, &tela, RAIO_IMA) {
            return (vertices[i], Some(tela[i]));
        }
    }
    (camera.utm(rect, pos_tela), None)
}

fn desenhar_textura(p: &Painter, textura: &TextureHandle, rect: Rect) {
    if p.clip_rect().intersects(rect) {
        p.image(
            textura.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

fn carregar_satelite(
    ctx: &egui::Context,
    pasta: &Path,
) -> Result<(TextureHandle, Extensao), String> {
    #[derive(Deserialize)]
    struct Meta {
        extensao_utm: [f64; 4],
    }

    let metadados = std::fs::read_to_string(pasta.join("satelite.json"))
        .map_err(|e| format!("satelite.json: {e}"))?;
    let meta =
        serde_json::from_str::<Meta>(&metadados).map_err(|e| format!("satelite.json: {e}"))?;
    let [x0, x1, y0, y1] = meta.extensao_utm;
    if !(x0 < x1 && y0 < y1 && meta.extensao_utm.iter().all(|v| v.is_finite())) {
        return Err("Extensão UTM inválida.".into());
    }
    let imagem = image::open(pasta.join("satelite.png"))
        .map_err(|e| format!("satelite.png: {e}"))?
        .into_rgba8();
    let tamanho = [imagem.width() as usize, imagem.height() as usize];
    let textura = ctx.load_texture(
        "Satélite",
        ColorImage::from_rgba_unmultiplied(tamanho, imagem.as_raw()),
        TextureOptions::LINEAR,
    );
    Ok((textura, Extensao(meta.extensao_utm)))
}

pub fn imagem_lamina(d: &Dados, r: &Resultado) -> ColorImage {
    let g = &d.grade;
    let (soma, n) = r
        .mapa
        .valores
        .iter()
        .zip(&g.dentro)
        .filter(|(_, dentro)| **dentro)
        .fold((0.0, 0usize), |(s, n), (v, _)| (s + v, n + 1));
    let media = soma / n.max(1) as f64;
    let pouca = tema::VERMELHO.gamma_multiply(0.55);
    let vmax = (d.demanda.lamina_bruta_mm * 1.8).max(0.01);

    let mut pixels = Vec::with_capacity(g.nx * g.ny);
    // A grade começa no sul. A primeira linha da textura representa o norte.
    for j in (0..g.ny).rev() {
        for i in 0..g.nx {
            let k = j * g.nx + i;
            let mm = r.mapa.valores.get(k).copied().unwrap_or_default();
            let cor = if !r.canhoes.is_empty() && g.dentro[k] && mm < media * 0.5 {
                pouca
            } else if mm > 0.3 {
                cor_agua(mm / vmax).gamma_multiply(0.78)
            } else {
                Color32::TRANSPARENT
            };
            pixels.push(cor);
        }
    }
    ColorImage::new([g.nx, g.ny], pixels)
}

fn cor_agua(t: f64) -> Color32 {
    let nivel = t.clamp(0.0, 1.0) * (AGUA.len() - 1) as f64;
    let a = nivel as usize;
    let b = (a + 1).min(AGUA.len() - 1);
    let lerp =
        |c1: u8, c2: u8| (f64::from(c1) + (f64::from(c2) - f64::from(c1)) * nivel.fract()) as u8;
    Color32::from_rgb(
        lerp(AGUA[a].r(), AGUA[b].r()),
        lerp(AGUA[a].g(), AGUA[b].g()),
        lerp(AGUA[a].b(), AGUA[b].b()),
    )
}

fn arco(p: &Painter, centro: Pos2, raio: f32, inicio: f64, abertura: f64, realce: bool) {
    if !raio.is_finite()
        || raio <= 0.0
        || !p
            .clip_rect()
            .intersects(Rect::from_center_size(centro, Vec2::splat(raio * 2.0)))
    {
        return;
    }
    let traco = if realce {
        Stroke::new(1.65, LAVOURA)
    } else {
        Stroke::new(1.0, Color32::WHITE.gamma_multiply(0.55))
    };
    if abertura >= 359.9 {
        p.circle_stroke(centro, raio, traco);
        return;
    }
    let passos = (abertura / 5.0).ceil().clamp(1.0, 72.0) as usize;
    let mut pontos = Vec::with_capacity(passos + 3);
    pontos.push(centro);
    for i in 0..=passos {
        let a = (inicio + abertura * i as f64 / passos as f64) * TAU / 360.0;
        pontos.push(centro + raio * vec2(a.cos() as f32, -a.sin() as f32));
    }
    pontos.push(centro);
    p.add(Shape::line(pontos, traco));
}

fn marcador(p: &Painter, centro: Pos2, alvo: Alvo, travado: bool, cor: Color32) {
    let traco = Stroke::new(1.3, Color32::WHITE);
    match alvo {
        Alvo::Bomba => {
            let rect = Rect::from_center_size(centro, vec2(15.0, 15.0));
            p.rect(rect, 2, cor, traco, StrokeKind::Inside);
        }
        Alvo::Reservatorio => {
            let rect = Rect::from_center_size(centro, vec2(17.0, 17.0));
            p.rect(
                rect,
                3,
                cor,
                Stroke::new(2.0, Color32::WHITE),
                StrokeKind::Inside,
            );
            let y = centro.y + 1.0;
            p.line_segment(
                [pos2(centro.x - 5.0, y), pos2(centro.x + 5.0, y)],
                Stroke::new(1.6, Color32::WHITE),
            );
        }
        Alvo::Canhao(i) => {
            if travado {
                let pontos = [
                    vec2(0.0, -11.0),
                    vec2(11.0, 0.0),
                    vec2(0.0, 11.0),
                    vec2(-11.0, 0.0),
                ];
                p.add(Shape::convex_polygon(
                    pontos.map(|v| centro + v).to_vec(),
                    cor,
                    traco,
                ));
            } else {
                p.circle(centro, 9.5, cor, traco);
            }
            p.text(
                centro,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                FontId::proportional(9.5),
                tema::FUNDO,
            );
        }
    }
}

fn etiqueta(p: &Painter, pos: Pos2, texto: &str, cor: Color32) {
    let texto = p.layout_no_wrap(texto.into(), FontId::proportional(10.0), Color32::WHITE);
    let rect = Rect::from_center_size(pos, texto.size());
    p.rect_filled(rect.expand2(vec2(4.0, 2.0)), 3, cor);
    p.galley(rect.min, texto, tema::TEXTO);
}

fn legenda(p: &Painter, rect: Rect, camera: Camera, lamina: f64, gotejo: bool) {
    let origem = rect.left_top() + vec2(12.0, 12.0);
    let bloco = Rect::from_min_size(origem, vec2(150.0, if gotejo { 117.0 } else { 153.0 }));
    let fundo = FUNDO_MAPA.gamma_multiply(0.91);
    p.rect(
        bloco,
        6,
        fundo,
        Stroke::new(1.0, tema::BORDA),
        StrokeKind::Inside,
    );
    let itens_canhao = [
        ("Lavoura", LAVOURA),
        ("Córrego / brejo", CORREGO),
        ("Cano 75 mm", COR_CANO_75),
        ("Cano 50 mm", COR_CANO_50),
        ("Canhão", tema::VERDE),
        ("Canhão travado", tema::VERDE),
        ("Bomba", tema::AZUL),
        ("Pouca água", tema::VERMELHO),
    ];
    if gotejo {
        let itens = [
            ("Lavoura", LAVOURA),
            ("Córrego / brejo", CORREGO),
            ("Fita (cor = setor)", CORES_SETOR[0]),
            ("Cano/mangueira 50", COR_CANO_50),
            ("Registro do setor", Color32::WHITE),
            ("Bomba", tema::AZUL),
        ];
        for (i, (nome, cor)) in itens.into_iter().enumerate() {
            let centro = origem + vec2(14.0, 14.0 + i as f32 * 18.0);
            match i {
                0..=3 => {
                    p.line_segment(
                        [centro - vec2(5.0, 0.0), centro + vec2(5.0, 0.0)],
                        Stroke::new(2.4, cor),
                    );
                }
                4 => {
                    p.circle_filled(centro, 5.0, Color32::from_black_alpha(210));
                    p.circle_stroke(centro, 5.0, Stroke::new(1.2, CORES_SETOR[1]));
                }
                _ => {
                    p.rect_filled(Rect::from_center_size(centro, vec2(8.0, 8.0)), 1, cor);
                }
            }
            p.text(
                centro + vec2(12.0, 0.0),
                Align2::LEFT_CENTER,
                nome,
                FontId::proportional(11.0),
                tema::TEXTO,
            );
        }
    } else {
        for (i, (nome, cor)) in itens_canhao.into_iter().enumerate() {
            let centro = origem + vec2(14.0, 14.0 + i as f32 * 18.0);
            match i {
                0..=3 => {
                    p.line_segment(
                        [centro - vec2(5.0, 0.0), centro + vec2(5.0, 0.0)],
                        Stroke::new(
                            if i == 2 {
                                4.5
                            } else if i == 3 {
                                2.6
                            } else {
                                2.0
                            },
                            cor,
                        ),
                    );
                }
                4 => {
                    p.circle_filled(centro, 4.0, cor);
                }
                5 => {
                    p.add(Shape::convex_polygon(
                        [
                            vec2(0.0, -5.0),
                            vec2(5.0, 0.0),
                            vec2(0.0, 5.0),
                            vec2(-5.0, 0.0),
                        ]
                        .map(|d| centro + d)
                        .to_vec(),
                        cor,
                        Stroke::NONE,
                    ));
                }
                _ => {
                    p.rect_filled(Rect::from_center_size(centro, vec2(8.0, 8.0)), 1, cor);
                }
            }
            p.text(
                centro + vec2(12.0, 0.0),
                Align2::LEFT_CENTER,
                nome,
                FontId::proportional(11.0),
                tema::TEXTO,
            );
        }
    }

    let norte = rect.right_top() + vec2(-25.0, 17.0);
    p.circle_filled(norte + vec2(0.0, 20.0), 19.0, fundo);
    p.text(
        norte,
        Align2::CENTER_CENTER,
        "N",
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    p.arrow(
        norte + vec2(0.0, 33.0),
        vec2(0.0, -23.0),
        Stroke::new(1.8, Color32::WHITE),
    );

    let a = rect.left_bottom() + vec2(17.0, -17.0);
    let b = a + vec2((50.0 * camera.escala) as f32, 0.0);
    let meio = a.lerp(b, 0.5);
    p.rect_filled(
        Rect::from_min_max(a - vec2(5.0, 24.0), b + vec2(5.0, 5.0)),
        4,
        fundo,
    );
    let traco = Stroke::new(1.8, Color32::WHITE);
    p.line_segment([a, b], traco);
    for c in [a, b] {
        p.line_segment([c, c - vec2(0.0, 6.0)], traco);
    }
    p.text(
        meio - vec2(0.0, 12.0),
        Align2::CENTER_CENTER,
        "50 m",
        FontId::proportional(11.0),
        Color32::WHITE,
    );

    if gotejo {
        return;
    }
    let cor = Rect::from_min_size(rect.right_bottom() + vec2(-148.0, -61.0), vec2(136.0, 41.0));
    let cor = if b.x + 12.0 > cor.left() {
        cor.translate(vec2(0.0, -23.0))
    } else {
        cor
    };
    p.rect_filled(cor, 4, fundo);
    p.text(
        cor.center_top() + vec2(0.0, 4.0),
        Align2::CENTER_TOP,
        "Água por rega (mm)",
        FontId::proportional(10.0),
        tema::TEXTO,
    );
    let inicio = cor.left_top() + vec2(7.0, 18.0);
    for i in 0..61 {
        p.rect_filled(
            Rect::from_min_size(inicio + vec2(i as f32 * 2.0, 0.0), vec2(2.0, 6.0)),
            0,
            cor_agua(i as f64 / 60.0),
        );
    }
    p.text(
        inicio + vec2(0.0, 9.0),
        Align2::LEFT_TOP,
        "0",
        FontId::proportional(9.0),
        tema::TEXTO,
    );
    p.text(
        inicio + vec2(122.0, 9.0),
        Align2::RIGHT_TOP,
        format!("{:.0}", lamina * 1.8),
        FontId::proportional(9.0),
        tema::TEXTO,
    );
}

// Recorta as orelhas do polígono simples para preencher também as partes côncavas.
/// Áreas fora da irrigação (cinza hachurado, contorno tracejado) e a área em desenho.
fn desenhar_fora(
    p: &Painter,
    camera: Camera,
    rect: Rect,
    vista: &Vista<'_>,
    ima_vertice: Option<Pos2>,
) {
    let cinza = Color32::from_rgb(200, 200, 205);
    for f in &vista.projeto.fora {
        let pts: Vec<Pos2> = f.0.iter().map(|&q| camera.tela(rect, q)).collect();
        let mut mesh = Mesh::default();
        for &q in &pts {
            mesh.colored_vertex(q, Color32::from_black_alpha(150));
        }
        for [a, b, c] in triangular(&f.0) {
            mesh.add_triangle(a as u32, b as u32, c as u32);
        }
        p.add(Shape::mesh(mesh));
        // hachura diagonal dentro do retângulo envolvente, recortada pelo polígono
        let (x0, y0, x1, y1) = f.limites();
        let passo = (6.0 / camera.escala).max(0.5);
        let mut k = x0 - (y1 - y0);
        while k < x1 {
            let (a, b) = ([k, y0], [k + (y1 - y0), y1]);
            for (t0, t1) in f.intervalos_dentro(a, b) {
                let lerp = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                p.line_segment(
                    [camera.tela(rect, lerp(t0)), camera.tela(rect, lerp(t1))],
                    Stroke::new(1.0, cinza.gamma_multiply(0.55)),
                );
            }
            k += passo;
        }
        p.extend(Shape::dashed_line(&pts, Stroke::new(1.6, cinza), 6.0, 4.0));
    }
    if let Some(v) = vista.desenhando {
        let pts: Vec<Pos2> = v.iter().map(|&q| camera.tela(rect, q)).collect();
        if pts.len() > 1 {
            p.add(Shape::line(pts.clone(), Stroke::new(2.0, tema::AMARELO)));
        }
        let cursor =
            ima_vertice.or_else(|| p.ctx().pointer_hover_pos().filter(|c| rect.contains(*c)));
        if let (Some(&ultimo), Some(cursor)) = (pts.last(), cursor) {
            p.extend(Shape::dashed_line(
                &[ultimo, cursor],
                Stroke::new(1.2, tema::AMARELO),
                5.0,
                4.0,
            ));
        }
        for q in pts {
            p.circle_filled(q, 3.5, tema::AMARELO);
        }
    }
}

/// Linhas de fita do gotejo coloridas por setor, com o nº do setor na entrada.
fn desenhar_gotejo(p: &Painter, camera: Camera, rect: Rect, g: &ResultadoGotejo) {
    const CORES: [Color32; 8] = CORES_SETOR;
    for (k, s) in g.setores.iter().enumerate() {
        let cor = CORES[k % CORES.len()];
        for &i in &s.linhas {
            let l = &g.linhas[i];
            p.line_segment(
                [camera.tela(rect, l.a), camera.tela(rect, l.b)],
                Stroke::new(1.3, cor),
            );
        }
    }
    // rede de cano 50 do gotejo (principal + cabeceira): contorno escuro + laranja, como os canos dos canhões
    for [a, b] in &g.canos {
        let (a, b) = (camera.tela(rect, *a), camera.tela(rect, *b));
        p.line_segment([a, b], Stroke::new(5.0, Color32::from_black_alpha(200)));
        p.line_segment([a, b], Stroke::new(2.6, COR_CANO_50));
    }
    for (k, s) in g.setores.iter().enumerate() {
        // número no meio da fita do setor (as entradas de setores vizinhos podem coincidir na cabeceira)
        let (mut sx, mut sy, mut sw) = (0.0, 0.0, 0.0);
        for &i in &s.linhas {
            let l = &g.linhas[i];
            sx += (l.a[0] + l.b[0]) / 2.0 * l.comprimento_m;
            sy += (l.a[1] + l.b[1]) / 2.0 * l.comprimento_m;
            sw += l.comprimento_m;
        }
        let c = camera.tela(
            rect,
            if sw > 0.0 {
                [sx / sw, sy / sw]
            } else {
                s.entrada
            },
        );
        p.circle_filled(c, 9.0, Color32::from_black_alpha(210));
        p.circle_stroke(c, 9.0, Stroke::new(1.5, CORES[k % CORES.len()]));
        p.text(
            c,
            Align2::CENTER_CENTER,
            format!("{}", k + 1),
            FontId::proportional(11.0),
            Color32::WHITE,
        );
    }
}

fn triangular(pontos: &[Pt]) -> Vec<[usize; 3]> {
    let n = pontos.len() - usize::from(!pontos.is_empty() && pontos.first() == pontos.last());
    if n < 3 {
        return Vec::new();
    }
    let cruz = |a: usize, b: usize, c: usize| {
        let (a, b, c) = (pontos[a], pontos[b], pontos[c]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let sentido = (1..n - 1).map(|i| cruz(0, i, i + 1)).sum::<f64>().signum();
    let cruz = |a, b, c| sentido * cruz(a, b, c);
    let mut ativos: Vec<_> = (0..n).collect();
    let mut saida = Vec::new();
    while ativos.len() > 2 {
        let l = ativos.len();
        let Some(i) = (0..l).find(|&i| {
            let [a, b, c] = [ativos[(i + l - 1) % l], ativos[i], ativos[(i + 1) % l]];
            cruz(a, b, c) >= 0.0
                && !ativos.iter().any(|&t| {
                    t != a
                        && t != b
                        && t != c
                        && cruz(a, b, t) > 0.0
                        && cruz(b, c, t) > 0.0
                        && cruz(c, a, t) >= 0.0
                })
        }) else {
            break;
        };
        saida.push([ativos[(i + l - 1) % l], ativos[i], ativos[(i + 1) % l]]);
        ativos.remove(i);
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn arrastar_so_confirma_canhao_ao_soltar() {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let pasta = crate_dir.join("../testes/dados");
        let dados = Dados::carregar(&pasta).unwrap();
        let projeto =
            Projeto::carregar(crate_dir.join("../../").join(crate::projeto::ATUAL)).unwrap();
        let ctx = egui::Context::default();
        let mut mapa = MapaUi::novo(&ctx, &pasta, &dados);
        let vista = Vista {
            dados: &dados,
            projeto: &projeto,
            resultado: None,
            selecionado: None,
            satelite: true,
            alcance: true,
            adicionar: false,
            desenhando: None,
            gotejo: None,
            gravidade: None,
        };
        let mut rect = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0));
        let tamanho = rect;
        let mut quadro = |mapa: &mut MapaUi, eventos, fim: &mut Option<AcaoMapa>| {
            let entrada = egui::RawInput {
                screen_rect: Some(tamanho),
                events: eventos,
                ..Default::default()
            };
            ctx.run_ui(entrada, |ui| {
                rect = ui.available_rect_before_wrap();
                *fim = mapa.mostrar(ui, &vista);
            })
            .drop_without_applying_deltas();
            rect
        };
        let mut acao = None;
        let area = quadro(&mut mapa, vec![], &mut acao);
        let canhao = &projeto.canhoes[0];
        let camera = mapa.camera.unwrap();
        let inicio = camera.tela(area, [canhao.x, canhao.y]);
        let soltar = inicio + vec2(28.0, -19.0);
        let botao = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };

        quadro(
            &mut mapa,
            vec![egui::Event::PointerMoved(inicio), botao(inicio, true)],
            &mut acao,
        );
        assert!(acao.is_none());
        quadro(
            &mut mapa,
            vec![egui::Event::PointerMoved(soltar)],
            &mut acao,
        );
        assert!(matches!(acao, Some(AcaoMapa::Selecionar(Some(0)))));
        assert!(matches!(
            mapa.arraste,
            Some(Arraste::Objeto {
                alvo: Alvo::Canhao(0),
                ..
            })
        ));

        quadro(&mut mapa, vec![botao(soltar, false)], &mut acao);
        let Some(AcaoMapa::Mover(Alvo::Canhao(0), pos)) = acao else {
            panic!("soltar deveria confirmar o movimento do canhão");
        };
        let esperado = camera.utm(area, soltar);
        assert!((pos[0] - esperado[0]).abs() < 0.001);
        assert!((pos[1] - esperado[1]).abs() < 0.001);
    }

    #[test]
    fn ima_gruda_no_vertice_mais_proximo_dentro_do_raio() {
        let vertices = [pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(100.0, 100.0)];
        assert_eq!(ima(pos2(3.0, 4.0), &vertices, 10.0), Some(0));
        assert_eq!(ima(pos2(9.0, 0.0), &vertices, 10.0), Some(1));
        assert_eq!(ima(pos2(0.0, 10.0), &vertices, 10.0), Some(0));
        assert_eq!(ima(pos2(0.0, 10.1), &vertices, 10.0), None);
        assert_eq!(ima(pos2(50.0, 50.0), &vertices, 10.0), None);
        assert_eq!(ima(pos2(0.0, 0.0), &[], 10.0), None);
        assert_eq!(ima(pos2(0.0, 0.0), &vertices, -1.0), None);
    }

    #[test]
    fn ida_e_volta_utm_tela_com_norte_para_cima() {
        let rect = Rect::from_min_size(pos2(11.0, 42.0), vec2(643.0, 530.0));
        let camera = Camera {
            centro: [450_100.0, 7_780_060.0],
            escala: 3.25,
        };
        let ponto = [450_122.834, 7_780_110.126];
        let tela = camera.tela(rect, ponto);
        assert!(tela.x > rect.center().x && tela.y < rect.center().y);
        let volta = camera.utm(rect, tela);
        for i in 0..2 {
            assert!((ponto[i] - volta[i]).abs() < 0.0001);
        }
    }

    #[test]
    fn zoom_mantem_utm_sob_cursor_e_arraste_move_visual() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0));
        let mut camera = Camera {
            centro: [450_100.0, 7_780_060.0],
            escala: 3.25,
        };
        let cursor = pos2(100.0, 75.0);
        let ponto = camera.utm(rect, cursor);
        camera.zoom(rect, cursor, 6.5);
        assert!(camera.tela(rect, ponto).distance(cursor) < 0.001);
        camera.mover(vec2(31.0, -24.0));
        assert!(
            camera
                .tela(rect, ponto)
                .distance(cursor + vec2(31.0, -24.0))
                < 0.001
        );
    }
}
