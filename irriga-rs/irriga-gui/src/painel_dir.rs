use egui::{Color32, Frame, Grid, Label, Margin, RichText, Slider, Ui};
use irriga_core::{hidraulica, Materiais, Resultado};
use serde_json::json;

use crate::{app::App, tema};

pub fn mostrar(ui: &mut Ui, app: &mut App) {
    egui::ScrollArea::vertical()
        .id_salt("conteudo_direita")
        .show(ui, |ui| {
            ui.heading("Ajustes");
            ui.label("Pressão mínima alvo");
            let mut pressao = app.pressao_exibida();
            ui.spacing_mut().slider_width = (ui.available_width() - 86.0).max(100.0);
            let controle = ui.add(
                Slider::new(&mut pressao, 15.0..=40.0)
                    .step_by(0.5)
                    .fixed_decimals(1)
                    .suffix(" mca")
                    .clamping(egui::SliderClamping::Edits),
            );
            if controle.changed() || controle.drag_stopped() {
                app.editar_pressao(pressao, controle.dragged() && !controle.drag_stopped());
            }
            ui.label("Rotação do motor (acelerador)");
            let mut rot = app.projeto.rotacao;
            let controle = ui.add(
                Slider::new(&mut rot, 0.5..=1.0)
                    .step_by(0.05)
                    .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                    .clamping(egui::SliderClamping::Always),
            );
            if controle.drag_stopped() || (controle.changed() && !controle.dragged()) {
                app.mudar_rotacao(rot);
            }
            ui.horizontal(|ui| {
                if ui.checkbox(&mut app.vento, "Vento NE").changed() {
                    app.atualizar(false);
                }
                ui.checkbox(&mut app.satelite, "Satélite");
                ui.checkbox(&mut app.alcance, "Alcance");
            });
            ui.checkbox(&mut app.mostrar_gotejo, "Mostrar gotejo (fita e setores)")
                .on_hover_text("Desenha o projeto de gotejo calculado na comparação");
            if app.mostrar_gotejo {
                match app.comparacao.saida.as_ref().and_then(|s| s.gotejo.as_ref()) {
                    Some(g) => {
                        ui.add(egui::Label::new(tema::suave(format!(
                            "Traçado mais barato: {} · {} setores",
                            crate::comparar::tracado(g),
                            g.setores.len()
                        ))).wrap());
                    }
                    None => {
                        ui.label(tema::suave("Calculando o traçado da fita…"));
                    }
                }
            }

            let antes = app.projeto.fixo_por_posicao;
            ui.radio_value(
                &mut app.projeto.fixo_por_posicao,
                false,
                "1 canhão móvel de cada modelo",
            );
            ui.radio_value(
                &mut app.projeto.fixo_por_posicao,
                true,
                "1 canhão fixo por posição",
            );
            if antes != app.projeto.fixo_por_posicao {
                app.alteracao(
                    "modo_de_operacao",
                    json!({"fixo_por_posicao": app.projeto.fixo_por_posicao}),
                );
                app.atualizar(false);
            }

            tema::secao(ui, "Indicadores");
            if let Some(r) = app.resultado() {
                indicadores(ui, app, r);
                tema::secao(ui, "Lista de compra");
                compras(ui, &r.materiais);
            } else {
                ui.label(tema::suave("Aguardando cálculo do projeto."));
            }

            tema::secao(ui, "Já temos");
            ui.label(tema::suave(format!(
                "{:.0} m de cano 50 mm rosqueável",
                app.dados.cfg.movel.cano_50_existente_m
            )));
        });
}

fn indicadores(ui: &mut Ui, app: &App, r: &Resultado) {
    let turno = app.dados.demanda.turno_rega_dias;
    let n = app.projeto.canhoes.len();
    let trocas = n as f64 / turno;
    let horas_dia = r.horas_por_rega / turno;
    let mt = r.metricas;
    let cfg = &app.dados.cfg;
    let [x, y] = app.projeto.bomba;
    let disponivel = hidraulica::potencia_motor_disponivel_kw(cfg, app.dados.dem.cota(x, y));
    let rendimento = cfg.bomba.rendimento.base.unwrap_or(0.5);
    let consumo = cfg.bomba.consumo_l_kwh.media();
    let ref_gasolina = disponivel * turno * consumo;
    let cards = [
        (
            "Uniformidade CUC",
            format!("{:.0} %", mt.cuc * 100.0),
            "Bom ≥ 80 %".into(),
            tema::nivel(mt.cuc, 0.8, 0.7),
        ),
        (
            "Pouca água",
            format!("{:.1} %", mt.seca * 100.0),
            "Abaixo de ½ da média".into(),
            tema::nivel(-mt.seca, -0.05, -0.12),
        ),
        (
            "Água fora",
            format!("{:.0} %", mt.fora * 100.0),
            "Fora da lavoura".into(),
            tema::nivel(-mt.fora, -0.05, -0.10),
        ),
        (
            "Trocas por dia",
            format!("{trocas:.1}"),
            format!("{n} posições por rega"),
            tema::nivel(-trocas, -1.5, -2.5),
        ),
        (
            "Bomba ligada",
            format!("{horas_dia:.1} h/dia"),
            format!("{:.1} h por rega", r.horas_por_rega),
            tema::nivel(-horas_dia, -6.0, -9.0),
        ),
        (
            "Gasolina por rega",
            format!("{:.1} L", r.gasolina_l_por_rega),
            "Consumo estimado".into(),
            tema::nivel(
                -r.gasolina_l_por_rega,
                -6.0 * ref_gasolina,
                -9.0 * ref_gasolina,
            ),
        ),
    ];
    let largura = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
    for par in cards.as_chunks::<2>().0 {
        ui.horizontal(|ui| {
            for (titulo, valor, detalhe, cor) in par {
                cartao(ui, largura, titulo, valor, detalhe, *cor);
            }
        });
    }

    let extrema = r
        .canhoes
        .iter()
        .map(|c| hidraulica::potencia_eixo_kw(c.q_m3h, c.h_mca, rendimento))
        .max_by(f64::total_cmp);
    if let Some(kw) = extrema {
        let excede = kw > disponivel;
        let cor = if excede { tema::VERMELHO } else { tema::VERDE };
        let menor = r
            .canhoes
            .iter()
            .map(|c| c.p_mca)
            .min_by(f64::total_cmp)
            .unwrap_or_default();
        ui.add_space(4.0);
        ui.label(tema::suave(format!(
            "Menor pressão nos canhões  {menor:.1} mca"
        )));
        let texto = if excede {
            "A potência no eixo excede a disponível"
        } else {
            "Potência dentro do limite do motor"
        };
        ui.label(
            RichText::new(format!(
                "{texto}\n{kw:.2} kW no eixo · {disponivel:.2} kW disponíveis"
            ))
            .color(cor)
            .size(11.5),
        );
    }
}

fn cartao(ui: &mut Ui, largura: f32, titulo: &str, valor: &str, detalhe: &str, cor: Color32) {
    let resposta = Frame::new()
        .fill(tema::CARTAO)
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width((largura - 20.0).max(0.0));
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.add(Label::new(tema::suave(titulo)).truncate());
                ui.label(RichText::new(valor).size(20.0).strong());
                ui.add(Label::new(tema::suave(detalhe)).truncate());
            });
        })
        .response;
    let r = resposta.rect.shrink2(egui::vec2(0.0, 6.0));
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.min, egui::vec2(3.0, r.height())),
        2,
        cor,
    );
}

fn compras(ui: &mut Ui, m: &Materiais) {
    if m.itens.is_empty() {
        ui.label(tema::suave("Sem itens para comprar."));
    } else {
        let largura = ui.available_width();
        Grid::new("materiais")
            .striped(true)
            .num_columns(3)
            .max_col_width((largura - 120.0).max(95.0))
            .show(ui, |ui| {
                for t in ["Qtd.", "Item", "Subtotal"] {
                    ui.label(tema::suave(t));
                }
                ui.end_row();
                for item in &m.itens {
                    let cor = if item.opcional() {
                        tema::SUAVE
                    } else {
                        tema::TEXTO
                    };
                    ui.label(RichText::new(item.quantidade.to_string()).color(cor));
                    ui.add(Label::new(RichText::new(item.item.replace('→', " > ")).color(cor)).wrap())
                        .on_hover_text(&item.obs);
                    ui.label(RichText::new(brl(item.total())).color(cor));
                    ui.end_row();
                }
            });
    }
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Total").strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(brl(m.total_sem_opcionais()))
                    .color(tema::VERDE)
                    .size(19.0)
                    .strong(),
            );
        });
    });
    ui.label(tema::suave(format!("Com opcionais  {}", brl(m.total()))));
    ui.label(tema::suave(format!(
        "Cano 50 mm  {:.0} m   ·   Cano 75 mm  {:.0} m",
        m.cano_50_m, m.cano_75_m
    )));
}

fn brl(valor: f64) -> String {
    let numero = format!("{valor:.2}");
    let (inteiro, centavos) = numero.split_once('.').unwrap_or((&numero, "00"));
    let mut reais = String::new();
    let digitos = inteiro.trim_start_matches('-');
    for (i, c) in digitos.chars().enumerate() {
        if i > 0 && (digitos.len() - i).is_multiple_of(3) {
            reais.push('.');
        }
        reais.push(c);
    }
    let sinal = if valor < 0.0 { "-" } else { "" };
    format!("R$ {sinal}{reais},{centavos}")
}
