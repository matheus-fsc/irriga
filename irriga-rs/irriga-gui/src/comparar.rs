//! Janela "Comparar sistemas": canhão (projeto), canhão só 50 mm, canhão desacelerado e gotejo setorizado,
//! com as premissas editáveis pelo produtor. Mesma montagem do comando `irriga comparar`.
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use egui::{Context, DragValue, Grid, RichText, ScrollArea};
use irriga_core::aspersao::{self, Arranjo, OpcoesAspersao};
use irriga_core::custos::{self, CustoOpcao, Premissas};
use irriga_core::gotejo::{self, OpcoesGotejo, ResultadoGotejo};
use irriga_core::gravidade::{self, ResultadoGravidade};
use irriga_core::{simular, Dados, Materiais, Projeto};
use std::sync::Arc;

use crate::tema;

/// Resultado de uma comparação.
pub struct Saida {
    pub custos: Vec<CustoOpcao>,
    /// lista de compra de cada opção (mesmo nome de `custos`)
    pub listas: Vec<(String, Materiais)>,
    pub indisponivel: Option<String>,
    pub gotejo: Option<ResultadoGotejo>,
    /// gotejo por gravidade (só quando o projeto tem reservatório)
    pub gravidade: Option<ResultadoGravidade>,
}

impl Saida {
    /// Gotejo mostrado na aba Gotejo: o por gravidade quando há reservatório, senão o com bomba.
    pub fn gotejo_exibido(&self) -> Option<&ResultadoGotejo> {
        self.gravidade
            .as_ref()
            .map(|r| &r.gotejo)
            .or(self.gotejo.as_ref())
    }
}

/// Parâmetros que o produtor ajusta na janela.
#[derive(Clone, PartialEq)]
pub struct Parametros {
    pub premissas: Premissas,
    /// rotação da opção "canhão desacelerado"
    pub rotacao_lenta: f64,
    /// vida da fita (safras); None = a do catálogo
    pub vida_fita: f64,
    /// procurar a melhor posição da bomba para o gotejo
    pub otimizar_bomba: bool,
    /// 1 = uma fita por fileira de milho; 2 = uma fita a cada 2 fileiras
    pub fileiras_por_fita: u32,
}

impl Parametros {
    pub fn do_config(d: &Dados) -> Self {
        Parametros {
            premissas: d.cfg.custos.clone().unwrap_or_default(),
            rotacao_lenta: 0.7,
            vida_fita: d.cfg.catalogo_gotejo.first().map_or(2.0, |e| e.vida_safras),
            otimizar_bomba: true,
            fileiras_por_fita: 2,
        }
    }
}

/// Monta e avalia as opções (lógica pura, roda em segundo plano).
pub fn montar(d: &Dados, projeto: &Projeto, par: &Parametros) -> Saida {
    let pr = &par.premissas;
    let mut p = projeto.clone();
    p.rotacao = 1.0;
    let r = simular(d, &p, false);
    let area_fora = (d.grade.n_dentro() as f64 - r.area_irrigada_m2).max(0.0);
    let mut opcoes = vec![custos::opcao_canhao(d, &p, &r, pr, "Canhão (projeto)")];
    let mut listas = vec![("Canhão (projeto)".to_string(), r.materiais.clone())];
    let mut p50 = p.clone();
    p50.p_alvo = 0.0;
    let r50 = simular(d, &p50, false);
    opcoes.push(custos::opcao_canhao(d, &p50, &r50, pr, "Canhão só 50 mm"));
    listas.push(("Canhão só 50 mm".to_string(), r50.materiais.clone()));
    p50.rotacao = par.rotacao_lenta;
    let rl = simular(d, &p50, false);
    let nome_lento = format!("Canhão desacelerado ({:.0} %)", par.rotacao_lenta * 100.0);
    opcoes.push(custos::opcao_canhao(d, &p50, &rl, pr, &nome_lento));
    listas.push((nome_lento, rl.materiais.clone()));
    let gotejo = if d.cfg.catalogo_gotejo.is_empty() {
        Err("o catálogo de emissores de gotejo está vazio".to_string())
    } else {
        let mut op = OpcoesGotejo::padrao(d);
        op.cenario.clone_from(&pr.cenario);
        op.ciclo_dias = pr.ciclo_dias_silagem;
        op.fora.clone_from(&projeto.fora);
        op.azimute_graus = gotejo::azimute_do_plantio(d, projeto);
        op.otimizar_bomba = par.otimizar_bomba;
        op.espacamento_linhas_m =
            d.cfg.espacamento_fileiras_m() * f64::from(par.fileiras_por_fita.max(1));
        op.emissor.vida_safras = par.vida_fita;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gotejo::projetar(d, projeto.bomba, &op)
        }))
        .unwrap_or_else(|_| Err("o cálculo do gotejo falhou".into()))
    };
    // gotejo por gravidade a partir do reservatório do projeto (mangueira da captação alta)
    let mut erro_gravidade = None;
    let grav = if projeto.reservatorio.is_some() && !d.cfg.catalogo_gotejo.is_empty() {
        let op = opcoes_gravidade(d, projeto, par);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            gravidade::projetar(d, projeto, &op)
        }))
        .unwrap_or_else(|_| Err("o cálculo falhou".into()));
        match r {
            Ok(r) => Some(r),
            Err(e) => {
                erro_gravidade = Some(format!("Gravidade: {e}"));
                None
            }
        }
    } else {
        None
    };
    let (mut indisponivel, gotejo) = match gotejo {
        Ok(g) => {
            let mut o = custos::opcao_gotejo(d, &g, pr, "Gotejo setorizado");
            o.area_nao_irrigada_m2 = area_fora;
            opcoes.push(o);
            listas.push(("Gotejo setorizado".to_string(), g.materiais.clone()));
            (None, Some(g))
        }
        Err(e) => (Some(format!("Gotejo: {e}")), None),
    };
    // aspersores pequenos: misto (canhão do projeto + bordas), linha móvel e malha fixa
    for arranjo in Arranjo::TODOS {
        let mut op = OpcoesAspersao::padrao(d, arranjo);
        op.premissas = pr.clone();
        op.fora.clone_from(&projeto.fora);
        op.azimute_graus = gotejo::azimute_do_plantio(d, projeto);
        op.otimizar_bomba = par.otimizar_bomba;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            aspersao::projetar(d, &p, &op)
        }))
        .unwrap_or_else(|_| Err("o cálculo falhou".into()));
        match r {
            Ok(r) => {
                listas.push((r.nome.clone(), r.materiais.clone()));
                opcoes.push(r.opcao);
            }
            Err(e) => {
                let msg = format!("{}: {e}", arranjo.nome());
                indisponivel = Some(match indisponivel {
                    Some(m) => format!("{m} · {msg}"),
                    None => msg,
                });
            }
        }
    }
    if let Some(r) = &grav {
        let nome = "Gotejo por gravidade (reservatório)";
        let mut o = custos::opcao_gotejo(d, &r.gotejo, pr, nome);
        let com_fita: f64 = r.gotejo.setores.iter().map(|s| s.area_m2).sum();
        o.area_nao_irrigada_m2 = (d.grade.n_dentro() as f64 - com_fita * r.cobertura).max(0.0);
        opcoes.push(o);
        listas.push((nome.to_string(), r.gotejo.materiais.clone()));
    }
    if let Some(e) = erro_gravidade {
        indisponivel = Some(match indisponivel {
            Some(m) => format!("{m} · {e}"),
            None => e,
        });
    }
    Saida {
        custos: custos::comparar(&opcoes, pr),
        listas,
        indisponivel,
        gotejo,
        gravidade: grav,
    }
}

/// Opções do gotejo por gravidade (mesmas escolhas da janela: cenário, fita, direção, áreas fora).
pub fn opcoes_gravidade(d: &Dados, projeto: &Projeto, par: &Parametros) -> OpcoesGotejo {
    let pr = &par.premissas;
    let mut op = OpcoesGotejo::padrao(d);
    op.cenario.clone_from(&pr.cenario);
    op.ciclo_dias = pr.ciclo_dias_silagem;
    op.fora.clone_from(&projeto.fora);
    op.azimute_graus = gotejo::azimute_do_plantio(d, projeto);
    op.espacamento_linhas_m =
        d.cfg.espacamento_fileiras_m() * f64::from(par.fileiras_por_fita.max(1));
    op.emissor.vida_safras = par.vida_fita;
    op
}

/// Estado da comparação (janela + cálculo em segundo plano com espera de 300 ms).
pub struct Comparacao {
    pub parametros: Parametros,
    pub saida: Option<Saida>,
    /// (revisão do projeto, parâmetros) da última saída e do pedido em andamento
    feito: Option<(u64, Parametros)>,
    pendente: Option<(u64, Parametros, Instant)>,
    rx: Option<Receiver<(u64, Parametros, Saida)>>,
}

impl Comparacao {
    pub fn nova(d: &Dados) -> Self {
        Comparacao {
            parametros: Parametros::do_config(d),
            saida: None,
            feito: None,
            pendente: None,
            rx: None,
        }
    }

    /// Calcula já (sem thread) – usado no modo captura.
    pub fn calcular_agora(&mut self, d: &Dados, projeto: &Projeto, revisao: u64) {
        self.saida = Some(montar(d, projeto, &self.parametros));
        self.feito = Some((revisao, self.parametros.clone()));
    }

    pub fn calculando(&self) -> bool {
        self.rx.is_some() || self.pendente.is_some()
    }

    /// Chamar a cada quadro: agenda/recebe o cálculo quando projeto ou parâmetros mudam.
    pub fn atualizar(
        &mut self,
        ctx: &Context,
        dados: &Arc<Dados>,
        projeto: &Projeto,
        revisao: u64,
        ativo: bool,
    ) {
        if let Some(rx) = &self.rx {
            if let Ok((rev, par, saida)) = rx.try_recv() {
                self.saida = Some(saida);
                self.feito = Some((rev, par));
                self.rx = None;
            }
        }
        if !ativo {
            return;
        }
        let alvo = (revisao, self.parametros.clone());
        if self.feito.as_ref() == Some(&alvo) {
            self.pendente = None;
            return;
        }
        match &self.pendente {
            Some((r, p, _)) if *r == alvo.0 && *p == alvo.1 => {}
            _ => self.pendente = Some((alvo.0, alvo.1.clone(), Instant::now())),
        }
        let (rev, par, desde) = self.pendente.clone().expect("pendente");
        let espera = Duration::from_millis(300);
        if self.rx.is_none() && desde.elapsed() >= espera {
            let (tx, rx) = channel();
            let (d, p, c) = (Arc::clone(dados), projeto.clone(), ctx.clone());
            std::thread::spawn(move || {
                let saida = montar(&d, &p, &par);
                let _ = tx.send((rev, par, saida));
                c.request_repaint();
            });
            self.rx = Some(rx);
            self.pendente = None;
        } else {
            ctx.request_repaint_after(espera);
        }
    }

    /// Conteúdo da aba Comparar.
    pub fn conteudo(&mut self, ui: &mut egui::Ui) {
        let calculando = self.saida.is_none() || self.calculando();
        ScrollArea::vertical().id_salt("aba_comparar").show(ui, |ui| {
                ui.label(RichText::new("Comparar sistemas").size(18.0).strong());
                let par = &mut self.parametros;
                let pr = &mut par.premissas;
                ui.label(tema::suave(
                    "Custo por safra = compra diluída nas safras + gasolina + trabalho + reposição + produção perdida. \
                     Ajuste os valores da sua realidade.",
                ));
                ui.add_space(4.0);
                Grid::new("premissas").num_columns(4).spacing([14.0, 6.0]).show(ui, |ui| {
                    ui.label("Gasolina (R$/L)");
                    ui.add(DragValue::new(&mut pr.preco_gasolina_l).speed(0.05).range(0.0..=20.0).fixed_decimals(2));
                    ui.label("Hora de trabalho (R$/h)");
                    ui.add(DragValue::new(&mut pr.valor_hora_trabalho).speed(0.5).range(0.0..=200.0).fixed_decimals(2));
                    ui.end_row();
                    ui.label("Horas para mudar o canhão");
                    ui.add(DragValue::new(&mut pr.horas_por_troca_canhao).speed(0.05).range(0.0..=5.0).fixed_decimals(2));
                    ui.label("Vida da fita (safras)");
                    ui.add(DragValue::new(&mut par.vida_fita).speed(0.1).range(0.5..=10.0).fixed_decimals(1));
                    ui.end_row();
                    ui.label("Valor da produção (R$/m² por safra)");
                    ui.add(DragValue::new(&mut pr.valor_producao_r_m2).speed(0.02).range(0.0..=10.0).fixed_decimals(2))
                        .on_hover_text("Ex.: 45 t/ha de silagem × R$ 0,30/kg ≈ R$ 1,35/m². 0 = não conta a produção perdida.");
                    ui.label("Rotação do canhão desacelerado");
                    ui.add(DragValue::new(&mut par.rotacao_lenta).speed(0.01).range(0.4..=1.0).fixed_decimals(2));
                    ui.end_row();
                    ui.label("Cenário de clima");
                    egui::ComboBox::from_id_salt("cenario").selected_text(&pr.cenario).show_ui(ui, |ui| {
                        ui.selectable_value(&mut pr.cenario, "pessimista".to_string(), "pessimista (seca)");
                        ui.selectable_value(&mut pr.cenario, "otimista".to_string(), "otimista");
                    });
                    ui.label("Ciclo (dias) · safras no horizonte");
                    ui.horizontal(|ui| {
                        ui.add(DragValue::new(&mut pr.ciclo_dias_silagem).range(30..=200));
                        ui.add(DragValue::new(&mut pr.safras_horizonte).range(1..=20));
                    });
                    ui.end_row();
                });
                ui.separator();
                if calculando {
                    ui.label(tema::suave("Calculando…"));
                }
                if let Some(s) = &self.saida {
                    tabela(ui, s);
                }
            });
    }
}

/// Mesmo texto do `irriga gotejo`: direção das linhas, cabeceira, metros de cano.
pub fn tracado(g: &ResultadoGotejo) -> String {
    let linhas = format!("linhas a {:.0}°", g.azimute_graus);
    match &g.cabeceira {
        Some(_) => format!(
            "{linhas}, cabeceira {} a {:.0} % {} (fita para os dois lados), {:.0} m de cano 50 mm, {} tês e {} dobras",
            if g.cabeceira_reta { "reta" } else { "acompanhando a lavoura" },
            100.0 * g.cabeceira_frac,
            if g.cabeceira_reta { "do comprimento" } else { "de cada linha" },
            g.materiais.cano_50_m,
            g.tes,
            g.dobras
        ),
        None => format!("{linhas}, cada linha alimentada pela ponta, {:.0} m de cano 50 mm", g.materiais.cano_50_m),
    }
}

fn reais(v: f64) -> String {
    let inteiro = v.round() as i64;
    let s = inteiro.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    format!("R$ {}{}", if inteiro < 0 { "-" } else { "" }, out)
}

fn tabela(ui: &mut egui::Ui, s: &Saida) {
    Grid::new("tabela_comparar")
        .striped(true)
        .num_columns(7)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for t in [
                "Sistema",
                "Compra",
                "Gasolina/safra",
                "Trabalho/safra",
                "Reposição/safra",
                "Produção perdida",
                "Custo por safra",
            ] {
                ui.label(RichText::new(t).strong());
            }
            ui.end_row();
            for (i, c) in s.custos.iter().enumerate() {
                let cor = if i == 0 { tema::VERDE } else { tema::TEXTO };
                ui.label(RichText::new(&c.nome).color(cor).strong());
                ui.label(reais(c.compra));
                ui.label(reais(c.combustivel_r_safra));
                ui.label(format!("{:.0} h", c.trabalho_h_safra));
                ui.label(reais(
                    c.operacional_safra
                        - c.combustivel_r_safra
                        - c.trabalho_r_safra
                        - c.perda_producao_r_safra,
                ));
                ui.label(reais(c.perda_producao_r_safra));
                ui.label(
                    RichText::new(reais(c.por_safra))
                        .color(cor)
                        .strong()
                        .size(15.0),
                );
                ui.end_row();
            }
        });
    if let Some(m) = &s.indisponivel {
        ui.label(RichText::new(format!("Gotejo indisponível: {m}")).color(tema::AMARELO));
    }
    ui.add_space(6.0);
    ScrollArea::vertical().id_salt("obs_comparar").max_height(260.0).show(ui, |ui| {
        for c in &s.custos {
            for o in &c.obs {
                ui.label(tema::suave(format!("{} · {o}", c.nome)));
            }
        }
        if let Some(g) = &s.gotejo {
            ui.label(tema::suave(format!(
                "Gotejo: {} linhas de fita, {:.0} m de fita, {} setores, bomba {:.1} h/dia no pico, {:.0} L de gasolina na safra.",
                g.n_linhas_fita, g.comprimento_total_m, g.setores.len(), g.horas_dia_pico, g.combustivel_l_safra
            )));
            ui.label(tema::suave(format!("Gotejo · traçado mais barato: {}", tracado(g))));
        }
    });
    ui.add_space(8.0);
    ui.label(
        RichText::new("Lista de compra de cada opção")
            .size(15.0)
            .strong(),
    );
    ui.label(tema::suave(
        "Na ordem da tabela (mais barata primeiro). Clique para abrir. Itens em cinza são opcionais.",
    ));
    for (i, c) in s.custos.iter().enumerate() {
        let Some((_, m)) = s.listas.iter().find(|(n, _)| *n == c.nome) else {
            continue;
        };
        egui::CollapsingHeader::new(
            RichText::new(format!("{} · compra {}", c.nome, reais(c.compra))).strong(),
        )
        .id_salt(("lista_compra", &c.nome))
        .default_open(i == 0)
        .show(ui, |ui| crate::painel_dir::compras(ui, m));
    }
}

#[cfg(test)]
mod testes {
    use super::reais;

    #[test]
    fn formata_reais() {
        assert_eq!(reais(4988.0), "R$ 4.988");
        assert_eq!(reais(23553.4), "R$ 23.553");
        assert_eq!(reais(0.4), "R$ 0");
        assert_eq!(reais(1234567.0), "R$ 1.234.567");
    }
}
