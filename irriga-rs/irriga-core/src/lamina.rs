//! Lâmina de água na grade de 1 m, setor automático, métricas de uniformidade e intensidade.
//!
//! DONO: Codex B. Referência EXATA: scripts/simulador.py (setor_auto, carimbo, e as métricas dentro de
//! simular). Testes: tests/lamina.rs e tests/projetos.rs. Não mude as assinaturas públicas sem combinar.
use crate::geo::{Grade, Poligono};

/// Maior arco de direções com ≥ 70 % dos pontos dentro da lavoura (mín. `angmin` graus).
/// Entradas em MEIO METRO já arredondadas (xr = round(2x) …), igual ao Python (que usa cache).
/// Algoritmo (copiar do Python): ângulos 0,5,…,355; raios linspace(0,15R, R, 10); `bons[a]` = fração dentro ≥ 0,7.
/// Todos bons ou nenhum → (0, 360). Senão: rotaciona a partir do 1º ruim, acha a maior sequência de bons;
/// ini = ângulo do início − 2,5; larg = 5·comprimento; larg ≥ 300 → (0, 360); larg < angmin → abre
/// simetricamente até angmin. ini em [0, 360). angmin ≥ 360 → (0, 360) direto.
pub fn setor_auto(_lavoura: &Poligono, _xr: i64, _yr: i64, _rr: i64, _angmin: f64) -> (f64, f64) {
    todo!("Codex B")
}

/// Mapa de lâmina na grade (valores por célula, mesma indexação de `Grade::dentro`).
#[derive(Debug, Clone)]
pub struct Mapa {
    pub valores: Vec<f64>,
}

impl Mapa {
    pub fn zeros(g: &Grade) -> Self {
        Mapa { valores: vec![0.0; g.nx * g.ny] }
    }
}

/// Vento (deslocamento do padrão a favor do vento). NE → o jato vai para SW (225°).
#[derive(Debug, Clone, Copy)]
pub struct Vento {
    /// direção PARA ONDE o padrão é empurrado, graus (0 = leste, anti-horário). NE → 225.
    pub para_onde_graus: f64,
    /// fração do raio (config.layout.vento_desloc_frac_raio)
    pub desloc_frac_raio: f64,
}

/// Soma no mapa a água de UMA posição (perfil triangular [ESTIMATIVA]) e devolve o tempo relativo
/// t_rel = (π·R²·larg/360)/Q. Copiar scripts/simulador.py:carimbo: n = ceil(1,05R); ci = round(x − x0);
/// ri = round(y − y0) (round do Python = meio para o par); f = max(0, 1 − r/R); setor:
/// ((deg(atan2(dy,dx)) mod 360 − ini) mod 360) ≤ larg (mod = rem_euclid) quando larg < 359,9;
/// sub = f/Σf·Q·t_rel; recorte nas bordas da grade. Σf = 0 → devolve 0 sem somar.
#[allow(clippy::too_many_arguments)]
pub fn carimbo(_mapa: &mut Mapa, _g: &Grade, _x: f64, _y: f64, _r: f64, _q: f64, _ini: f64, _larg: f64,
               _vento: Option<Vento>) -> f64 {
    todo!("Codex B")
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
pub struct Metricas {
    /// coeficiente de uniformidade de Christiansen (fração)
    pub cuc: f64,
    /// uniformidade de distribuição do ¼ mais seco (fração)
    pub du: f64,
    /// fração das células da lavoura com menos de ½ da média
    pub seca: f64,
    /// fração da água total que caiu fora da lavoura
    pub fora: f64,
}

/// Métricas dentro da lavoura (igual ao Python): média = 0 → {cuc 0, du 0, seca 1, fora 0}.
/// DU = média do ¼ menor (n/4 por divisão inteira) / média.
pub fn metricas(_mapa: &Mapa, _g: &Grade) -> Metricas {
    todo!("Codex B")
}

/// Intensidade de aplicação de UMA posição (lacuna 1: comparar com a infiltração do solo, VIB).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Intensidade {
    /// média sobre a área molhada do setor: 1000·Q / (π·R²·larg/360)  (mm/h)
    pub media_mm_h: f64,
    /// pico do perfil triangular (centro) = 3 × média  (mm/h)
    pub pico_mm_h: f64,
}

pub fn intensidade(_q_m3h: f64, _r_m: f64, _larg_graus: f64) -> Intensidade {
    todo!("Codex B")
}

/// Situação da intensidade frente à VIB do solo: "ok" se média ≤ 0,8·VIB, "atenção" se ≤ VIB,
/// "escoamento" se > VIB (sugere rega em ciclos ou setor maior).
pub fn risco_escoamento(_i: &Intensidade, _vib_mm_h: f64) -> &'static str {
    todo!("Codex B")
}
