//! Arquivo de projeto (fonte única, compartilhado por CLI, MCP e interface).
//! Compatível com `dados/projetos/*.json` do simulador Python. Campos desconhecidos são preservados.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::emissor::ModeloEmissor;
use crate::geo::{Poligono, Pt};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Projeto {
    pub nome: String,
    #[serde(default)]
    pub protegido: bool,
    pub bomba: Pt,
    #[serde(rename = "P_alvo")]
    pub p_alvo: f64,
    #[serde(default)]
    pub fixo_por_posicao: bool,
    pub catalogo: Vec<ModeloEmissor>,
    pub canhoes: Vec<Canhao>,
    /// rotação relativa do motor (1,0 = acelerado; o produtor rega com ~0,65–0,75 para gastar menos)
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub rotacao: f64,
    /// áreas da lavoura que NÃO serão irrigadas (cantos caros, encharcados, sequeiro…) – UTM
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fora: Vec<Poligono>,
    /// direção das fileiras deste projeto (graus); None = a do config; negativo = livre (o programa escolhe)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direcao_plantio: Option<f64>,
    /// reservatório escavado (modo gravidade); None = gotejo com bomba no córrego
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reservatorio: Option<Reservatorio>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Reservatório escavado com lona, cheio pela mangueira da captação alta (ver `gravidade`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Reservatorio {
    pub x: f64,
    pub y: f64,
    /// profundidade total da cava (m)
    #[serde(default = "profundidade_padrao")]
    pub profundidade_m: f64,
}

fn profundidade_padrao() -> f64 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Canhao {
    pub x: f64,
    pub y: f64,
    /// nome do modelo no catálogo do projeto
    pub modelo: String,
    #[serde(default = "verdadeiro")]
    pub setor_auto: bool,
    /// setor manual (graus, 0 = leste, anti-horário); usados só se setor_auto = false
    #[serde(default)]
    pub ini: f64,
    #[serde(default = "trezentos_sessenta")]
    pub larg: f64,
    /// travado: a otimização não pode mover
    #[serde(default)]
    pub travado: bool,
    /// por que está nesta posição (escrito pela pessoa ou pelo agente)
    #[serde(default)]
    pub motivo: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn um() -> f64 {
    1.0
}
fn e_um(x: &f64) -> bool {
    *x == 1.0
}
fn verdadeiro() -> bool {
    true
}
fn trezentos_sessenta() -> f64 {
    360.0
}

impl Projeto {
    pub fn carregar(caminho: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let t = std::fs::read_to_string(caminho.as_ref()).map_err(|e| e.to_string())?;
        serde_json::from_str(&t).map_err(|e| format!("projeto: {e}"))
    }
    pub fn salvar(&self, caminho: impl AsRef<std::path::Path>) -> Result<(), String> {
        let t = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(caminho, t).map_err(|e| e.to_string())
    }
    /// Ponto (x, y) está numa área marcada como fora da irrigação?
    pub fn esta_fora(&self, x: f64, y: f64) -> bool {
        self.fora.iter().any(|p| p.contem(x, y))
    }
    pub fn modelo(&self, nome: &str) -> Option<&ModeloEmissor> {
        self.catalogo.iter().find(|m| m.nome == nome)
    }
}
