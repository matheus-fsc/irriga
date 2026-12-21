//! Arquivo de projeto (fonte única, compartilhado por CLI, MCP e interface).
//! Compatível com `dados/projetos/*.json` do simulador Python. Campos desconhecidos são preservados.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::emissor::ModeloEmissor;
use crate::geo::Pt;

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
    #[serde(flatten)]
    pub extra: Map<String, Value>,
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
    pub fn modelo(&self, nome: &str) -> Option<&ModeloEmissor> {
        self.catalogo.iter().find(|m| m.nome == nome)
    }
}
