use egui::{CentralPanel, Context, Frame, Margin, Modal, Panel, RichText, Ui};
use irriga_core::{geo::Pt, Canhao, Dados, Projeto, Resultado};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    catalogo::Catalogo,
    historico::Historico,
    mapa::{AcaoMapa, Alvo, MapaUi, Vista},
    motor::{self, Origem, Simulacao, Trabalhador},
    projeto, tema, Opcoes,
};

const MAX_PASSOS: usize = 100;

fn empilhar_estado(pilha: &mut Vec<Projeto>, estado: Projeto) {
    if pilha.len() == MAX_PASSOS {
        pilha.remove(0);
    }
    pilha.push(estado);
}

enum Dialogo {
    Novo(String),
    Abrir(PathBuf),
    Remover(usize),
}

pub struct App {
    pub dados: Arc<Dados>,
    pub projeto: Projeto,
    pub caminho: Option<PathBuf>,
    pasta_projetos: PathBuf,
    pub selecionado: Option<usize>,
    pub modelo_novo: String,
    pub adicionar: bool,
    pub vento: bool,
    pub satelite: bool,
    pub alcance: bool,
    pub catalogo: Catalogo,
    pub catalogo_aberto: bool,
    historico: Historico,
    dialogo: Option<Dialogo>,
    mapa: MapaUi,
    trabalhador: Option<Trabalhador>,
    resultado: Option<Resultado>,
    revisao: u64,
    revisao_resultado: Option<u64>,
    recalcular: bool,
    editando_pressao: Option<f64>,
    origem: Origem,
    status: Option<(String, bool)>,
    novo_sem_salvar: bool,
    pub comparacao: crate::comparar::Comparacao,
    /// vértices da área fora sendo desenhada
    pub desenhando_fora: Option<Vec<Pt>>,
    pub aba: Aba,
    pub letra: f32,
    desfazer: Vec<Projeto>,
    refazer: Vec<Projeto>,
    agrupando: bool,
    grupo_usado: bool,
    /// faixa "versão alpha" no topo (fechada pelo usuário só nesta sessão)
    aviso_alpha: bool,
}

impl App {
    pub fn novo(ctx: &Context, opcoes: &Opcoes, dados: Dados, projeto: Projeto) -> Self {
        tema::aplicar(ctx);
        let dados = Arc::new(dados);
        let mapa = MapaUi::novo(ctx, &opcoes.dados, &dados);
        let pasta_projetos = opcoes
            .projeto
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .to_owned();
        let mut app = Self {
            modelo_novo: projeto.catalogo[0].nome.clone(),
            projeto,
            caminho: Some(opcoes.projeto.clone()),
            pasta_projetos,
            selecionado: None,
            adicionar: false,
            vento: false,
            satelite: true,
            alcance: true,
            catalogo: Catalogo::default(),
            catalogo_aberto: false,
            historico: Historico::default(),
            dialogo: None,
            mapa,
            trabalhador: None,
            resultado: None,
            revisao: 0,
            revisao_resultado: None,
            recalcular: false,
            editando_pressao: None,
            origem: if opcoes.falso {
                Origem::Falso
            } else {
                Origem::Real
            },
            status: None,
            novo_sem_salvar: false,
            comparacao: crate::comparar::Comparacao::nova(&dados),
            desenhando_fora: None,
            aba: Aba::Canhao,
            letra: 1.1,
            desfazer: Vec::new(),
            refazer: Vec::new(),
            agrupando: false,
            grupo_usado: false,
            aviso_alpha: true,
            dados,
        };
        ctx.set_zoom_factor(app.letra);
        if opcoes.comparar {
            app.aba = Aba::Comparar;
        } else if opcoes.gotejo {
            app.aba = Aba::Gotejo;
        }
        if opcoes.captura.is_some() {
            let inicial = motor::calcular(
                &app.dados,
                &app.projeto,
                app.vento,
                opcoes.falso,
                app.revisao,
            );
            app.receber(ctx, inicial);
            app.selecionado = (!app.projeto.canhoes.is_empty()).then_some(0);
            if opcoes.comparar || opcoes.gotejo {
                let (d, p) = (Arc::clone(&app.dados), app.projeto.clone());
                app.comparacao.calcular_agora(&d, &p, app.revisao);
            }
        } else {
            let trabalhador =
                Trabalhador::iniciar(Arc::clone(&app.dados), opcoes.falso, ctx.clone());
            trabalhador.solicitar(&app.projeto, app.vento, app.revisao);
            app.trabalhador = Some(trabalhador);
        }
        app
    }

    pub fn resultado(&self) -> Option<&Resultado> {
        self.resultado.as_ref()
    }

    pub fn alteracao(&mut self, acao: &str, detalhes: Value) {
        self.historico.registrar(acao, detalhes);
        self.status = None;
    }

    /// Guarda o estado do projeto antes de uma alteração (um passo de desfazer).
    pub fn antes_de_mudar(&mut self) {
        if self.agrupando {
            self.grupo_usado = true;
            self.refazer.clear();
            return;
        }
        empilhar_estado(&mut self.desfazer, self.projeto.clone());
        self.refazer.clear();
    }

    /// Agrupa várias alterações (arraste, edição em lote) num único passo.
    pub fn iniciar_grupo(&mut self) {
        if self.agrupando {
            return;
        }
        empilhar_estado(&mut self.desfazer, self.projeto.clone());
        self.agrupando = true;
        self.grupo_usado = false;
    }

    pub fn terminar_grupo(&mut self) {
        if !self.agrupando {
            return;
        }
        if !self.grupo_usado {
            self.desfazer.pop();
        }
        self.agrupando = false;
        self.grupo_usado = false;
    }

    fn ajustar_apos_historico(&mut self) {
        if let Some(i) = self.selecionado {
            if i >= self.projeto.canhoes.len() {
                self.selecionado = None;
            }
        }
        if self.projeto.modelo(&self.modelo_novo).is_none() {
            if let Some(modelo) = self.projeto.catalogo.first() {
                self.modelo_novo = modelo.nome.clone();
            }
        }
        self.editando_pressao = None;
    }

    pub fn desfazer(&mut self) {
        let Some(anterior) = self.desfazer.pop() else {
            return;
        };
        let atual = std::mem::replace(&mut self.projeto, anterior);
        empilhar_estado(&mut self.refazer, atual);
        self.ajustar_apos_historico();
        self.alteracao("desfazer", json!({}));
        self.atualizar(true);
    }

    pub fn refazer(&mut self) {
        let Some(proximo) = self.refazer.pop() else {
            return;
        };
        let atual = std::mem::replace(&mut self.projeto, proximo);
        empilhar_estado(&mut self.desfazer, atual);
        self.ajustar_apos_historico();
        self.alteracao("refazer", json!({}));
        self.atualizar(true);
    }

    pub fn pode_desfazer(&self) -> bool {
        !self.desfazer.is_empty()
    }

    pub fn pode_refazer(&self) -> bool {
        !self.refazer.is_empty()
    }

    fn processar_atalhos(&mut self, ctx: &Context) {
        if self.agrupando || self.dialogo.is_some() || ctx.egui_wants_keyboard_input() {
            return;
        }
        let (desfazer, refazer) = ctx.input(|i| {
            let ctrl = i.modifiers.command;
            let shift = i.modifiers.shift;
            let z = i.key_pressed(egui::Key::Z);
            let y = i.key_pressed(egui::Key::Y);
            (ctrl && !shift && z, ctrl && ((shift && z) || y))
        });
        if refazer {
            self.refazer();
        } else if desfazer {
            self.desfazer();
        }
    }

    pub fn finalizar_motivo(&mut self) {
        self.historico.finalizar_motivo();
    }

    pub fn selecionar(&mut self, selecionado: Option<usize>) {
        if self.selecionado != selecionado {
            self.finalizar_motivo();
            self.selecionado = selecionado;
        }
    }

    pub fn atualizar(&mut self, invalidar: bool) {
        self.revisao += 1;
        self.recalcular = true;
        if invalidar {
            self.resultado = None;
        }
    }

    pub fn erro(&mut self, texto: impl Into<String>) {
        self.status = Some((texto.into(), true));
    }

    fn mensagem(&mut self, texto: impl Into<String>) {
        self.status = Some((texto.into(), false));
    }

    fn alterado(&self) -> bool {
        self.novo_sem_salvar || !self.historico.vazio() || self.editando_pressao.is_some()
    }

    pub fn marcador_projeto(&self) -> &str {
        if self.alterado() {
            " •"
        } else {
            ""
        }
    }

    pub fn mudar_modelo(&mut self, i: usize, modelo: String) {
        if self.projeto.canhoes[i].modelo == modelo {
            return;
        }
        self.antes_de_mudar();
        let anterior = std::mem::replace(&mut self.projeto.canhoes[i].modelo, modelo);
        self.alteracao(
            "trocar_modelo",
            json!({
                "canhao": i + 1, "antes": anterior, "depois": self.projeto.canhoes[i].modelo
            }),
        );
        self.atualizar(false);
    }

    fn adicionar(&mut self, pos: Pt) {
        let modelo = self.modelo_novo.clone();
        self.antes_de_mudar();
        self.projeto.canhoes.push(Canhao {
            x: pos[0],
            y: pos[1],
            modelo,
            setor_auto: true,
            ini: 0.0,
            larg: 360.0,
            travado: false,
            motivo: String::new(),
            extra: Default::default(),
        });
        let n = self.projeto.canhoes.len();
        self.selecionado = Some(n - 1);
        self.alteracao(
            "adicionar_canhao",
            json!({"canhao": n, "posicao": pos, "modelo": self.modelo_novo}),
        );
        self.atualizar(true);
    }

    pub fn pedir_remocao(&mut self, i: usize) {
        if self.projeto.canhoes[i].travado {
            self.dialogo = Some(Dialogo::Remover(i));
        } else {
            self.remover(i);
        }
    }

    fn remover(&mut self, i: usize) {
        self.antes_de_mudar();
        let removido = self.projeto.canhoes.remove(i);
        self.selecionado = self.selecionado.and_then(|s| match s.cmp(&i) {
            std::cmp::Ordering::Less => Some(s),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(s - 1),
        });
        self.alteracao(
            "remover_canhao",
            json!({"canhao": i + 1, "posicao": [removido.x, removido.y],
            "modelo": removido.modelo, "travado": removido.travado, "motivo": removido.motivo}),
        );
        self.atualizar(true);
    }

    /// Põe, muda ou tira o reservatório (modo gravidade).
    pub fn definir_reservatorio(&mut self, r: Option<irriga_core::projeto::Reservatorio>) {
        if self.projeto.reservatorio == r {
            return;
        }
        self.antes_de_mudar();
        let antes = self.projeto.reservatorio.clone();
        self.projeto.reservatorio = r.clone();
        self.alteracao("reservatorio", json!({"antes": antes, "depois": r}));
        self.atualizar(false);
    }

    /// Procura no relevo o lugar do reservatório mais barato por m² regado e põe o reservatório lá.
    pub fn procurar_reservatorio(&mut self) {
        let prof = self
            .projeto
            .reservatorio
            .as_ref()
            .map_or(2.0, |r| r.profundidade_m);
        let op = crate::comparar::opcoes_gravidade(
            &self.dados,
            &self.projeto,
            &self.comparacao.parametros,
        );
        match irriga_core::gravidade::melhor_local(&self.dados, prof, &op, 15.0, 250.0) {
            Some((p, r)) => {
                self.definir_reservatorio(Some(irriga_core::projeto::Reservatorio {
                    x: p[0],
                    y: p[1],
                    profundidade_m: prof,
                }));
                self.mensagem(format!(
                    "Reservatório no lugar mais barato: cota {:.0} m, {:.0} m de mangueira nova, compra R$ {:.0}",
                    r.cota_terreno, r.mangueira_extra_m, r.custo_total
                ));
            }
            None => self.erro("Nenhum lugar perto da lavoura com queda suficiente para a fita"),
        }
    }

    pub fn reordenar(&mut self, i: usize, j: usize) {
        self.antes_de_mudar();
        self.projeto.canhoes.swap(i, j);
        self.selecionado = Some(j);
        self.alteracao("reordenar_canhao", json!({"antes": i + 1, "depois": j + 1}));
        self.atualizar(true);
    }

    fn mover(&mut self, alvo: Alvo, pos: Pt) {
        let (acao, detalhes) = match alvo {
            Alvo::Bomba => {
                let antes = self.projeto.bomba;
                if antes == pos {
                    return;
                }
                self.antes_de_mudar();
                self.projeto.bomba = pos;
                ("mover_bomba", json!({"antes": antes, "depois": pos}))
            }
            Alvo::Reservatorio => {
                let Some(r) = self.projeto.reservatorio.as_mut() else {
                    return;
                };
                let antes = [r.x, r.y];
                if antes == pos {
                    return;
                }
                self.antes_de_mudar();
                if let Some(r) = self.projeto.reservatorio.as_mut() {
                    r.x = pos[0];
                    r.y = pos[1];
                }
                ("mover_reservatorio", json!({"antes": antes, "depois": pos}))
            }
            Alvo::Canhao(i) => {
                let antes = [self.projeto.canhoes[i].x, self.projeto.canhoes[i].y];
                if self.projeto.canhoes[i].travado || antes == pos {
                    return;
                }
                self.antes_de_mudar();
                let c = &mut self.projeto.canhoes[i];
                [c.x, c.y] = pos;
                (
                    "mover_canhao",
                    json!({"canhao": i + 1, "antes": antes, "depois": pos}),
                )
            }
        };
        self.alteracao(acao, detalhes);
        self.atualizar(false);
    }

    pub fn mudar_rotacao(&mut self, depois: f64) {
        let antes = self.projeto.rotacao;
        if antes != depois {
            self.antes_de_mudar();
            self.projeto.rotacao = depois;
            self.alteracao("rotacao_motor", json!({"antes": antes, "depois": depois}));
            self.atualizar(false);
        }
    }

    fn fechar_area(&mut self) {
        if let Some(mut v) = self.desenhando_fora.take() {
            if v.len() < 3 {
                self.erro("Uma área precisa de pelo menos 3 pontos.");
                return;
            }
            v.push(v[0]);
            let area = irriga_core::geo::Poligono(v);
            self.antes_de_mudar();
            self.alteracao(
                "area_fora",
                json!({"vertices": area.0.len() - 1, "area_m2": area.area()}),
            );
            self.mensagem(format!("Área fora da irrigação: {:.0} m².", area.area()));
            self.projeto.fora.push(area);
            self.atualizar(true);
        }
    }

    fn remover_fora(&mut self, k: usize) {
        self.antes_de_mudar();
        let f = self.projeto.fora.remove(k);
        self.alteracao("remover_area_fora", json!({"area_m2": f.area()}));
        self.mensagem("Área fora removida · volta a ser irrigada.");
        self.atualizar(true);
    }

    pub fn mudar_direcao(&mut self, depois: f64) {
        let antes = self.projeto.direcao_plantio;
        if antes != Some(depois) {
            self.antes_de_mudar();
            self.projeto.direcao_plantio = Some(depois);
            self.alteracao("direcao_plantio", json!({"antes": antes, "depois": depois}));
            self.atualizar(false);
        }
    }

    pub fn mudar_letra(&mut self, ctx: &Context, delta: f32) {
        self.letra = (self.letra + delta).clamp(0.8, 1.6);
        ctx.set_zoom_factor(self.letra);
    }

    pub fn pressao_exibida(&self) -> f64 {
        self.editando_pressao.unwrap_or(self.projeto.p_alvo)
    }

    pub fn editar_pressao(&mut self, valor: f64, pendente: bool) {
        self.editando_pressao = Some(valor);
        if !pendente {
            self.confirmar_pressao();
        }
    }

    fn confirmar_pressao(&mut self) {
        if let Some(depois) = self.editando_pressao.take() {
            let antes = self.projeto.p_alvo;
            if antes != depois {
                self.antes_de_mudar();
                self.projeto.p_alvo = depois;
                self.alteracao("pressao_alvo", json!({"antes": antes, "depois": depois}));
                self.atualizar(false);
            }
        }
    }

    pub fn pedir_novo(&mut self) {
        self.dialogo = Some(Dialogo::Novo(String::new()));
    }

    pub fn pedir_abrir(&mut self) {
        if let Some(caminho) = self.seletor_arquivo().pick_file() {
            if self.alterado() {
                self.dialogo = Some(Dialogo::Abrir(caminho));
            } else {
                self.abrir(caminho);
            }
        }
    }

    fn abrir(&mut self, caminho: PathBuf) {
        match projeto::abrir(&caminho, &self.dados.cfg) {
            Ok(projeto) => {
                self.carregar(projeto, Some(caminho), false);
                self.mensagem("Projeto aberto.");
            }
            Err(erro) => self.erro(erro),
        }
    }

    fn carregar(&mut self, projeto: Projeto, caminho: Option<PathBuf>, novo: bool) {
        self.modelo_novo = projeto
            .catalogo
            .first()
            .expect("catálogo validado")
            .nome
            .clone();
        self.projeto = projeto;
        if let Some(pasta) = caminho.as_ref().and_then(|p| p.parent()) {
            self.pasta_projetos = pasta.to_owned();
        }
        self.caminho = caminho;
        self.historico = Historico::default();
        self.desfazer.clear();
        self.refazer.clear();
        self.agrupando = false;
        self.grupo_usado = false;
        self.selecionado = None;
        self.adicionar = novo;
        self.novo_sem_salvar = novo;
        self.editando_pressao = None;
        self.catalogo = Catalogo::default();
        self.catalogo_aberto = false;
        self.mapa.reenquadrar();
        self.atualizar(true);
    }

    fn seletor_arquivo(&self) -> rfd::FileDialog {
        rfd::FileDialog::new()
            .add_filter("Projeto de irrigação", &["json"])
            .set_directory(&self.pasta_projetos)
    }

    pub fn salvar(&mut self, como: bool) {
        self.confirmar_pressao();
        let como = como || self.projeto.protegido || self.caminho.is_none();
        let destino = if como {
            if self.projeto.protegido {
                self.mensagem("Projeto protegido · escolha outro nome para salvar uma cópia.");
            }
            let nome = self
                .projeto
                .nome
                .trim()
                .replace(' ', "_")
                .replace(['/', '\\'], "-");
            self.seletor_arquivo()
                .set_file_name(format!("{nome}.json"))
                .save_file()
                .map(|mut p| {
                    if p.extension().is_none() {
                        p.set_extension("json");
                    }
                    p
                })
        } else {
            self.caminho.clone()
        };
        let Some(destino) = destino else {
            return;
        };

        let resultado = self.resultado.as_ref().filter(|_| {
            self.revisao_resultado == Some(self.revisao) && matches!(self.origem, Origem::Real)
        });
        match projeto::gravar(
            &self.projeto,
            &self.historico,
            self.caminho.as_deref(),
            &destino,
            como,
            resultado,
        ) {
            Ok(projeto) => {
                self.projeto = projeto;
                if let Some(pasta) = destino.parent() {
                    self.pasta_projetos = pasta.to_owned();
                }
                self.caminho = Some(destino.clone());
                self.historico = Historico::default();
                self.novo_sem_salvar = false;
                self.mensagem(format!("Salvo em {}", destino.display()));
            }
            Err(erro) => self.erro(erro),
        }
    }

    fn mostrar_dialogo(&mut self, ctx: &Context) {
        let Some(mut dialogo) = self.dialogo.take() else {
            return;
        };
        let resposta = Modal::new(egui::Id::unique("confirmacao")).show(ctx, |ui| {
            ui.set_max_width(380.0);
            let (titulo, confirmar) = match &mut dialogo {
                Dialogo::Novo(nome) => {
                    ui.heading("Novo projeto do zero");
                    ui.label("Nome do projeto");
                    ui.text_edit_singleline(nome);
                    if self.alterado() {
                        ui.label(tema::suave(
                            "As alterações do projeto aberto serão descartadas.",
                        ));
                    }
                    ("Criar projeto", !nome.trim().is_empty())
                }
                Dialogo::Abrir(caminho) => {
                    ui.heading("Abrir outro projeto");
                    ui.label(format!(
                        "Abrir {} e descartar as alterações atuais?",
                        caminho.file_name().unwrap_or_default().to_string_lossy()
                    ));
                    ("Abrir projeto", true)
                }
                Dialogo::Remover(i) => {
                    ui.heading("Remover canhão travado");
                    ui.label(format!("Remover o canhão nº {} da ordem de rega?", *i + 1));
                    ("Remover", true)
                }
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                (
                    ui.button("Cancelar").clicked(),
                    ui.add_enabled(confirmar, egui::Button::new(titulo))
                        .clicked(),
                )
            })
            .inner
        });
        let (cancelar, confirmar) = resposta.inner;
        if confirmar {
            match dialogo {
                Dialogo::Novo(nome) => {
                    let novo = Projeto {
                        nome: nome.trim().into(),
                        protegido: false,
                        bomba: self.projeto.bomba,
                        p_alvo: self.pressao_exibida(),
                        fixo_por_posicao: false,
                        catalogo: self.projeto.catalogo.clone(),
                        canhoes: Vec::new(),
                        rotacao: self.projeto.rotacao,
                        fora: Vec::new(),
                        direcao_plantio: self.projeto.direcao_plantio,
                        reservatorio: self.projeto.reservatorio.clone(),
                        extra: Default::default(),
                    };
                    self.carregar(novo, None, true);
                    self.mensagem("Projeto criado. Clique no mapa para posicionar um canhão.");
                }
                Dialogo::Abrir(caminho) => self.abrir(caminho),
                Dialogo::Remover(i) => self.remover(i),
            }
        } else if !cancelar && !resposta.should_close() {
            self.dialogo = Some(dialogo);
        }
    }

    fn receber(&mut self, ctx: &Context, simulacao: Simulacao) {
        if simulacao.revisao == self.revisao {
            self.origem = simulacao.origem;
            self.revisao_resultado = Some(simulacao.revisao);
            self.resultado = Some(simulacao.resultado);
            self.mapa.atualizar_lamina(ctx, simulacao.imagem);
        }
    }

    fn processar(&mut self, ctx: &Context) {
        let pronto = self
            .trabalhador
            .as_ref()
            .and_then(|t| t.respostas.try_iter().last());
        if let Some(pronto) = pronto {
            self.receber(ctx, pronto);
        }
    }

    pub fn desenhar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.processar_atalhos(&ctx);
        if self.aviso_alpha {
            let faixa = Frame::new()
                .fill(tema::CARTAO)
                .inner_margin(Margin::symmetric(16, 5));
            Panel::top("aviso_alpha")
                .resizable(false)
                .frame(faixa)
                .show(ui, |ui| self.faixa_alpha(ui));
        }
        let topo = Frame::new()
            .fill(tema::FUNDO)
            .inner_margin(Margin::symmetric(16, 9));
        Panel::top("cabecalho")
            .resizable(false)
            .frame(topo)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Simulador de irrigação").size(21.0).strong());
                    ui.separator();
                    for (aba, nome, dica) in [
                        (
                            Aba::Canhao,
                            "  Canhão  ",
                            "Projeto com canhão: posições, canos e lâmina",
                        ),
                        (
                            Aba::Gotejo,
                            "  Gotejo  ",
                            "Fita gotejadora em setores: traçado, setores e lista de compra",
                        ),
                        (
                            Aba::Comparar,
                            "  Comparar  ",
                            "Custo por safra de cada sistema, lado a lado",
                        ),
                    ] {
                        let r = ui
                            .selectable_label(
                                self.aba == aba,
                                RichText::new(nome).size(15.0).strong(),
                            )
                            .on_hover_text(dica);
                        if r.clicked() {
                            self.aba = aba;
                        }
                    }
                    ui.separator();
                    let d = &self.dados.demanda;
                    ui.label(tema::suave(format!(
                        "Rega a cada {:.0} dias  ·  {:.0} mm por rega",
                        d.turno_rega_dias, d.lamina_bruta_mm
                    )));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("A+")
                            .on_hover_text("Letra maior (Ctrl +)")
                            .clicked()
                        {
                            self.mudar_letra(&ctx, 0.1);
                        }
                        if ui
                            .button("A−")
                            .on_hover_text("Letra menor (Ctrl −)")
                            .clicked()
                        {
                            self.mudar_letra(&ctx, -0.1);
                        }
                        ui.label(tema::suave("Letra"));
                        ui.separator();
                        let refazer = ui
                            .add_enabled(self.pode_refazer(), egui::Button::new("Refazer"))
                            .on_hover_text("Refazer (Ctrl+Shift+Z)")
                            .on_disabled_hover_text("Refazer (Ctrl+Shift+Z)");
                        if refazer.clicked() {
                            self.refazer();
                        }
                        let desfazer = ui
                            .add_enabled(self.pode_desfazer(), egui::Button::new("Desfazer"))
                            .on_hover_text("Desfazer (Ctrl+Z)")
                            .on_disabled_hover_text("Desfazer (Ctrl+Z)");
                        if desfazer.clicked() {
                            self.desfazer();
                        }
                    });
                });
            });
        let rodape = Frame::new()
            .fill(tema::FUNDO)
            .inner_margin(Margin::symmetric(15, 4));
        Panel::bottom("status")
            .resizable(false)
            .frame(rodape)
            .show(ui, |ui| self.barra_status(ui));

        Panel::left("projeto")
            .default_size(304.0)
            .size_range(276.0..=360.0)
            .frame(tema::painel())
            .show(ui, |ui| crate::painel_esq::mostrar(ui, self));
        if self.aba != Aba::Comparar {
            Panel::right("ajustes")
                .default_size(353.0)
                .size_range(320.0..=410.0)
                .frame(tema::painel())
                .show(ui, |ui| crate::painel_dir::mostrar(ui, self));
        }
        CentralPanel::default()
            .frame(Frame::new().fill(tema::FUNDO).inner_margin(Margin::same(9)))
            .show(ui, |ui| {
                if self.aba == Aba::Comparar {
                    self.comparacao.conteudo(ui);
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Mapa da lavoura").size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("Enquadrar")
                            .on_hover_text("Voltar à vista da lavoura (tecla 0)")
                            .clicked()
                        {
                            self.mapa.reenquadrar();
                        }
                        if ui.button(RichText::new(" − ").strong()).on_hover_text("Afastar (tecla −  ou roda do mouse)").clicked() {
                            self.mapa.zoom_por(1.0 / 1.4);
                        }
                        if ui.button(RichText::new(" + ").strong()).on_hover_text("Aproximar (tecla +  ou roda do mouse)").clicked() {
                            self.mapa.zoom_por(1.4);
                        }
                        ui.label(tema::suave("Zoom"));
                        if self.desenhando_fora.is_some() {
                            ui.label(RichText::new("Desenhando área fora: clique os cantos · Enter/duplo clique fecha · Esc cancela").color(tema::AMARELO));
                        }
                        if self.adicionar {
                            ui.label(tema::suave("Adicionar ao clicar"));
                        }
                    });
                });
                let vista = Vista {
                    dados: &self.dados,
                    projeto: &self.projeto,
                    resultado: self.resultado.as_ref(),
                    selecionado: self.selecionado,
                    satelite: self.satelite,
                    alcance: self.alcance,
                    adicionar: self.adicionar,
                    desenhando: self.desenhando_fora.as_deref(),
                    gotejo: if self.aba == Aba::Gotejo {
                        self.comparacao.saida.as_ref().and_then(|s| s.gotejo_exibido())
                    } else {
                        None
                    },
                    gravidade: if self.aba == Aba::Gotejo {
                        self.comparacao.saida.as_ref().and_then(|s| s.gravidade.as_ref())
                    } else {
                        None
                    },
                };
                let acao = self.mapa.mostrar(ui, &vista);
                if self.mapa.consumir_inicio_arraste() {
                    self.iniciar_grupo();
                }
                if let Some(acao) = acao {
                    match acao {
                        AcaoMapa::Selecionar(i) => self.selecionar(i),
                        AcaoMapa::Adicionar(p) => self.adicionar(p),
                        AcaoMapa::Remover(i) => self.pedir_remocao(i),
                        AcaoMapa::Mover(alvo, p) => self.mover(alvo, p),
                        AcaoMapa::Vertice(p) => {
                            if let Some(v) = &mut self.desenhando_fora {
                                v.push(p);
                            }
                        }
                        AcaoMapa::FecharArea => self.fechar_area(),
                        AcaoMapa::CancelarArea => {
                            self.desenhando_fora = None;
                            self.mensagem("Desenho cancelado.");
                        }
                        AcaoMapa::RemoverFora(k) => self.remover_fora(k),
                        AcaoMapa::Travado(i) => {
                            self.selecionado = Some(i);
                            self.mensagem(format!(
                                "Canhão nº {} travado · destrave no editor para mover.",
                                i + 1
                            ));
                        }
                    }
                }
                if self.mapa.consumir_fim_arraste() {
                    self.terminar_grupo();
                }
            });

        if self.catalogo_aberto {
            crate::catalogo::mostrar(&ctx, self);
        }
        let ativo = self.aba != Aba::Canhao;
        self.comparacao
            .atualizar(&ctx, &self.dados, &self.projeto, self.revisao, ativo);
        self.mostrar_dialogo(&ctx);
        if self.recalcular {
            self.recalcular = false;
            if let Some(t) = &self.trabalhador {
                t.solicitar(&self.projeto, self.vento, self.revisao);
            }
        }
    }

    fn faixa_alpha(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Versão alpha de testes")
                    .color(tema::AMARELO)
                    .size(12.0)
                    .strong(),
            );
            ui.label(
                RichText::new(
                    "Ainda em construção, com resultados aproximados. Gostou da ideia? Sinta-se livre para",
                )
                .size(12.0),
            );
            ui.hyperlink_to(
                RichText::new("colaborar no projeto").size(12.0),
                "https://github.com/matheus-fsc/irriga",
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Fechar aviso").clicked() {
                    self.aviso_alpha = false;
                }
            });
        });
    }

    fn barra_status(&self, ui: &mut Ui) {
        let (motor, cor) = match self.origem {
            Origem::Real => ("Motor real", tema::VERDE),
            Origem::Falso => ("Simulação de demonstração · motor falso", tema::AMARELO),
            Origem::Fallback => (
                "Motor real indisponível · usando demonstração",
                tema::AMARELO,
            ),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(motor).color(cor).size(11.5));
            if self.revisao_resultado != Some(self.revisao) {
                ui.separator();
                ui.label(tema::suave("Calculando…"));
            }
            if let Some((msg, erro)) = &self.status {
                ui.separator();
                let cor = if *erro { tema::VERMELHO } else { tema::SUAVE };
                ui.add(egui::Label::new(RichText::new(msg).color(cor).size(11.5)).truncate())
                    .on_hover_text(msg);
            } else if self.satelite {
                if let Some(aviso) = &self.mapa.aviso_satelite {
                    ui.separator();
                    ui.add(egui::Label::new(tema::suave(aviso)).truncate())
                        .on_hover_text(aviso);
                }
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Aba {
    Canhao,
    Gotejo,
    Comparar,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.processar(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.desenhar(ui);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn projeto(nome: &str) -> Projeto {
        Projeto {
            nome: nome.into(),
            protegido: false,
            bomba: [0.0, 0.0],
            p_alvo: 25.0,
            fixo_por_posicao: false,
            catalogo: Vec::new(),
            canhoes: Vec::new(),
            rotacao: 1.0,
            fora: Vec::new(),
            direcao_plantio: None,
            reservatorio: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn pilha_de_desfazer_limita_a_100() {
        let mut pilha = Vec::new();
        for i in 0..150 {
            empilhar_estado(&mut pilha, projeto(&format!("p{i}")));
        }
        assert_eq!(pilha.len(), 100);
        assert_eq!(pilha.first().unwrap().nome, "p50");
        assert_eq!(pilha.last().unwrap().nome, "p149");
    }
}
