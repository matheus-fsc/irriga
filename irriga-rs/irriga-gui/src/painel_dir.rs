use egui::{Color32, Frame, Grid, Label, Margin, RichText, Slider, Ui};
use irriga_core::{hidraulica, Materiais, Resultado};
use serde_json::json;

use crate::{app::App, tema};

pub fn mostrar(ui: &mut Ui, app: &mut App) {
    if app.aba == crate::app::Aba::Gotejo {
        egui::ScrollArea::vertical()
            .id_salt("painel_gotejo")
            .show(ui, |ui| gotejo(ui, app));
        return;
    }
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

            let antes = app.projeto.fixo_por_posicao;
            let mut fixo = antes;
            ui.radio_value(&mut fixo, false, "1 canhão móvel de cada modelo");
            ui.radio_value(&mut fixo, true, "1 canhão fixo por posição");
            if antes != fixo {
                app.antes_de_mudar();
                app.projeto.fixo_por_posicao = fixo;
                app.alteracao("modo_de_operacao", json!({"fixo_por_posicao": fixo}));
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

const DIRECOES: [(f64, &str); 5] = [
    (-1.0, "Livre (o programa escolhe)"),
    (135.0, "Noroeste a sudeste"),
    (45.0, "Nordeste a sudoeste"),
    (90.0, "Norte a sul"),
    (0.0, "Leste a oeste"),
];

fn gotejo(ui: &mut Ui, app: &mut App) {
    ui.heading("Gotejo");
    ui.label("Direção das fileiras do plantio");
    let atual = app
        .projeto
        .direcao_plantio
        .or(app.dados.cfg.direcao_plantio_graus)
        .unwrap_or(-1.0);
    let nome = DIRECOES
        .iter()
        .find(|(v, _)| (*v - atual).abs() < 0.5 || (*v < 0.0 && atual < 0.0))
        .map_or_else(|| format!("{atual:.0}°"), |(_, n)| (*n).to_string());
    let mut escolha = atual;
    egui::ComboBox::from_id_salt("direcao_plantio")
        .selected_text(nome)
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            for (v, n) in DIRECOES {
                ui.selectable_value(&mut escolha, v, n);
            }
        });
    if escolha != atual {
        app.mudar_direcao(escolha);
    }
    ui.label(tema::suave("A fita segue a fileira do milho. \"Livre\" mostra quanto custaria se desse para virar o plantio."));

    let esp = app.dados.cfg.espacamento_fileiras_m();
    ui.label(format!("Fita no milho (fileiras a {:.2} m)", esp).replace('.', ","));
    let par = &mut app.comparacao.parametros;
    ui.radio_value(&mut par.fileiras_por_fita, 2, format!("1 fita a cada 2 fileiras ({:.1} m)", 2.0 * esp).replace('.', ","))
        .on_hover_text("Comum em solo argiloso: a água espalha para os lados e molha as duas fileiras. Metade da fita.");
    ui.radio_value(
        &mut par.fileiras_por_fita,
        1,
        format!("1 fita por fileira ({:.1} m)", esp).replace('.', ","),
    )
    .on_hover_text("Mais uniforme, mas o dobro de fita e de conectores.");
    ui.checkbox(&mut app.comparacao.parametros.otimizar_bomba, "Procurar a melhor posição da bomba no córrego")
        .on_hover_text("Testa a margem do córrego a cada 12 m. Desmarcado: usa a bomba do projeto (arraste no mapa).");

    let saida = app.comparacao.saida.as_ref();
    let Some(g) = saida.and_then(|s| s.gotejo_exibido()) else {
        match saida.and_then(|s| s.indisponivel.as_ref()) {
            Some(m) => {
                ui.label(RichText::new(format!("Gotejo indisponível: {m}")).color(tema::AMARELO))
            }
            None => ui.label(tema::suave("Calculando o traçado da fita…")),
        };
        return;
    };
    if app.comparacao.calculando() {
        ui.label(tema::suave("Recalculando…"));
    }
    let grav = saida.and_then(|s| s.gravidade.as_ref());
    if let Some(r) = grav {
        tema::secao(ui, "Reservatório e mangueira");
        Grid::new("ind_gravidade")
            .num_columns(2)
            .spacing([18.0, 5.0])
            .show(ui, |ui| {
                let mut linha = |a: &str, b: String| {
                    ui.label(tema::suave(a));
                    ui.label(RichText::new(b).strong());
                    ui.end_row();
                };
                linha("Água que chega", format!("{:.2} m³/h", r.vazao_entrada_m3h));
                linha("Por dia", format!("{:.0} m³", r.volume_dia_m3));
                linha("Fita no pico", format!("{:.0} m³/dia", r.demanda_dia_m3));
                linha("Coberto", format!("{:.0} %", 100.0 * r.cobertura));
                linha(
                    "Mangueira 1\" nova",
                    format!("{:.0} m", r.mangueira_extra_m),
                );
                linha(
                    "Terreno · água",
                    format!("{:.1} · {:.1} m", r.cota_terreno, r.cota_agua_min),
                );
                linha("Volume útil", format!("{:.0} m³", r.volume_util_m3));
                linha(
                    "Cava (topo)",
                    format!("{:.1} × {:.1} m", r.lado_topo_m, r.lado_topo_m),
                );
                linha(
                    "Fundo · fundura",
                    format!("{:.1} m · {:.1} m", r.lado_fundo_m, r.profundidade_m),
                );
                linha("Escavação", format!("{:.0} m³", r.escavacao_m3));
                linha(
                    "Retro ou à mão",
                    format!(
                        "~{:.0} h ou ~{:.0} dias",
                        r.horas_retro, r.dias_escavacao_manual
                    ),
                );
                linha("Lona", format!("{:.0} m²", r.lona_m2));
                linha("Compra total", format!("R$ {:.0}", r.custo_total));
            });
        if r.recorte.is_some() {
            ui.add(Label::new(tema::suave("Linha amarela tracejada = limite da água: além dela fica sem fita, para caber no que a mangueira entrega no pico.")).wrap());
        }
        for a in &r.avisos {
            ui.add(Label::new(RichText::new(a).color(tema::AMARELO)).wrap());
        }
    }
    tema::secao(ui, "Traçado");
    ui.add(Label::new(crate::comparar::tracado(g)).wrap());
    tema::secao(ui, "Indicadores");
    Grid::new("ind_gotejo")
        .num_columns(2)
        .spacing([18.0, 5.0])
        .show(ui, |ui| {
            let mut linha = |a: &str, b: String| {
                ui.label(tema::suave(a));
                ui.label(RichText::new(b).strong());
                ui.end_row();
            };
            let fpf = app.comparacao.parametros.fileiras_por_fita.max(1) as usize;
            linha("Fileiras de milho", format!("≈ {}", g.n_linhas_fita * fpf));
            linha("Linhas de fita", format!("{}", g.n_linhas_fita));
            linha("Trechos (conectores)", format!("{}", g.linhas.len()));
            linha("Fita", format!("{:.0} m", g.comprimento_total_m));
            linha("Setores", format!("{}", g.setores.len()));
            if grav.is_some() {
                linha(
                    "Rega no pico",
                    format!("{:.1} h/dia (sem bomba)", g.horas_dia_pico),
                );
            } else {
                linha("Bomba no pico", format!("{:.1} h/dia", g.horas_dia_pico));
            }
            linha("Registros por dia", format!("{:.1}", g.trocas_dia_pico));
            linha("Gasolina", format!("{:.0} L/safra", g.combustivel_l_safra));
            linha(
                "Fita nova",
                format!("R$ {:.0}/safra", g.reposicao_por_safra),
            );
        });
    tema::secao(ui, "Setores");
    Grid::new("setores_gotejo")
        .striped(true)
        .num_columns(5)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for t in ["Nº", "m³/h", "Motor", "mca", "h/safra"] {
                ui.label(tema::suave(t));
            }
            ui.end_row();
            for (i, h) in g.hid.iter().enumerate() {
                ui.label(format!("{}", i + 1));
                ui.label(format!("{:.1}", h.vazao_m3h));
                if grav.is_some() {
                    ui.label("sem bomba");
                } else {
                    ui.label(format!("{:.0} %", 100.0 * h.rotacao));
                }
                ui.label(format!("{:.1}", h.p_entrada_mca));
                ui.label(format!("{:.0}", h.horas_safra));
                ui.end_row();
            }
        });
    for a in &g.avisos {
        ui.add(Label::new(RichText::new(a).color(tema::AMARELO)).wrap());
    }
    tema::secao(ui, "Lista de compra");
    compras(ui, &g.materiais);
}

pub fn compras(ui: &mut Ui, m: &Materiais) {
    if m.itens.is_empty() {
        ui.label(tema::suave("Sem itens para comprar."));
    } else {
        let largura = ui.available_width();
        Grid::new(ui.next_auto_id())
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
                    ui.add(
                        Label::new(RichText::new(item.item.replace('→', " > ")).color(cor)).wrap(),
                    )
                    .on_hover_text(tema::sem_travessao(&item.obs));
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
