//! Aspersores pequenos (5022/5035/NY-30 de círculo cheio, 427B setorial nas bordas) em TURNOS: um grupo
//! de aspersores funciona junto, do tamanho que a bomba aguenta, em vez de uma posição por vez como o canhão.
//!
//! Três arranjos, para o produtor comparar (aba Comparar / `irriga comparar`):
//! * **Malha fixa**: aspersores e canos ficam na lavoura a safra toda; só se vira registro a cada turno.
//! * **Linha móvel**: compra só UM turno de aspersores e cano de linha; muda a linha de lugar a cada turno
//!   (hidrante na linha principal em cada posição).
//! * **Misto**: o canhão do projeto continua no miolo; aspersores fixos só onde o canhão deixa pouca água
//!   (bordas e cantos), com os setoriais virados para dentro.
//!
//! Espaçamento S = fração × diâmetro molhado (config `layout.espacamento_frac_diametro`, ENUNCIADO 55–65 %),
//! linhas de aspersores ao longo do plantio (mesmo traçado das linhas do gotejo). Tamanho do turno: o maior
//! grupo cuja altura manométrica exige rotação ≤ `rotacao_max` (`hidraulica::rotacao_para`, curva ESTIMATIVA).
//! Os aspersores trabalham na pressão nominal do catálogo (o acelerador é ajustado para isso).
//! Perda nas linhas: Hazen-Williams × fator de Christiansen; linha principal 50 ou 75 mm (o mais barato).
use serde::Serialize;

use crate::config::Config;
use crate::custos::{self, CustoOpcao, Opcao, Premissas};
use crate::emissor::ModeloEmissor;
use crate::geo::{round_py, Grade, Poligono, Pt};
use crate::gotejo::{arvore_minima, candidatos_bomba, fator_christiansen, remover_areas_fora};
use crate::hidraulica::{
    consumo_l_h, hazen_williams_j, perdas_succao, potencia_eixo_kw, rotacao_para,
};
use crate::lamina::{self, Mapa, Metricas};
use crate::materiais::{Item, Materiais};
use crate::{Dados, Projeto};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Arranjo {
    MalhaFixa,
    LinhaMovel,
    Misto,
}

impl Arranjo {
    pub const TODOS: [Arranjo; 3] = [Arranjo::Misto, Arranjo::LinhaMovel, Arranjo::MalhaFixa];

    pub fn nome(self) -> &'static str {
        match self {
            Arranjo::MalhaFixa => "Aspersores pequenos (malha fixa)",
            Arranjo::LinhaMovel => "Aspersores pequenos (linha móvel)",
            Arranjo::Misto => "Canhão + aspersores nas bordas",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OpcoesAspersao {
    pub arranjo: Arranjo,
    /// modelos de círculo cheio candidatos (o otimizador escolhe um)
    pub modelos: Vec<ModeloEmissor>,
    /// modelo setorial para as bordas (None = círculo cheio também na borda)
    pub modelo_borda: Option<ModeloEmissor>,
    /// frações do diâmetro molhado testadas para o espaçamento
    pub fracs_diametro: Vec<f64>,
    /// direção das linhas de aspersores (graus, 0 = leste); None = testa de 15 em 15°
    pub azimute_graus: Option<f64>,
    pub fora: Vec<Poligono>,
    pub otimizar_bomba: bool,
    pub rotacao_max: f64,
    pub premissas: Premissas,
    /// uniformidade mínima aceita (CUC); abaixo disso a opção só vale se nenhuma outra atingir
    pub cuc_minimo: f64,
}

impl OpcoesAspersao {
    /// Modelos do `catalogo_canhoes` com raio ≤ 20 m; setorial = `angulo_min` < 360.
    pub fn padrao(d: &Dados, arranjo: Arranjo) -> Self {
        let pequenos = d.cfg.catalogo_canhoes.iter().filter(|m| m.raio_m <= 20.0);
        let modelos = pequenos
            .clone()
            .filter(|m| m.giro_completo())
            .cloned()
            .collect();
        let modelo_borda = pequenos
            .filter(|m| !m.giro_completo())
            .min_by(|a, b| a.preco.total_cmp(&b.preco));
        let mut fracs = d.cfg.layout.espacamento_frac_diametro.clone();
        if fracs.len() == 2 {
            fracs.insert(1, (fracs[0] + fracs[1]) / 2.0);
        }
        if fracs.is_empty() {
            fracs = vec![0.55, 0.60, 0.65];
        }
        OpcoesAspersao {
            arranjo,
            modelos,
            modelo_borda: modelo_borda.cloned(),
            fracs_diametro: fracs,
            azimute_graus: None,
            fora: Vec::new(),
            otimizar_bomba: true,
            // aspersor precisa de ~30 mca: o acelerador vai até o fim (a gasolina sai da potência de cada turno)
            rotacao_max: 1.0,
            premissas: d.cfg.custos.clone().unwrap_or_default(),
            cuc_minimo: 0.80,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Aspersor {
    pub x: f64,
    pub y: f64,
    pub modelo: String,
    pub ini: f64,
    pub larg: f64,
    pub q_m3h: f64,
    pub r_m: f64,
    /// índice do turno (0..)
    pub turno: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TurnoAsp {
    pub n_aspersores: usize,
    pub q_m3h: f64,
    pub p_mca: f64,
    pub h_bomba_mca: f64,
    pub rotacao: f64,
    pub combustivel_l_h: f64,
    pub horas_por_rega: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoAspersao {
    pub arranjo: Arranjo,
    pub nome: String,
    pub modelo: String,
    pub espacamento_m: f64,
    pub azimute_graus: f64,
    pub bomba: Pt,
    /// linha principal em mm nominais ("50" ou "75")
    pub principal: String,
    pub aspersores: Vec<Aspersor>,
    /// linhas de aspersores (cano com tês)
    pub laterais: Vec<[Pt; 2]>,
    /// linha principal (árvore da bomba até o início de cada linha)
    pub canos: Vec<[Pt; 2]>,
    pub turnos: Vec<TurnoAsp>,
    #[serde(skip)]
    pub mapa: Mapa,
    pub metricas: Metricas,
    pub horas_por_rega: f64,
    pub gasolina_l_por_rega: f64,
    /// aspersores comprados (na linha móvel, só um turno)
    pub aspersores_comprados: usize,
    pub materiais: Materiais,
    pub opcao: Opcao,
    pub custo: CustoOpcao,
    pub avisos: Vec<String>,
}

/// Uma linha de aspersores: posições em ordem, a partir da ponta mais perto da bomba.
#[derive(Debug, Clone)]
struct Linha {
    pontos: Vec<Pt>,
}

impl Linha {
    fn comprimento(&self) -> f64 {
        self.pontos.windows(2).map(|w| distancia(w[0], w[1])).sum()
    }
}

fn distancia(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Linhas paralelas espaçadas `s` (traçado do gotejo), cortadas pelas áreas fora; aspersores a cada ≈ s.
fn malha(lavoura: &Poligono, fora: &[Poligono], s: f64, az: f64) -> Vec<Linha> {
    let linhas = remover_areas_fora(crate::gotejo::tracar_linhas(lavoura, s, az), fora);
    linhas
        .into_iter()
        .map(|l| {
            let n = (l.comprimento_m / s).round().max(1.0) as usize;
            let pontos = (0..n)
                .map(|k| {
                    let t = (k as f64 + 0.5) / n as f64;
                    [
                        l.a[0] + t * (l.b[0] - l.a[0]),
                        l.a[1] + t * (l.b[1] - l.a[1]),
                    ]
                })
                .collect();
            Linha { pontos }
        })
        .collect()
}

/// Um aspersor posicionado antes da hidráulica: modelo (0 = cheio, 1 = borda) e setor.
#[derive(Debug, Clone, Copy)]
struct Posicao {
    p: Pt,
    borda: bool,
    ini: f64,
    larg: f64,
}

fn classificar(
    lavoura: &Poligono,
    linhas: &[Linha],
    cheio: &ModeloEmissor,
    borda: Option<&ModeloEmissor>,
) -> Vec<Vec<Posicao>> {
    linhas
        .iter()
        .map(|l| {
            l.pontos
                .iter()
                .map(|&p| {
                    let Some(mb) = borda else {
                        return Posicao {
                            p,
                            borda: false,
                            ini: 0.0,
                            larg: 360.0,
                        };
                    };
                    let (ini, larg) = lamina::setor_auto(
                        lavoura,
                        round_py(p[0] * 2.0) as i64,
                        round_py(p[1] * 2.0) as i64,
                        round_py(mb.raio_m.min(cheio.raio_m) * 2.0) as i64,
                        mb.angulo_min,
                    );
                    if larg < 300.0 {
                        Posicao {
                            p,
                            borda: true,
                            ini,
                            larg,
                        }
                    } else {
                        Posicao {
                            p,
                            borda: false,
                            ini: 0.0,
                            larg: 360.0,
                        }
                    }
                })
                .collect()
        })
        .collect()
}

/// Contexto fixo de uma avaliação.
struct Ctx<'a> {
    d: &'a Dados,
    grade: &'a Grade,
    op: &'a OpcoesAspersao,
    cheio: &'a ModeloEmissor,
    s: f64,
    az: f64,
    principal: &'static str,
    /// canhão no miolo (só no misto): mapa já na lâmina de projeto, horas e gasolina por rega
    canhao: Option<&'a crate::Resultado>,
    projeto: &'a Projeto,
}

fn modelo_de<'a>(c: &'a Ctx, borda: bool) -> &'a ModeloEmissor {
    if borda {
        c.op.modelo_borda.as_ref().unwrap_or(c.cheio)
    } else {
        c.cheio
    }
}

/// Altura manométrica de um grupo de linhas ligado à bomba.
fn altura_grupo(c: &Ctx, bomba: Pt, grupo: &[(usize, &[Posicao])]) -> (f64, f64) {
    let cfg = &c.d.cfg;
    let cota_bomba = c.d.dem.cota(bomba[0], bomba[1]) - 0.5;
    let q: f64 = grupo
        .iter()
        .flat_map(|(_, ps)| ps.iter())
        .map(|ps| modelo_de(c, ps.borda).vazao_m3h)
        .sum();
    let p_nom = grupo
        .iter()
        .flat_map(|(_, ps)| ps.iter())
        .map(|ps| modelo_de(c, ps.borda).pressao_nominal_mca)
        .fold(0.0, f64::max);
    let d_lat = cfg.d_int("50");
    let d_pri = cfg.d_int(c.principal);
    let mut pior: f64 = 0.0;
    for (_, ps) in grupo {
        let Some(&primeiro) = ps.first() else {
            continue;
        };
        let q_lat: f64 = ps.iter().map(|p| modelo_de(c, p.borda).vazao_m3h).sum();
        let l_lat: f64 = ps.windows(2).map(|w| distancia(w[0].p, w[1].p)).sum();
        let perda_lat = hazen_williams_j(q_lat, d_lat, cfg.tubos.c_hazen)
            * l_lat
            * fator_christiansen(ps.len());
        let l_pri = distancia(bomba, primeiro.p) * cfg.tubos.folga_desenho;
        let perda_pri = hazen_williams_j(q, d_pri, cfg.tubos.c_hazen) * l_pri * 1.10;
        let cota_max = ps
            .iter()
            .map(|p| c.d.dem.cota(p.p[0], p.p[1]))
            .fold(f64::NEG_INFINITY, f64::max);
        let desnivel = cota_max + cfg.aspersor_b.altura_tubo_subida_m - cota_bomba;
        pior = pior.max(perda_pri + perda_lat + desnivel);
    }
    let h = cfg.relevo.altura_succao_m + perdas_succao(cfg, q) + pior + p_nom;
    (q, h.max(0.0))
}

/// Divide as linhas em turnos (em ordem), cortando linhas longas demais para a bomba.
fn turnos(c: &Ctx, bomba: Pt, linhas: &[Vec<Posicao>]) -> Vec<Vec<(usize, Vec<Posicao>)>> {
    let cfg = &c.d.cfg;
    let cabe = |grupo: &[(usize, &[Posicao])]| {
        let (q, h) = altura_grupo(c, bomba, grupo);
        rotacao_para(cfg, q, h) <= c.op.rotacao_max
    };
    // pedaços de linha que cabem sozinhos
    let mut pedacos: Vec<(usize, Vec<Posicao>)> = Vec::new();
    for (i, l) in linhas.iter().enumerate() {
        let mut ini = 0;
        while ini < l.len() {
            let mut fim = ini + 1;
            while fim < l.len() && cabe(&[(i, &l[ini..fim + 1])]) {
                fim += 1;
            }
            pedacos.push((i, l[ini..fim].to_vec()));
            ini = fim;
        }
    }
    let mut saida: Vec<Vec<(usize, Vec<Posicao>)>> = Vec::new();
    let mut atual: Vec<(usize, Vec<Posicao>)> = Vec::new();
    for p in pedacos {
        let mut teste: Vec<(usize, &[Posicao])> =
            atual.iter().map(|(i, v)| (*i, v.as_slice())).collect();
        teste.push((p.0, &p.1));
        if atual.is_empty() || cabe(&teste) {
            atual.push(p);
        } else {
            saida.push(std::mem::take(&mut atual));
            atual.push(p);
        }
    }
    if !atual.is_empty() {
        saida.push(atual);
    }
    saida
}

/// Monta, simula e precifica UM desenho.
fn avaliar(c: &Ctx, bomba: Pt) -> Option<ResultadoAspersao> {
    let d = c.d;
    let cfg = &d.cfg;
    let lavoura = &d.geo.lavoura;
    let mut linhas = malha(lavoura, &c.op.fora, c.s, c.az);
    // cada linha começa na ponta mais perto da bomba
    for l in &mut linhas {
        if let (Some(a), Some(b)) = (l.pontos.first(), l.pontos.last()) {
            if distancia(*b, bomba) < distancia(*a, bomba) {
                l.pontos.reverse();
            }
        }
    }
    let mut pos = classificar(lavoura, &linhas, c.cheio, c.op.modelo_borda.as_ref());

    // misto: só onde o canhão deixa pouca água (≥ 25 % das células do círculo abaixo de ½ da lâmina)
    if let Some(canhao) = c.canhao {
        let alvo = d.demanda.lamina_bruta_mm;
        for l in &mut pos {
            l.retain(|p| {
                let r = modelo_de(c, p.borda).raio_m;
                fracao_seca_em(&canhao.mapa, c.grade, p.p, r, 0.5 * alvo) >= 0.25
            });
        }
        pos.retain(|l| !l.is_empty());
        // linhas partidas: reagrupa em trechos contíguos (buracos > 1,5 S viram linhas novas)
        let mut novas = Vec::new();
        for l in pos {
            let mut atual: Vec<Posicao> = Vec::new();
            for p in l {
                if let Some(u) = atual.last() {
                    if distancia(u.p, p.p) > 1.5 * c.s {
                        novas.push(std::mem::take(&mut atual));
                    }
                }
                atual.push(p);
            }
            novas.push(atual);
        }
        pos = novas;
    }
    pos.retain(|l| !l.is_empty());
    if pos.is_empty() {
        return None;
    }

    let grupos = turnos(c, bomba, &pos);
    let rend = cfg
        .bomba
        .rendimento
        .base
        .unwrap_or_else(|| cfg.bomba.rendimento.media());
    let lamina_mm = d.demanda.lamina_bruta_mm;

    // hidráulica de cada turno e lâmina (tempo provisório: aplicar a lâmina na área "dona" do turno)
    let mut aspersores = Vec::new();
    let mut turnos_res = Vec::new();
    let mut mapa = Mapa::zeros(c.grade);
    for (t, g) in grupos.iter().enumerate() {
        let refs: Vec<(usize, &[Posicao])> = g.iter().map(|(i, v)| (*i, v.as_slice())).collect();
        let (q, h) = altura_grupo(c, bomba, &refs);
        let rotacao = rotacao_para(cfg, q, h);
        let pot = potencia_eixo_kw(q, h, rend);
        let mut area = 0.0;
        let mut p_nom: f64 = 0.0;
        let n = refs.iter().map(|(_, v)| v.len()).sum();
        for (_, ps) in &refs {
            for p in ps.iter() {
                let m = modelo_de(c, p.borda);
                p_nom = p_nom.max(m.pressao_nominal_mca);
                area += c.s * c.s * p.larg / 360.0;
            }
        }
        let horas = area * lamina_mm / 1000.0 / q.max(1e-9);
        for (_, ps) in &refs {
            for p in ps.iter() {
                let m = modelo_de(c, p.borda);
                let r = m.raio_m;
                lamina::carimbo_volume(
                    &mut mapa,
                    c.grade,
                    p.p[0],
                    p.p[1],
                    r,
                    p.ini,
                    p.larg,
                    m.vazao_m3h * horas * 1000.0,
                );
                aspersores.push(Aspersor {
                    x: p.p[0],
                    y: p.p[1],
                    modelo: m.nome.clone(),
                    ini: p.ini,
                    larg: p.larg,
                    q_m3h: m.vazao_m3h,
                    r_m: r,
                    turno: t,
                });
            }
        }
        turnos_res.push(TurnoAsp {
            n_aspersores: n,
            q_m3h: q,
            p_mca: p_nom,
            h_bomba_mca: h,
            rotacao,
            combustivel_l_h: consumo_l_h(cfg, pot),
            horas_por_rega: horas,
        });
    }

    // escala: média dentro da lavoura = lâmina de projeto (misto: canhão + α·aspersores, α pela melhor CUC)
    let dentro = |m: &Mapa| -> f64 {
        let (s, n) = m
            .valores
            .iter()
            .zip(&c.grade.dentro)
            .filter(|(_, d)| **d)
            .fold((0.0, 0usize), |(s, n), (v, _)| (s + v, n + 1));
        if n > 0 {
            s / n as f64
        } else {
            0.0
        }
    };
    let (mapa, esc_asp, esc_canhao) = match c.canhao {
        None => {
            let media = dentro(&mapa);
            if media <= 0.0 {
                return None;
            }
            let esc = lamina_mm / media;
            let mut m = mapa;
            m.valores.iter_mut().for_each(|v| *v *= esc);
            (m, esc, 0.0)
        }
        Some(canhao) => {
            let mut melhor: Option<(f64, f64, Mapa)> = None;
            for k in 1..=12 {
                let alfa = 0.1 * k as f64;
                let mut m = canhao.mapa.clone();
                for (v, a) in m.valores.iter_mut().zip(&mapa.valores) {
                    *v += alfa * a;
                }
                let cuc = lamina::metricas(&m, c.grade).cuc;
                if melhor.as_ref().is_none_or(|(b, _, _)| cuc > *b) {
                    melhor = Some((cuc, alfa, m));
                }
            }
            let (_, alfa, mut m) = melhor?;
            let esc = lamina_mm / dentro(&m).max(1e-9);
            m.valores.iter_mut().for_each(|v| *v *= esc);
            (m, alfa * esc, esc)
        }
    };
    for t in &mut turnos_res {
        t.horas_por_rega *= esc_asp;
    }
    let metricas = lamina::metricas(&mapa, c.grade);
    let mut horas_por_rega: f64 = turnos_res.iter().map(|t| t.horas_por_rega).sum();
    let mut gasolina: f64 = turnos_res
        .iter()
        .map(|t| t.horas_por_rega * t.combustivel_l_h)
        .sum();
    if let Some(canhao) = c.canhao {
        horas_por_rega += canhao.horas_por_rega * esc_canhao;
        gasolina += canhao.gasolina_l_por_rega * esc_canhao;
    }

    // redes: linhas de aspersores e linha principal (árvore da bomba até o início de cada linha)
    let mut laterais = Vec::new();
    let mut cabecas = vec![bomba];
    let mut comprimento_linhas = Vec::new();
    for g in &grupos {
        let mut soma = 0.0;
        for (_, ps) in g {
            let l = Linha {
                pontos: ps.iter().map(|p| p.p).collect(),
            };
            soma += l.comprimento();
            for w in l.pontos.windows(2) {
                laterais.push([w[0], w[1]]);
            }
            cabecas.push(l.pontos[0]);
        }
        comprimento_linhas.push(soma);
    }
    let canos = match c.canhao {
        // misto: cada linha nova se liga ao hidrante/canhão (ou linha nova) mais próximo
        Some(canhao) => arvore_a_partir(&canhao.rede.pontos, &cabecas[1..]),
        None => arvore_minima(&cabecas),
    };
    let folga = cfg.tubos.folga_desenho;
    let l_principal: f64 = canos.iter().map(|e| distancia(e[0], e[1])).sum::<f64>() * folga;
    let l_laterais_total: f64 = comprimento_linhas.iter().sum::<f64>() * folga;
    let l_laterais_turno = comprimento_linhas.iter().fold(0.0, |a: f64, b| a.max(*b)) * folga;

    let n_turnos = grupos.len();
    let maior_turno = turnos_res.iter().map(|t| t.n_aspersores).max().unwrap_or(0);
    let movel = c.op.arranjo == Arranjo::LinhaMovel;
    let aspersores_comprados = if movel { maior_turno } else { aspersores.len() };
    let n_hidrantes = if movel { cabecas.len() - 1 } else { n_turnos };
    let l_linha = if movel {
        l_laterais_turno
    } else {
        l_laterais_total
    };

    let mut avisos = Vec::new();
    if let Some(t) = turnos_res.iter().find(|t| t.rotacao > 1.0) {
        avisos.push(format!(
            "Um turno pede {:.0} % da rotação da bomba (curva ESTIMATIVA): {} aspersores.",
            t.rotacao * 100.0,
            t.n_aspersores
        ));
    }
    let materiais = materiais_aspersao(
        cfg,
        c,
        &aspersores,
        movel.then_some(maior_turno),
        l_linha,
        l_principal,
        n_hidrantes,
        &mut avisos,
    );

    // números por safra
    let pr = &c.op.premissas;
    let demanda = &d.demanda;
    let liquida_por_rega = demanda.lamina_bruta_mm * demanda.eficiencia_media;
    let regas =
        demanda.necessidade_liquida_mm(&pr.cenario, pr.ciclo_dias_silagem) / liquida_por_rega;
    let pico = demanda.pico_liquido_mm_dia(&pr.cenario, pr.ciclo_dias_silagem);
    let area_grade = c.grade.n_dentro() as f64;
    let area_lavoura = d.grade.n_dentro() as f64;
    let (trocas_safra, horas_por_troca, horas_fixas_safra) = match c.op.arranjo {
        Arranjo::MalhaFixa => (regas * n_turnos as f64, pr.horas_por_troca_registro, 0.0),
        Arranjo::LinhaMovel => (regas * n_turnos as f64, pr.horas_por_mudanca_linha, 0.0),
        Arranjo::Misto => (
            regas * c.projeto.canhoes.len() as f64,
            if c.projeto.fixo_por_posicao {
                pr.horas_por_troca_registro
            } else {
                pr.horas_por_troca_canhao
            },
            regas * n_turnos as f64 * pr.horas_por_troca_registro,
        ),
    };
    let mut obs = vec![format!(
        "{} aspersores ({}), espaçamento {:.1} m, {} turnos; uniformidade {:.0} %, pouca água {:.0} %.",
        aspersores.len(),
        c.cheio.nome,
        c.s,
        n_turnos,
        metricas.cuc * 100.0,
        metricas.seca * 100.0
    )];
    obs.extend(avisos.iter().cloned());
    let opcao = Opcao {
        nome: c.op.arranjo.nome().into(),
        compra: materiais.total_sem_opcionais(),
        reposicao_por_safra: 0.0,
        combustivel_l_safra: regas * gasolina,
        trocas_safra,
        horas_por_troca,
        horas_fixas_safra,
        horas_bomba_dia_pico: horas_por_rega * pico / liquida_por_rega,
        obs,
        area_nao_irrigada_m2: (area_lavoura - area_grade).max(0.0) + metricas.seca * area_grade,
    };
    let custo = custos::avaliar(&opcao, pr);
    Some(ResultadoAspersao {
        arranjo: c.op.arranjo,
        nome: c.op.arranjo.nome().into(),
        modelo: c.cheio.nome.clone(),
        espacamento_m: c.s,
        azimute_graus: c.az,
        bomba,
        principal: c.principal.into(),
        aspersores,
        laterais,
        canos,
        turnos: turnos_res,
        mapa,
        metricas,
        horas_por_rega,
        gasolina_l_por_rega: gasolina,
        aspersores_comprados,
        materiais,
        opcao,
        custo,
        avisos,
    })
}

/// Prim com várias raízes: liga cada ponto ao mais próximo entre as `raizes` e os já ligados.
fn arvore_a_partir(raizes: &[Pt], pontos: &[Pt]) -> Vec<[Pt; 2]> {
    let mut ligados: Vec<Pt> = raizes.to_vec();
    let mut falta: Vec<Pt> = pontos.to_vec();
    let mut arestas = Vec::new();
    while !falta.is_empty() {
        let mut melhor = (f64::INFINITY, 0, [0.0, 0.0]);
        for (i, &p) in falta.iter().enumerate() {
            for &q in &ligados {
                let dd = distancia(p, q);
                if dd < melhor.0 {
                    melhor = (dd, i, q);
                }
            }
        }
        let p = falta.swap_remove(melhor.1);
        arestas.push([melhor.2, p]);
        ligados.push(p);
    }
    arestas
}

/// Fração das células da área irrigada, num raio de `p`, com lâmina abaixo de `limite`.
fn fracao_seca_em(m: &Mapa, g: &Grade, p: Pt, raio: f64, limite: f64) -> f64 {
    let (ci, ri) = (
        (p[0] - g.x0).round() as isize,
        (p[1] - g.y0).round() as isize,
    );
    let n = raio.ceil() as isize;
    let (mut secas, mut k) = (0usize, 0usize);
    for dj in -n..=n {
        for di in -n..=n {
            if ((di * di + dj * dj) as f64).sqrt() > raio {
                continue;
            }
            let (i, j) = (ci + di, ri + dj);
            if i < 0 || j < 0 || i >= g.nx as isize || j >= g.ny as isize {
                continue;
            }
            let idx = j as usize * g.nx + i as usize;
            if g.dentro[idx] {
                k += 1;
                if m.valores[idx] < limite {
                    secas += 1;
                }
            }
        }
    }
    if k == 0 {
        0.0
    } else {
        secas as f64 / k as f64
    }
}

#[allow(clippy::too_many_arguments)]
fn materiais_aspersao(
    cfg: &Config,
    c: &Ctx,
    aspersores: &[Aspersor],
    so_um_turno: Option<usize>,
    l_linhas_m: f64,
    l_principal_m: f64,
    n_hidrantes: usize,
    avisos: &mut Vec<String>,
) -> Materiais {
    let pr = &cfg.precos;
    let bp = &cfg.precos_baixa_pressao;
    let haste = bp.get("haste_aspersor").copied().unwrap_or_else(|| {
        avisos.push("Preço da haste do aspersor ausente na configuração".into());
        0.0
    });
    let te_registro = bp
        .get("te_registro_setor")
        .copied()
        .unwrap_or(pr.te_50 + pr.registro_esfera_50 + pr.adaptador_rosca);
    let item = |nome: String, quantidade: u32, preco_unit: f64, obs: String| Item {
        item: nome,
        quantidade,
        preco_unit,
        obs,
    };
    let mut itens = Vec::new();

    // aspersores por modelo (linha móvel: proporção de um turno)
    let mut por_modelo: Vec<(String, u32)> = Vec::new();
    for a in aspersores {
        match por_modelo.iter_mut().find(|(m, _)| *m == a.modelo) {
            Some((_, q)) => *q += 1,
            None => por_modelo.push((a.modelo.clone(), 1)),
        }
    }
    let total = aspersores.len().max(1) as f64;
    let mut n_comprados = 0;
    for (nome, q) in &por_modelo {
        let q = match so_um_turno {
            Some(n) => ((*q as f64 / total) * n as f64).ceil() as u32,
            None => *q,
        };
        let m = cfg.catalogo_canhoes.iter().find(|m| m.nome == *nome);
        let (preco, fonte, ja) = m.map_or((0.0, String::new(), 0), |m| {
            (m.preco, m.fonte.clone(), m.ja_tem)
        });
        let comprar = q.saturating_sub(ja);
        n_comprados += q;
        itens.push(item(format!("Aspersor {nome}"), comprar, preco, fonte));
    }
    itens.push(item(
        "Haste/tubo de subida ~2,5 m + estaca".into(),
        n_comprados,
        haste,
        "1 por aspersor · ESTIMATIVA".into(),
    ));
    itens.push(item(
        "Tê 50 mm + redução p/ aspersor".into(),
        n_comprados,
        pr.te_50 + pr.adaptador_rosca,
        "1 por aspersor na linha · ESTIMATIVA".into(),
    ));

    // canos: linhas (50 mm) e principal (50 ou 75); os 168 m que já existem abatem o 50 mm,
    // inclusive o do canhão no misto
    let mut l50 = l_linhas_m;
    let mut l75 = 0.0;
    if c.principal == "75" {
        l75 += l_principal_m;
    } else {
        l50 += l_principal_m;
    }
    if let Some(canhao) = c.canhao {
        l50 += canhao.materiais.cano_50_m;
        l75 += canhao.materiais.cano_75_m;
        for it in &canhao.materiais.itens {
            if !it.item.starts_with("Cano 50") && !it.item.starts_with("Cano 75") {
                itens.push(it.clone());
            }
        }
    }
    let existente = cfg.movel.cano_50_existente_m;
    let b50 = ((l50 - existente).max(0.0) / 6.0).ceil() as u32;
    let b75 = (l75 / 6.0).ceil() as u32;
    itens.push(item(
        "Cano 50 mm rosca (barra 6 m)".into(),
        b50,
        cfg.movel.preco_cano_50_rosca_barra,
        format!("usa os {existente:.0} m que já existem"),
    ));
    itens.push(item(
        "Cano 75 mm PN40 (barra 6 m)".into(),
        b75,
        cfg.tubos.opcoes["75"].preco_pn40,
        "linha principal".into(),
    ));
    itens.push(item(
        if so_um_turno.is_some() {
            "Hidrante na linha principal (tê + registro)".into()
        } else {
            "Tê + registro por turno".into()
        },
        n_hidrantes as u32,
        te_registro,
        "ESTIMATIVA".into(),
    ));
    if c.canhao.is_none() {
        itens.push(item(
            "Válvula de pé com crivo 2½\"".into(),
            1,
            pr.valvula_pe_crivo,
            "Na sucção".into(),
        ));
        itens.push(item(
            "Manômetro 0-10 bar".into(),
            1,
            pr.manometro,
            "ESTIMATIVA".into(),
        ));
    }
    itens.retain(|i| i.quantidade > 0);
    Materiais {
        cano_50_m: l50,
        cano_75_m: l75,
        itens,
    }
}

/// Menor é melhor: primeiro quem atinge a CUC mínima (pelo custo no horizonte); entre os que não
/// atingem, o de MAIOR uniformidade (não adianta ser barato e deixar faixa seca).
fn pontuacao(r: &ResultadoAspersao, cuc_minimo: f64) -> (bool, f64) {
    if r.metricas.cuc >= cuc_minimo {
        (false, r.custo.total_horizonte)
    } else {
        (true, -r.metricas.cuc)
    }
}

/// Otimiza modelo × espaçamento × direção × linha principal (e posição da bomba, fora do misto).
/// No misto, o canhão é o do `projeto` (simulado sem vento).
pub fn projetar(
    d: &Dados,
    projeto: &Projeto,
    op: &OpcoesAspersao,
) -> Result<ResultadoAspersao, String> {
    if op.modelos.is_empty() {
        return Err("Nenhum aspersor pequeno de círculo cheio no catálogo (raio ≤ 20 m).".into());
    }
    let mut proj = projeto.clone();
    proj.fora = op.fora.clone();
    let grade = d.grade_do_projeto(&proj);
    let canhao = (op.arranjo == Arranjo::Misto).then(|| crate::simular(d, &proj, false));
    if canhao.as_ref().is_some_and(|c| c.canhoes.is_empty()) {
        return Err("O misto precisa de canhões no projeto.".into());
    }
    let azimutes: Vec<f64> = match op.azimute_graus {
        Some(a) => vec![a],
        None => (0..12).map(|k| k as f64 * 15.0).collect(),
    };
    let mut melhor: Option<ResultadoAspersao> = None;
    let mut considerar = |r: Option<ResultadoAspersao>| {
        if let Some(r) = r {
            if melhor
                .as_ref()
                .is_none_or(|m| pontuacao(&r, op.cuc_minimo) < pontuacao(m, op.cuc_minimo))
            {
                melhor = Some(r);
            }
        }
    };
    for cheio in &op.modelos {
        for &frac in &op.fracs_diametro {
            let s = frac * 2.0 * cheio.raio_m;
            for &az in &azimutes {
                for principal in ["50", "75"] {
                    let c = Ctx {
                        d,
                        grade: &grade,
                        op,
                        cheio,
                        s,
                        az,
                        principal,
                        canhao: canhao.as_ref(),
                        projeto: &proj,
                    };
                    considerar(avaliar(&c, projeto.bomba));
                }
            }
        }
    }
    let mut melhor = melhor.ok_or("Nenhum arranjo de aspersores coube na lavoura.")?;
    // 2º passo: posição da bomba ao longo da margem (o misto fica com a bomba do canhão)
    if op.otimizar_bomba && op.arranjo != Arranjo::Misto {
        let cheio = op
            .modelos
            .iter()
            .find(|m| m.nome == melhor.modelo)
            .cloned()
            .unwrap_or_else(|| op.modelos[0].clone());
        let principal: &'static str = if melhor.principal == "75" { "75" } else { "50" };
        let c = Ctx {
            d,
            grade: &grade,
            op,
            cheio: &cheio,
            s: melhor.espacamento_m,
            az: melhor.azimute_graus,
            principal,
            canhao: canhao.as_ref(),
            projeto: &proj,
        };
        for b in candidatos_bomba(d, 12.0, 80.0) {
            if let Some(r) = avaliar(&c, b) {
                if pontuacao(&r, op.cuc_minimo) < pontuacao(&melhor, op.cuc_minimo) {
                    melhor = r;
                }
            }
        }
    }
    if melhor.metricas.cuc < op.cuc_minimo {
        melhor.avisos.push(format!(
            "Nenhum arranjo chegou a CUC {:.0} %; este é o de melhor uniformidade.",
            op.cuc_minimo * 100.0
        ));
    }
    Ok(melhor)
}
