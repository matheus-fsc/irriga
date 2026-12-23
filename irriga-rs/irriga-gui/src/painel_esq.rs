use egui::{Align2, Button, ComboBox, DragValue, FontId, Pos2, Rect, RichText, Sense, Ui};
use serde_json::json;

use crate::{
    app::{Aba, App},
    tema,
};

pub fn mostrar(ui: &mut Ui, app: &mut App) {
    let aba = app.aba;
    if aba == Aba::Canhao {
        egui::Panel::bottom("abrir_catalogo")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                top: 8,
                ..egui::Margin::ZERO
            }))
            .show(ui, |ui| {
                if ui
                    .button(RichText::new("Catálogo de canhões (dimensionar)…").color(tema::VERDE))
                    .clicked()
                {
                    app.catalogo_aberto = true;
                }
            });
    }
    egui::ScrollArea::vertical()
        .id_salt("conteudo_esquerda")
        .show(ui, |ui| {
            ui.label(tema::suave("PROJETO"));
            ui.heading(format!(
                "{}{}",
                tema::sem_travessao(&app.projeto.nome),
                app.marcador_projeto()
            ));
            ui.horizontal(|ui| {
                if app.projeto.protegido {
                    tema::cadeado(ui);
                    ui.label(tema::suave("Protegido"));
                }
                if let Some(nome) = app.caminho.as_ref().and_then(|p| p.file_name()) {
                    ui.add(egui::Label::new(tema::suave(nome.to_string_lossy())).truncate());
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding.x = 5.0;
                if ui
                    .button("Novo")
                    .on_hover_text("Novo projeto do zero")
                    .clicked()
                {
                    app.pedir_novo();
                }
                if ui.button("Abrir…").clicked() {
                    app.pedir_abrir();
                }
                if ui.button("Salvar").clicked() {
                    app.salvar(false);
                }
                if ui.button("Salvar como…").clicked() {
                    app.salvar(true);
                }
            });

            tema::secao(ui, "Área da lavoura");
            area(ui, app);
            match aba {
                Aba::Gotejo => {
                    gotejo(ui, app);
                    return;
                }
                Aba::Comparar => {
                    ui.add_space(6.0);
                    ui.label(tema::suave(
                        "As opções são calculadas com este projeto: posições dos canhões, bomba e áreas fora. \
                         Mude na aba Canhão ou Gotejo e a comparação se refaz.",
                    ));
                    return;
                }
                Aba::Canhao => {}
            }
            tema::secao(ui, "Canhões · ordem da rega");
            lista(ui, app);
            ui.horizontal(|ui| {
                let i = app.selecionado;
                let subir = i.and_then(|i| i.checked_sub(1));
                let descer = i.map(|i| i + 1).filter(|&j| j < app.projeto.canhoes.len());
                if ui
                    .add_enabled(subir.is_some(), Button::new("Subir"))
                    .on_hover_text("Subir na ordem de rega")
                    .clicked()
                {
                    app.reordenar(i.unwrap(), subir.unwrap());
                }
                if ui
                    .add_enabled(descer.is_some(), Button::new("Descer"))
                    .on_hover_text("Descer na ordem de rega")
                    .clicked()
                {
                    app.reordenar(i.unwrap(), descer.unwrap());
                }
                if ui
                    .add_enabled(i.is_some(), Button::new("Remover"))
                    .clicked()
                {
                    app.pedir_remocao(i.unwrap());
                }
            });
            ui.checkbox(&mut app.adicionar, "Adicionar ao clicar");
            ui.label(tema::suave("Modelo para novos"));
            escolher_modelo(
                ui,
                "modelo_novo",
                &app.projeto.catalogo,
                &mut app.modelo_novo,
            );

            tema::secao(ui, "Canhão selecionado");
            if let Some(i) = app.selecionado {
                editor(ui, app, i);
            } else {
                ui.label(tema::suave("Selecione um canhão na lista ou no mapa."));
            }
        });
}

fn area(ui: &mut Ui, app: &mut App) {
    ui.horizontal(|ui| {
        let desenhando = app.desenhando_fora.is_some();
        if ui.selectable_label(desenhando, "Desenhar área fora")
            .on_hover_text("Marca um pedaço da lavoura que não será irrigado (canto caro, encharcado, sequeiro). Clique direito numa área para remover.")
            .clicked()
        {
            app.desenhando_fora = if desenhando { None } else { Some(Vec::new()) };
        }
        let n = app.projeto.fora.len();
        if n > 0 {
            ui.label(tema::suave(format!("{n} área(s) fora")));
        }
    });
    if app.aba != Aba::Canhao {
        if let Some(g) = app
            .comparacao
            .saida
            .as_ref()
            .and_then(|s| s.gotejo_exibido())
        {
            let total = app.dados.grade.n_dentro() as f64;
            let irrigada: f64 = g.setores.iter().map(|s| s.area_m2).sum();
            ui.label(tema::suave(format!(
                "Área com fita {:.0} m² ({:.0} % da lavoura)",
                irrigada,
                100.0 * irrigada / total.max(1.0)
            )));
        }
    } else if let Some(r) = app.resultado() {
        let total = app.dados.grade.n_dentro() as f64;
        ui.label(tema::suave(format!(
            "Área irrigada {:.0} m² ({:.0} % da lavoura)",
            r.area_irrigada_m2,
            100.0 * r.area_irrigada_m2 / total.max(1.0)
        )));
    }
}

fn gotejo(ui: &mut Ui, app: &mut App) {
    tema::secao(ui, "Fita");
    if let Some(e) = app.dados.cfg.catalogo_gotejo.first() {
        ui.label(RichText::new(&e.nome).strong());
        ui.label(tema::suave(format!(
            "{:.0} L/h por metro a {:.0} mca · trabalha de {:.0} a {:.0} mca · dura {:.0} safra(s)",
            e.vazao_l_h_m,
            e.pressao_nominal_mca,
            e.pressao_min_mca,
            e.pressao_max_mca,
            e.vida_safras
        )));
        let esp = app.dados.cfg.espacamento_fileiras_m();
        let n = app.comparacao.parametros.fileiras_por_fita.max(1);
        let virgula = |v: f64, casas: usize| format!("{v:.casas$}").replace('.', ",");
        ui.label(tema::suave(if n == 1 {
            format!(
                "1 linha de fita por fileira de milho ({} m).",
                virgula(esp, 2)
            )
        } else {
            format!(
                "1 linha de fita a cada {} m ({n} fileiras de milho a {} m).",
                virgula(esp * f64::from(n), 1),
                virgula(esp, 2)
            )
        }));
    }
    ui.label(tema::suave(if app.projeto.reservatorio.is_some() {
        "Com reservatório a fita é alimentada por gravidade: a bomba não entra."
    } else if app.comparacao.parametros.otimizar_bomba {
        "A bomba fica onde o gotejo sai mais barato na margem do córrego (desmarque no painel da direita para escolher)."
    } else {
        "Arraste a BOMBA no mapa para mudar a captação; o traçado se refaz."
    }));
    tema::secao(ui, "Reservatório (gravidade)");
    let mut procurar = false;
    let mut novo: Option<Option<irriga_core::projeto::Reservatorio>> = None;
    match app.projeto.reservatorio.clone() {
        None => {
            ui.label(tema::suave(
                "A mangueira da captação alta enche um reservatório escavado perto da lavoura e a água desce até a fita sem bomba.",
            ));
            if ui
                .button("Pôr reservatório no melhor lugar")
                .on_hover_text("Testa o relevo em volta da lavoura (alguns segundos)")
                .clicked()
            {
                procurar = true;
            }
        }
        Some(r) => {
            ui.label(tema::suave(
                "Arraste o RESERVATÓRIO no mapa: a mangueira, a cava e a fita se refazem.",
            ));
            ui.horizontal(|ui| {
                ui.label("Fundura da cava");
                let mut p = r.profundidade_m;
                if ui
                    .add(
                        egui::DragValue::new(&mut p)
                            .range(1.0..=4.0)
                            .speed(0.05)
                            .suffix(" m"),
                    )
                    .changed()
                {
                    novo = Some(Some(irriga_core::projeto::Reservatorio {
                        profundidade_m: p,
                        ..r.clone()
                    }));
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Procurar melhor lugar").clicked() {
                    procurar = true;
                }
                if ui
                    .button("Tirar reservatório")
                    .on_hover_text("Volta para o gotejo com bomba no córrego")
                    .clicked()
                {
                    novo = Some(None);
                }
            });
        }
    }
    if let Some(n) = novo {
        app.definir_reservatorio(n);
    }
    if procurar {
        app.procurar_reservatorio();
    }
    tema::secao(ui, "Setores · ordem da rega");
    let Some(g) = app
        .comparacao
        .saida
        .as_ref()
        .and_then(|s| s.gotejo_exibido())
    else {
        ui.label(tema::suave("Calculando…"));
        return;
    };
    egui::Grid::new("lista_setores")
        .striped(true)
        .num_columns(4)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for t in ["Setor", "Fita", "Trechos", "Horas/rega"] {
                ui.label(tema::suave(t));
            }
            ui.end_row();
            for (k, (s, h)) in g.setores.iter().zip(&g.hid).enumerate() {
                let cor = crate::mapa::CORES_SETOR[k % crate::mapa::CORES_SETOR.len()];
                ui.horizontal(|ui| {
                    let (r, p) = ui.allocate_painter(egui::vec2(12.0, 12.0), Sense::hover());
                    p.circle_filled(r.rect.center(), 5.5, cor);
                    ui.label(RichText::new(format!("{}", k + 1)).strong());
                });
                ui.label(format!("{:.0} m", s.comprimento_m));
                ui.label(format!("{}", s.linhas.len()));
                // horas por rega = horas da safra / nº de regas do setor
                let regas = (g.trocas_safra / g.setores.len().max(1) as f64).max(1.0);
                ui.label(format!("{:.1} h", h.horas_safra / regas));
                ui.end_row();
            }
        });
    ui.label(tema::suave(format!(
        "Cada setor é regado a cada ~3 dias; no pico são {:.1} viradas de registro por dia.",
        g.trocas_dia_pico
    )));
}

pub fn escolher_modelo(
    ui: &mut Ui,
    id: &str,
    catalogo: &[irriga_core::emissor::ModeloEmissor],
    valor: &mut String,
) {
    ComboBox::from_id_salt(id)
        .selected_text(valor.as_str())
        .truncate()
        .width(ui.available_width() - 8.0)
        .show_ui(ui, |ui| {
            for m in catalogo {
                if ui.selectable_label(*valor == m.nome, &m.nome).clicked() {
                    valor.clone_from(&m.nome);
                }
            }
        });
}

fn lista(ui: &mut Ui, app: &mut App) {
    if app.projeto.canhoes.is_empty() {
        ui.label(tema::suave("Nenhum canhão posicionado."));
        return;
    }
    let largura = ui.available_width();
    let posicoes = |r: Rect| {
        let x = r.left();
        [
            x + 11.0,
            x + 31.0,
            r.right() - 101.0,
            r.right() - 72.0,
            r.right() - 42.0,
            r.right() - 14.0,
        ]
    };
    let (cabecalho, _) = ui.allocate_exact_size(egui::vec2(largura, 19.0), Sense::hover());
    let fonte = FontId::proportional(10.5);
    for (i, (x, t)) in posicoes(cabecalho)
        .into_iter()
        .zip(["Nº", "Modelo", "mca", "m", "h", "Trava"])
        .enumerate()
    {
        let alinhar = if i == 1 {
            Align2::LEFT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        ui.painter().text(
            Pos2::new(x, cabecalho.center().y),
            alinhar,
            t,
            fonte.clone(),
            tema::SUAVE,
        );
    }

    let id = ui.scope_id().with("selecao_lista");
    let anterior = ui.ctx().data(|d| d.get_temp::<usize>(id));
    if let Some(i) = app.selecionado {
        ui.ctx().data_mut(|d| d.insert_temp(id, i));
    } else {
        ui.ctx().data_mut(|d| d.remove::<usize>(id));
    }
    let mut selecao = None;
    egui::ScrollArea::vertical()
        .id_salt("ordem_da_rega")
        .max_height(181.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, c) in app.projeto.canhoes.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(largura, 22.0), Sense::click());
                let selecionado = app.selecionado == Some(i);
                if selecionado && anterior != Some(i) {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                if resp.clicked() {
                    selecao = Some(i);
                }
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let h = app.resultado().and_then(|r| r.canhoes.get(i));
                let fundo = if selecionado {
                    ui.visuals().selection.bg_fill
                } else if resp.hovered() {
                    tema::BORDA
                } else {
                    tema::CARTAO
                };
                let p = ui.painter();
                p.rect_filled(r, 4, fundo);
                let [n, modelo, pressao, raio, horas, trava] = posicoes(r);
                let y = r.center().y;
                let cor = h.map_or(tema::SUAVE, |h| {
                    tema::pressao(h.p_mca, app.dados.cfg.movel.pressao_minima_aceita_mca)
                });
                p.text(
                    Pos2::new(n, y),
                    Align2::CENTER_CENTER,
                    i + 1,
                    fonte.clone(),
                    cor,
                );
                let limite_modelo = Rect::from_min_max(
                    egui::pos2(modelo, r.top()),
                    egui::pos2(pressao - 17.0, r.bottom()),
                );
                let texto = c.modelo.split(" (").next().unwrap_or(&c.modelo);
                p.with_clip_rect(limite_modelo.intersect(ui.clip_rect()))
                    .text(
                        Pos2::new(modelo, y),
                        Align2::LEFT_CENTER,
                        texto,
                        fonte.clone(),
                        tema::TEXTO,
                    );
                let valores = h.map_or_else(
                    || ["…".into(), "…".into(), "…".into()],
                    |h| {
                        [
                            format!("{:.0}", h.p_mca),
                            format!("{:.0}", h.r_m),
                            format!("{:.1}", h.t_h),
                        ]
                    },
                );
                for (x, t) in [pressao, raio, horas].into_iter().zip(valores) {
                    p.text(
                        Pos2::new(x, y),
                        Align2::CENTER_CENTER,
                        t,
                        fonte.clone(),
                        cor,
                    );
                }
                if c.travado {
                    tema::pintar_cadeado(p, Pos2::new(trava, y));
                }
                resp.on_hover_text(&c.modelo);
            }
        });
    if let Some(selecao) = selecao {
        app.selecionar(Some(selecao));
    }
}

fn editor(ui: &mut Ui, app: &mut App, i: usize) {
    ui.label(RichText::new(format!("Canhão nº {}", i + 1)).strong());
    let mut modelo = app.projeto.canhoes[i].modelo.clone();
    escolher_modelo(ui, "modelo_selecionado", &app.projeto.catalogo, &mut modelo);
    app.mudar_modelo(i, modelo);

    let auto = app
        .resultado()
        .and_then(|r| r.canhoes.get(i))
        .map(|h| (h.setor_ini, h.setor_larg));
    let canhao = app.projeto.canhoes[i].clone();
    let setor_antes = (canhao.setor_auto, canhao.ini, canhao.larg);
    let mut setor_auto = canhao.setor_auto;
    let mut ini_salvo = canhao.ini;
    let mut larg_salvo = canhao.larg;
    if ui.checkbox(&mut setor_auto, "Setor automático").changed() && !setor_auto {
        if let Some((inicio, abertura)) = auto {
            ini_salvo = inicio;
            larg_salvo = abertura;
        }
    }
    let (mut ini, mut larg) = if setor_auto {
        auto.unwrap_or((ini_salvo, larg_salvo))
    } else {
        (ini_salvo, larg_salvo)
    };
    ui.add_enabled_ui(!setor_auto, |ui| {
        ui.horizontal(|ui| {
            ui.label("Início");
            ui.add(
                DragValue::new(&mut ini)
                    .speed(1)
                    .range(0.0..=359.99)
                    .max_decimals(1)
                    .suffix("°"),
            );
            ui.label("Abertura");
            ui.add(
                DragValue::new(&mut larg)
                    .speed(1)
                    .range(30.0..=360.0)
                    .max_decimals(1)
                    .suffix("°"),
            );
        });
    });
    if !setor_auto {
        ini_salvo = ini;
        larg_salvo = larg;
    }
    let setor_depois = (setor_auto, ini_salvo, larg_salvo);
    let mut travado = canhao.travado;
    let mudou_trava = ui.checkbox(&mut travado, "Travado").changed();
    ui.label("Motivo da posição");
    let mut motivo_local = canhao.motivo.clone();
    let texto_motivo = ui.add(
        egui::TextEdit::multiline(&mut motivo_local)
            .id_salt(("motivo", i))
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    let motivo = texto_motivo.changed().then_some(motivo_local);

    if setor_antes != setor_depois {
        app.antes_de_mudar();
        let c = &mut app.projeto.canhoes[i];
        c.setor_auto = setor_auto;
        c.ini = ini_salvo;
        c.larg = larg_salvo;
        app.alteracao(
            "setor",
            json!({"canhao": i + 1, "antes": setor_antes, "depois": setor_depois}),
        );
        app.atualizar(false);
    }
    if mudou_trava {
        app.antes_de_mudar();
        app.projeto.canhoes[i].travado = travado;
        app.alteracao(
            if travado {
                "travar_canhao"
            } else {
                "destravar_canhao"
            },
            json!({"canhao": i + 1, "travado": travado}),
        );
    }
    if let Some(motivo) = motivo {
        app.antes_de_mudar();
        app.projeto.canhoes[i].motivo = motivo.clone();
        app.alteracao(
            "motivo",
            json!({"canhao": i + 1, "antes": canhao.motivo, "depois": motivo}),
        );
    }

    if texto_motivo.lost_focus() {
        app.finalizar_motivo();
    }

    let canhao = &app.projeto.canhoes[i];
    let cota = app.dados.dem.cota(canhao.x, canhao.y);
    ui.label(tema::suave(format!("Cota do terreno  {cota:.1} m")));
    if let Some(h) = app.resultado().and_then(|r| r.canhoes.get(i)) {
        ui.label(format!(
            "{:.1} mca   ·   {:.1} m³/h   ·   raio {:.1} m",
            h.p_mca, h.q_m3h, h.r_m
        ));
        ui.label(tema::suave(format!(
            "{:.1} h por rega   ·   setor {:.0}°",
            h.t_h, h.setor_larg
        )));
        ui.label(tema::suave(format!(
            "Intensidade {:.1} mm/h   ·   pico {:.1}",
            h.intensidade.media_mm_h, h.intensidade.pico_mm_h
        )));
        let cor = match h.risco_escoamento {
            "ok" => tema::VERDE,
            "atenção" => tema::AMARELO,
            _ => tema::VERMELHO,
        };
        ui.label(
            RichText::new(format!("Risco de escoamento · {}", h.risco_escoamento))
                .size(11.5)
                .color(cor),
        );
    }
}
