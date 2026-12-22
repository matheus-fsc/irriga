//! Hidráulica: Hazen-Williams, sucção, curva da bomba, ponto de operação e rede em árvore.
//!
//! As contas seguem `scripts/comum.py` e o dimensionamento da rede segue `scripts/simulador.py`.
use std::f64::consts::PI;

use crate::config::Config;
use crate::geo::{Dem, Pt};
use crate::projeto::Projeto;

pub const G: f64 = 9.81;

/// Perda de carga unitária (m/m): J = 10,67·Q^1,852 / (C^1,852·D^4,87), Q m³/s, D m.
pub fn hazen_williams_j(q_m3h: f64, d_mm: f64, c: f64) -> f64 {
    let q_m3s = q_m3h / 3600.0;
    let d_m = d_mm / 1000.0;
    10.67 * q_m3s.powf(1.852) / (c.powf(1.852) * d_m.powf(4.87))
}

/// Velocidade média (m/s) pela relação Q/A, com seção circular.
pub fn velocidade(q_m3h: f64, d_mm: f64) -> f64 {
    let d_m = d_mm / 1000.0;
    (q_m3h / 3600.0) / (PI * d_m.powi(2) / 4.0)
}

/// [ESTIMATIVA] H = H0·(1 − (Q/Qmax)²).
pub fn curva_bomba(cfg: &Config, q_m3h: f64) -> f64 {
    let bomba = &cfg.bomba;
    bomba.h0_mca * (1.0 - (q_m3h / bomba.qmax_m3h).powi(2))
}

/// [ESTIMATIVA] Curva da bomba com o motor desacelerado (leis de afinidade, rotação relativa n = rpm/rpm_max):
/// H(Q, n) = H0·n²·(1 − (Q/(Qmax·n))²) = H0·n² − H0·(Q/Qmax)².  Com n = 1 é igual a `curva_bomba`.
pub fn curva_bomba_rotacao(cfg: &Config, q_m3h: f64, n: f64) -> f64 {
    let b = &cfg.bomba;
    b.h0_mca * n * n - b.h0_mca * (q_m3h / b.qmax_m3h).powi(2)
}

/// Rotação relativa mínima para a bomba entregar `q_m3h` com altura `h_mca` (inverso da curva acima).
/// Pode passar de 1,0: aí a bomba não consegue (o chamador deve checar `n <= 1`).
pub fn rotacao_para(cfg: &Config, q_m3h: f64, h_mca: f64) -> f64 {
    let b = &cfg.bomba;
    ((h_mca + b.h0_mca * (q_m3h / b.qmax_m3h).powi(2)) / b.h0_mca).sqrt()
}

/// Ponto de operação genérico na rotação n: acha Q com curva_bomba_rotacao(Q, n) = h_sistema(Q) (bissecção,
/// 80 iterações em [0,01; Qmax·n − 0,01]). `h_sistema` deve ser crescente em Q e incluir TUDO que a bomba
/// precisa vencer (sucção, desnível, perdas, pressão no emissor). Devolve (Q, H). Sem solução → (0, H0·n²).
pub fn ponto_operacao_curva(cfg: &Config, n: f64, h_sistema: impl Fn(f64) -> f64) -> (f64, f64) {
    let (mut lo, mut hi) = (0.01, cfg.bomba.qmax_m3h * n - 0.01);
    if hi <= lo || curva_bomba_rotacao(cfg, lo, n) < h_sistema(lo) {
        return (0.0, cfg.bomba.h0_mca * n * n);
    }
    for _ in 0..80 {
        let q = (lo + hi) / 2.0;
        if curva_bomba_rotacao(cfg, q, n) > h_sistema(q) {
            lo = q;
        } else {
            hi = q;
        }
    }
    let q = (lo + hi) / 2.0;
    (q, curva_bomba_rotacao(cfg, q, n))
}

/// Consumo de combustível (L/h) para uma potência no eixo: kW × média de bomba.consumo_L_kWh [ESTIMATIVA].
/// Medição de campo (config bomba.consumo_medido_L_h = 0,5 L/h com o motor desacelerado) confere com ~1 kW.
pub fn consumo_l_h(cfg: &Config, potencia_eixo_kw: f64) -> f64 {
    potencia_eixo_kw * cfg.bomba.consumo_l_kwh.media()
}

/// Sucção: J·L (Hazen-Williams, diâmetro da sucção) + (K_pé + K_curvas)·v²/2g.
pub fn perdas_succao(cfg: &Config, q_m3h: f64) -> f64 {
    let succao = &cfg.succao;
    let v = velocidade(q_m3h, succao.diametro_mm);
    let j = hazen_williams_j(q_m3h, succao.diametro_mm, cfg.tubos.c_hazen);
    j * succao.comprimento_m + (succao.k_valvula_pe_crivo + succao.k_curvas) * v.powi(2) / (2.0 * G)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PontoOperacao {
    pub q_m3h: f64,
    /// altura da bomba (mca)
    pub h_mca: f64,
    /// pressão no emissor (mca)
    pub p_mca: f64,
    /// perdas totais (sucção + linha ×1,10)
    pub perdas_mca: f64,
}

/// Ponto de operação com UM emissor aberto no fim da linha (bissecção, 80 iterações em [0,01; Qmax − 0,01]):
/// H_bomba(Q) = altura_sucção + desnível + perdas_sucção(Q) + 1,10·Σ J(Q,d)·L + (Q/K)².
/// `trechos` = [(comprimento_m, d_int_mm)], da bomba para o emissor.
pub fn ponto_operacao(
    cfg: &Config,
    k: f64,
    desnivel_m: f64,
    trechos: &[(f64, f64)],
) -> PontoOperacao {
    ponto_operacao_rotacao(cfg, k, desnivel_m, trechos, 1.0)
}

/// Igual a `ponto_operacao`, com o motor na rotação relativa `n` (leis de afinidade, `curva_bomba_rotacao`).
pub fn ponto_operacao_rotacao(
    cfg: &Config,
    k: f64,
    desnivel_m: f64,
    trechos: &[(f64, f64)],
    n: f64,
) -> PontoOperacao {
    let curva = |q: f64| {
        if n == 1.0 {
            curva_bomba(cfg, q)
        } else {
            curva_bomba_rotacao(cfg, q, n)
        }
    };
    let mut inferior = 0.01;
    let mut superior = (cfg.bomba.qmax_m3h * n - 0.01).max(0.02);
    let mut q_m3h = 0.0;
    let mut perdas_mca = 0.0;
    for _ in 0..80 {
        q_m3h = (inferior + superior) / 2.0;
        let perdas_linha: f64 = trechos
            .iter()
            .map(|&(l_m, d_mm)| hazen_williams_j(q_m3h, d_mm, cfg.tubos.c_hazen) * l_m)
            .sum();
        // O acréscimo de 10% cobre as perdas localizadas da linha.
        perdas_mca = perdas_succao(cfg, q_m3h) + perdas_linha * 1.10;
        let sobra = curva(q_m3h)
            - cfg.relevo.altura_succao_m
            - desnivel_m
            - perdas_mca
            - (q_m3h / k).powi(2);
        if sobra > 0.0 {
            inferior = q_m3h;
        } else {
            superior = q_m3h;
        }
    }
    PontoOperacao {
        q_m3h,
        h_mca: curva(q_m3h),
        p_mca: (q_m3h / k).powi(2),
        perdas_mca,
    }
}

/// Trecho da árvore: liga o nó `i` (pai, mais perto da bomba) ao nó `j`. Nó 0 = bomba, nó k = canhão k−1.
#[derive(Debug, Clone, PartialEq)]
pub struct Trecho {
    pub i: usize,
    pub j: usize,
    /// comprimento com folga de desenho (distância × tubos.folga_desenho)
    pub l_m: f64,
    /// parte em 75 mm (0 ou l_m inteiro, como no Python)
    pub l75_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HidCanhao {
    pub q_m3h: f64,
    pub h_mca: f64,
    pub p_mca: f64,
    pub r_m: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rede {
    /// pontos[0] = bomba, pontos[k] = canhão k−1
    pub pontos: Vec<Pt>,
    /// em ordem de j crescente (1..n), como o Python
    pub trechos: Vec<Trecho>,
    /// um por canhão, na ordem do projeto
    pub canhoes: Vec<HidCanhao>,
}

/// Rede em árvore (igual a scripts/simulador.py:rede):
/// 1. árvore geradora mínima (distância euclidiana) entre bomba e canhões; pai de cada nó = predecessor
///    no caminho mais curto a partir da bomba (nó 0) nessa árvore;
/// 2. tudo começa em 50 mm (d_int de "50"); enquanto min(P) < projeto.p_alvo: no caminho do canhão de
///    MENOR pressão, o primeiro trecho (a partir da bomba) ainda em 50 mm passa a 75 mm (l75 = l);
///    se não houver, para;
/// 3. cota da bomba = dem.cota(bomba) − 0,5; desnível do canhão = dem.cota(canhão) + aspersor_A.altura_tubo_subida_m
///    − cota da bomba; K = modelo.k_orificio(); R = modelo.raio_na_pressao(P, aspersor_A.expoente_raio_pressao).
///
/// Projeto sem canhões → Rede { pontos: [bomba], .. }.
pub fn rede_arvore(cfg: &Config, dem: &Dem, projeto: &Projeto) -> Rede {
    let pontos: Vec<_> = std::iter::once(projeto.bomba)
        .chain(projeto.canhoes.iter().map(|c| [c.x, c.y]))
        .collect();
    if projeto.canhoes.is_empty() {
        return Rede {
            pontos,
            ..Rede::default()
        };
    }

    let mut trechos = arvore_enraizada(&pontos, cfg.tubos.folga_desenho);
    let d50 = cfg.d_int("50");
    let d75 = cfg.d_int("75");
    let [x_bomba, y_bomba] = projeto.bomba;
    let cota_bomba = dem.cota(x_bomba, y_bomba) - 0.5;
    let dados_canhao: Vec<_> = projeto
        .canhoes
        .iter()
        .enumerate()
        .map(|(indice, canhao)| {
            let mut caminho = Vec::new();
            let mut j = indice + 1;
            while let Some(trecho) = &trechos[j] {
                caminho.push(j);
                j = trecho.i;
            }
            caminho.reverse();

            let modelo = projeto
                .catalogo
                .iter()
                .rfind(|modelo| modelo.nome == canhao.modelo)
                .unwrap_or_else(|| panic!("Modelo ausente no catálogo: {}", canhao.modelo));
            let desnivel_m =
                dem.cota(canhao.x, canhao.y) + cfg.aspersor_a.altura_tubo_subida_m - cota_bomba;
            (caminho, modelo, modelo.k_orificio(), desnivel_m)
        })
        .collect();

    let calcular = |indice: usize, trechos: &[Option<Trecho>]| {
        let (caminho, _, k, desnivel_m) = &dados_canhao[indice];
        let mut linha: Vec<_> = caminho
            .iter()
            .map(|&j| {
                let trecho = trechos[j].as_ref().unwrap();
                let diametro = if trecho.l75_m != 0.0 { d75 } else { d50 };
                (trecho.l_m, diametro)
            })
            .collect();
        // O Python usa 1 m de tubo de 50 mm quando o canhão está sem caminho.
        if linha.is_empty() {
            linha.push((1.0, d50));
        }
        ponto_operacao_rotacao(cfg, *k, *desnivel_m, &linha, projeto.rotacao)
    };
    let mut resultados: Vec<_> = (0..dados_canhao.len())
        .map(|indice| calcular(indice, &trechos))
        .collect();

    // Em empate de pressão, mantém o primeiro canhão na ordem do projeto.
    while let Some((pior, _)) = resultados
        .iter()
        .enumerate()
        .reduce(|a, b| if b.1.p_mca < a.1.p_mca { b } else { a })
        .filter(|(_, ponto)| ponto.p_mca < projeto.p_alvo)
    {
        let (caminho_pior, ..) = &dados_canhao[pior];
        let Some(j) = caminho_pior.iter().copied().find(|&j| {
            let trecho = trechos[j].as_ref().unwrap();
            // Um trecho de comprimento zero manteria l75 em zero após a troca.
            trecho.l75_m == 0.0 && trecho.l_m != 0.0
        }) else {
            break;
        };
        let trecho = trechos[j].as_mut().unwrap();
        trecho.l75_m = trecho.l_m;
        for (indice, (caminho, ..)) in dados_canhao.iter().enumerate() {
            if caminho.contains(&j) {
                resultados[indice] = calcular(indice, &trechos);
            }
        }
    }

    let canhoes = resultados
        .into_iter()
        .zip(dados_canhao)
        .map(|(ponto, (_, modelo, _, _))| HidCanhao {
            q_m3h: ponto.q_m3h,
            h_mca: ponto.h_mca,
            p_mca: ponto.p_mca,
            r_m: modelo.raio_na_pressao(ponto.p_mca, cfg.aspersor_a.expoente_raio_pressao),
        })
        .collect();
    Rede {
        pontos,
        trechos: trechos.into_iter().flatten().collect(),
        canhoes,
    }
}

/// Prim a partir da bomba. O caminho até cada nó é único na árvore, e a aresta
/// que o incorpora já aponta do pai para o filho.
fn arvore_enraizada(pontos: &[Pt], folga: f64) -> Vec<Option<Trecho>> {
    let mut trechos = vec![None; pontos.len()];
    let mut candidatas = vec![None; pontos.len()];
    let mut atual = 0;

    loop {
        let [x, y] = pontos[atual];
        for (j, candidata) in candidatas.iter_mut().enumerate().skip(1) {
            if trechos[j].is_some() {
                continue;
            }
            let distancia = (x - pontos[j][0]).hypot(y - pontos[j][1]);
            // O SciPy mascara essas distâncias na matriz densa de `rede`.
            if !distancia.is_finite() || distancia <= 1e-8 {
                continue;
            }
            // O Kruskal do SciPy ordena pesos iguais pela posição na matriz.
            // Usar a mesma chave em Prim seleciona a mesma árvore.
            let chave = (distancia, atual.min(j), atual.max(j));
            if candidata.is_none_or(|anterior| chave < anterior) {
                *candidata = Some(chave);
            }
        }

        let Some((j, (distancia, a, b))) = candidatas
            .iter()
            .enumerate()
            .filter_map(|(j, candidata)| candidata.map(|chave| (j, chave)))
            .min_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap())
        else {
            break;
        };
        trechos[j] = Some(Trecho {
            i: if j == a { b } else { a },
            j,
            l_m: distancia * folga,
            l75_m: 0.0,
        });
        candidatas[j] = None;
        atual = j;
    }
    trechos
}

/// Potência no eixo (kW) = 9,81·(Q/3600)·H / rendimento.
pub fn potencia_eixo_kw(q_m3h: f64, h_mca: f64, rendimento: f64) -> f64 {
    G * q_m3h / 3600.0 * h_mca / rendimento
}

/// Potência disponível do motor (kW) na altitude, uso contínuo:
/// cv·0,7355·(1 − perda_por_300m·z/300)·fator_continuo.
pub fn potencia_motor_disponivel_kw(cfg: &Config, altitude_m: f64) -> f64 {
    let b = &cfg.bomba;
    b.potencia_motor_cv
        * 0.7355
        * (1.0 - b.perda_altitude_por_300m * altitude_m / 300.0)
        * b.fator_continuo
}
