//! Modelos de canhão/aspersor (catálogo) e desempenho raio × pressão.
//!
//! O catálogo aceita tabelas de fabricante e modelos nominais com lei de potência.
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
    /// Pontos que delimitam a pressão ou os dois pontos do extremo mais próximo.
    fn trecho(&self, p_mca: f64) -> Option<(&PontoDesempenho, &PontoDesempenho)> {
        let n = self.pontos.len();
        if n < 2 {
            return None;
        }
        let i = self
            .pontos
            .partition_point(|p| p.p_mca < p_mca)
            .clamp(1, n - 1);
        Some((&self.pontos[i - 1], &self.pontos[i]))
    }

    /// Vazão (m³/h) na pressão P. Fora da faixa, usa o K do extremo mais próximo.
    pub fn vazao(&self, p_mca: f64) -> f64 {
        let extremo = match self.trecho(p_mca) {
            Some((a, b)) if (a.p_mca..=b.p_mca).contains(&p_mca) => {
                return a.q_m3h + (b.q_m3h - a.q_m3h) * fracao(p_mca, a, b);
            }
            Some((a, _)) if p_mca < a.p_mca => a,
            Some((_, b)) => b,
            None => match self.pontos.first() {
                Some(ponto) => ponto,
                None => return f64::NAN,
            },
        };
        extremo.q_m3h * (p_mca / extremo.p_mca).sqrt()
    }

    /// Raio (m) na pressão P. Fora da faixa, ajusta a potência nos dois pontos do extremo.
    /// Com um único ponto, devolve seu raio, pois não há informação sobre o expoente.
    pub fn raio(&self, p_mca: f64) -> f64 {
        let Some((a, b)) = self.trecho(p_mca) else {
            return self.pontos.first().map_or(f64::NAN, |p| p.r_m);
        };
        if (a.p_mca..=b.p_mca).contains(&p_mca) {
            return a.r_m + (b.r_m - a.r_m) * fracao(p_mca, a, b);
        }
        let expoente = (b.r_m / a.r_m).ln() / (b.p_mca / a.p_mca).ln();
        let extremo = if p_mca < a.p_mca { a } else { b };
        extremo.r_m * (p_mca / extremo.p_mca).powf(expoente)
    }

    /// K do orifício (Q = K·√P) por mínimos quadrados em √P (reta pela origem).
    pub fn k_orificio(&self) -> f64 {
        let numerador: f64 = self.pontos.iter().map(|p| p.q_m3h * p.p_mca.sqrt()).sum();
        let denominador: f64 = self.pontos.iter().map(|p| p.p_mca).sum();
        numerador / denominador
    }
}

fn fracao(p_mca: f64, a: &PontoDesempenho, b: &PontoDesempenho) -> f64 {
    (p_mca - a.p_mca) / (b.p_mca - a.p_mca)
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
