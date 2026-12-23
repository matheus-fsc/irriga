use egui::{Button, DragValue, Grid, RichText, Ui};
use irriga_core::emissor::ModeloEmissor;
use serde_json::json;

use crate::{app::App, tema};

pub struct Catalogo {
    selecionado: Option<usize>,
    rascunho: ModeloEmissor,
    erro: Option<String>,
}

impl Default for Catalogo {
    fn default() -> Self {
        Self {
            selecionado: None,
            rascunho: ModeloEmissor {
                nome: String::new(),
                vazao_m3h: 20.0,
                pressao_nominal_mca: 30.0,
                raio_m: 28.0,
                preco: 0.0,
                ja_tem: 0,
                angulo_min: 180.0,
                fonte: String::new(),
                tabela: None,
            },
            erro: None,
        }
    }
}

pub fn mostrar(ctx: &egui::Context, app: &mut App) {
    let mut catalogo = std::mem::take(&mut app.catalogo);
    let mut aberto = app.catalogo_aberto;
    egui::Window::new("Catálogo de canhões (dimensionar)")
        .open(&mut aberto)
        .default_width(730.0)
        .collapsible(false)
        .vscroll(true)
        .show(ctx, |ui| catalogo.mostrar(ui, app));
    app.catalogo_aberto = aberto;
    app.catalogo = catalogo;
}

impl Catalogo {
    fn mostrar(&mut self, ui: &mut Ui, app: &mut App) {
        if self
            .selecionado
            .is_some_and(|i| i >= app.projeto.catalogo.len())
        {
            self.selecionado = None;
            self.erro = None;
        }
        ui.horizontal(|ui| {
            if ui.button("Novo modelo").clicked() {
                *self = Self::default();
            }
            if let Some(erro) = &self.erro {
                ui.label(RichText::new(erro).color(tema::VERMELHO));
            }
        });

        Grid::new("tabela_catalogo").striped(true).show(ui, |ui| {
            for t in [
                "Modelo",
                "m³/h",
                "mca",
                "Raio (m)",
                "Preço (R$)",
                "Já tem",
                "Setor mín.",
            ] {
                ui.label(tema::suave(t));
            }
            ui.end_row();
            for (i, m) in app.projeto.catalogo.iter().enumerate() {
                if ui
                    .selectable_label(self.selecionado == Some(i), &m.nome)
                    .on_hover_text(tema::sem_travessao(&m.fonte))
                    .clicked()
                {
                    self.selecionado = Some(i);
                    self.rascunho = m.clone();
                    self.erro = None;
                }
                ui.label(format!("{:.2}", m.vazao_m3h));
                ui.label(format!("{:.1}", m.pressao_nominal_mca));
                ui.label(format!("{:.1}", m.raio_m));
                ui.label(format!("{:.2}", m.preco));
                ui.label(m.ja_tem.to_string());
                ui.label(format!("{:.0}°", m.angulo_min));
                ui.end_row();
            }
        });

        tema::secao(
            ui,
            if self.selecionado.is_some() {
                "Editar modelo"
            } else {
                "Adicionar modelo"
            },
        );
        let r = &mut self.rascunho;
        Grid::new("editor_catalogo").show(ui, |ui| {
            ui.label("Nome");
            ui.text_edit_singleline(&mut r.nome);
            ui.end_row();
            ui.label("Vazão (m³/h)");
            ui.add(DragValue::new(&mut r.vazao_m3h).speed(0.1));
            ui.end_row();
            ui.label("Pressão nominal (mca)");
            ui.add(DragValue::new(&mut r.pressao_nominal_mca).speed(0.1));
            ui.end_row();
            ui.label("Raio nominal (m)");
            ui.add(DragValue::new(&mut r.raio_m).speed(0.1));
            ui.end_row();
            ui.label("Preço (R$)");
            ui.add(DragValue::new(&mut r.preco).speed(1).fixed_decimals(2));
            ui.end_row();
            ui.label("Já tem (unidades)");
            ui.add(DragValue::new(&mut r.ja_tem));
            ui.end_row();
            ui.label("Setor mínimo");
            ui.add(
                DragValue::new(&mut r.angulo_min)
                    .range(0.0..=360.0)
                    .suffix("°"),
            );
            ui.end_row();
            ui.label("Fonte");
            ui.add(
                egui::TextEdit::multiline(&mut r.fonte)
                    .desired_width(420.0)
                    .desired_rows(2),
            );
            ui.end_row();
        });

        let i = self.selecionado;
        let em_uso = i.is_some_and(|i| {
            app.projeto
                .canhoes
                .iter()
                .any(|c| c.modelo == app.projeto.catalogo[i].nome)
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if i.is_some() {
                    "Salvar modelo"
                } else {
                    "Adicionar modelo"
                })
                .clicked()
            {
                self.gravar(app);
            }

            let apagar = ui.add_enabled(
                i.is_some() && !em_uso && app.projeto.catalogo.len() > 1,
                Button::new("Apagar"),
            );
            if apagar.clicked() {
                app.antes_de_mudar();
                let removido = app.projeto.catalogo.remove(i.unwrap());
                if app.modelo_novo == removido.nome {
                    app.modelo_novo.clone_from(&app.projeto.catalogo[0].nome);
                }
                app.alteracao("apagar_modelo", json!({"modelo": removido.nome}));
                *self = Self::default();
            }
            if em_uso {
                apagar.on_disabled_hover_text(
                    "Modelo em uso. Mude os canhões para outro modelo antes de apagar.",
                );
            } else if app.projeto.catalogo.len() == 1 {
                apagar.on_disabled_hover_text("Mantenha pelo menos um modelo no catálogo.");
            }

            if let Some(i) = self.selecionado {
                if ui
                    .add_enabled(
                        !app.projeto.canhoes.is_empty(),
                        Button::new("Usar em todos"),
                    )
                    .clicked()
                {
                    let nome = app.projeto.catalogo[i].nome.clone();
                    app.iniciar_grupo();
                    for posicao in 0..app.projeto.canhoes.len() {
                        app.mudar_modelo(posicao, nome.clone());
                    }
                    app.terminar_grupo();
                }
                if ui.button("Usar nos novos").clicked() {
                    app.modelo_novo.clone_from(&app.projeto.catalogo[i].nome);
                }
            }
        });
    }

    fn gravar(&mut self, app: &mut App) {
        self.rascunho.nome = self.rascunho.nome.trim().to_owned();
        self.rascunho.fonte = self.rascunho.fonte.trim().to_owned();
        let modelo = &self.rascunho;
        let nome = &modelo.nome;
        let catalogo = &app.projeto.catalogo;
        if nome.is_empty() {
            self.erro = Some("Informe o nome do modelo.".into());
            return;
        }
        if catalogo
            .iter()
            .enumerate()
            .any(|(i, m)| self.selecionado != Some(i) && &m.nome == nome)
        {
            self.erro = Some("Já existe um modelo com esse nome.".into());
            return;
        }
        if [modelo.vazao_m3h, modelo.pressao_nominal_mca, modelo.raio_m]
            .into_iter()
            .any(|v| !v.is_finite() || v <= 0.0)
            || !modelo.preco.is_finite()
            || modelo.preco < 0.0
            || !(0.0 < modelo.angulo_min && modelo.angulo_min <= 360.0)
        {
            self.erro = Some("Confira vazão, pressão, raio, preço e setor mínimo.".into());
            return;
        }

        self.erro = None;
        if let Some(i) = self.selecionado {
            if &catalogo[i] == modelo {
                return;
            }
            app.iniciar_grupo();
            app.antes_de_mudar();
            let anterior = std::mem::replace(&mut app.projeto.catalogo[i], modelo.clone());
            if anterior.nome != *nome {
                for posicao in 0..app.projeto.canhoes.len() {
                    if app.projeto.canhoes[posicao].modelo == anterior.nome {
                        app.mudar_modelo(posicao, nome.clone());
                    }
                }
                if app.modelo_novo == anterior.nome {
                    app.modelo_novo.clone_from(nome);
                }
            }
            app.alteracao(
                "editar_modelo",
                json!({"antes": anterior, "depois": modelo}),
            );
            app.atualizar(false);
            app.terminar_grupo();
        } else {
            self.selecionado = Some(app.projeto.catalogo.len());
            app.antes_de_mudar();
            app.projeto.catalogo.push(modelo.clone());
            app.alteracao("adicionar_modelo", json!({"modelo": modelo}));
        }
    }
}
