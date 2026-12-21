//! Modelos de canhão/aspersor (catálogo) e desempenho raio × pressão.
//!
//! DONO: Codex D (tabelas de fabricante). Já implementado: lei de potência (igual ao Python).
//! A FAZER (Codex D): `TabelaDesempenho` com interpolação linear em P (fora da faixa: extrapola pela
//! lei Q = K·√P e R pela potência ajustada nos dois últimos pontos), e o uso dela em `vazao_na_pressao`,
//! `raio_na_pressao` e `k_orificio` quando `tabela` existir. Ver testes/emissor.rs.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PontoDesempenho {
    #[serde(rename = "P_mca")]
    pub p_mca: f64,
    #[serde(rename = "Q_m3h")]
    pub q_m3h: f64,
    #[serde(rename = "R_m")]
    pub r_m: f64,
}

/// Tabela do fabricante (pontos em ordem crescente de pressão). Fonte obrigatória no modelo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct TabelaDesempenho {
    pub pontos: Vec<PontoDesempenho>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModeloEmissor {
    pub nome: String,
    pub vazao_m3h: f64,
    pub pressao_nominal_mca: f64,
    pub raio_m: f64,
    #[serde(default)]
    pub preco: f64,
    #[serde(default)]
    pub ja_tem: u32,
    /// 360 = aspersor de giro completo (não setorial)
    #[serde(default = "angulo_padrao")]
    pub angulo_min: f64,
    #[serde(default)]
    pub fonte: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabela: Option<TabelaDesempenho>,
}

fn angulo_padrao() -> f64 {
    180.0
}

impl TabelaDesempenho {
    /// Vazão interpolada na pressão P (m³/h). A FAZER (Codex D).
    pub fn vazao(&self, _p_mca: f64) -> f64 {
        todo!("Codex D: interpolação linear; fora da faixa Q = K·√P com K do ponto extremo")
    }
    /// Raio interpolado na pressão P (m). A FAZER (Codex D).
    pub fn raio(&self, _p_mca: f64) -> f64 {
        todo!("Codex D: interpolação linear; fora da faixa potência ajustada nos 2 pontos extremos")
    }
    /// K do orifício (Q = K·√P) por mínimos quadrados em √P (reta pela origem). A FAZER (Codex D).
    pub fn k_orificio(&self) -> f64 {
        todo!("Codex D: K = Σ(Q·√P) / Σ(P)")
    }
}

impl ModeloEmissor {
    /// Coeficiente do orifício Q = K·√P (m³/h por mca^0,5).
    pub fn k_orificio(&self) -> f64 {
        match &self.tabela {
            Some(t) if !t.pontos.is_empty() => t.k_orificio(),
            _ => self.vazao_m3h / self.pressao_nominal_mca.sqrt(),
        }
    }
    /// Raio molhado na pressão P. Sem tabela: R = Rnom·(P/Pnom)^expoente [ESTIMATIVA] (igual ao Python).
    pub fn raio_na_pressao(&self, p_mca: f64, expoente: f64) -> f64 {
        match &self.tabela {
            Some(t) if !t.pontos.is_empty() => t.raio(p_mca),
            _ => self.raio_m * (p_mca.max(1e-3) / self.pressao_nominal_mca).powf(expoente),
        }
    }
    pub fn giro_completo(&self) -> bool {
        self.angulo_min >= 360.0
    }
}
