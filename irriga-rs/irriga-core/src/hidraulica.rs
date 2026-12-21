//! Hidráulica: Hazen-Williams, sucção, curva da bomba, ponto de operação e rede em árvore.
//!
//! DONO: Codex A. Referência EXATA: scripts/comum.py (hazen_williams_J, velocidade, curva_bomba,
//! perdas_succao, ponto_operacao_manual) e scripts/simulador.py (rede). Testes: tests/hidraulica.rs
//! e tests/projetos.rs (parte de rede). Não mude as assinaturas públicas sem combinar.
use crate::config::Config;
use crate::geo::{Dem, Pt};
use crate::projeto::Projeto;

pub const G: f64 = 9.81;

/// Perda de carga unitária (m/m): J = 10,67·Q^1,852 / (C^1,852·D^4,87), Q m³/s, D m.
pub fn hazen_williams_j(_q_m3h: f64, _d_mm: f64, _c: f64) -> f64 {
    todo!("Codex A")
}

/// Velocidade média (m/s).
pub fn velocidade(_q_m3h: f64, _d_mm: f64) -> f64 {
    todo!("Codex A")
}

/// [ESTIMATIVA] H = H0·(1 − (Q/Qmax)²).
pub fn curva_bomba(_cfg: &Config, _q_m3h: f64) -> f64 {
    todo!("Codex A")
}

/// Sucção: J·L (Hazen-Williams, diâmetro da sucção) + (K_pé + K_curvas)·v²/2g.
pub fn perdas_succao(_cfg: &Config, _q_m3h: f64) -> f64 {
    todo!("Codex A")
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
pub fn ponto_operacao(_cfg: &Config, _k: f64, _desnivel_m: f64, _trechos: &[(f64, f64)]) -> PontoOperacao {
    todo!("Codex A")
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
/// Projeto sem canhões → Rede { pontos: [bomba], .. }.
pub fn rede_arvore(_cfg: &Config, _dem: &Dem, _projeto: &Projeto) -> Rede {
    todo!("Codex A")
}

/// Potência no eixo (kW) = 9,81·(Q/3600)·H / rendimento.
pub fn potencia_eixo_kw(q_m3h: f64, h_mca: f64, rendimento: f64) -> f64 {
    G * q_m3h / 3600.0 * h_mca / rendimento
}

/// Potência disponível do motor (kW) na altitude, uso contínuo:
/// cv·0,7355·(1 − perda_por_300m·z/300)·fator_continuo.
pub fn potencia_motor_disponivel_kw(cfg: &Config, altitude_m: f64) -> f64 {
    let b = &cfg.bomba;
    b.potencia_motor_cv * 0.7355 * (1.0 - b.perda_altitude_por_300m * altitude_m / 300.0) * b.fator_continuo
}
