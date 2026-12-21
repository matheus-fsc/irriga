//! Custo por safra e comparação de sistemas (canhão móvel, canhão desacelerado, gotejo setorizado …).
//!
//! DONO: Codex K. Contrato definido por Claude; testes em tests/custos.rs. Objetivo do produtor: o sistema
//! MAIS BARATO considerando compra, reposição, combustível e horas de trabalho, ao longo de algumas safras.
use serde::{Deserialize, Serialize};

use crate::{Dados, Projeto, Resultado};

/// Premissas (config.yaml → custos). Todas ajustáveis pelo produtor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Premissas {
    pub preco_gasolina_l: f64,
    /// R$/h; 0 = não contar o trabalho da família
    pub valor_hora_trabalho: f64,
    pub safras_horizonte: u32,
    pub horas_por_troca_canhao: f64,
    pub horas_por_troca_registro: f64,
    pub horas_instalar_recolher_fita_por_ha: f64,
    pub ciclo_dias_silagem: u32,
    pub cenario: String,
    pub filtro_perda_mca: f64,
}

impl Default for Premissas {
    fn default() -> Self {
        Premissas {
            preco_gasolina_l: 6.5,
            valor_hora_trabalho: 15.0,
            safras_horizonte: 5,
            horas_por_troca_canhao: 0.5,
            horas_por_troca_registro: 0.1,
            horas_instalar_recolher_fita_por_ha: 12.0,
            ciclo_dias_silagem: 100,
            cenario: "pessimista".into(),
            filtro_perda_mca: 3.0,
        }
    }
}

/// Uma opção de sistema, já reduzida a números por safra.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Opcao {
    pub nome: String,
    /// compra inicial (R$), sem o que o produtor já tem
    pub compra: f64,
    /// reposição por safra (R$) – ex.: fita
    pub reposicao_por_safra: f64,
    pub combustivel_l_safra: f64,
    /// mudanças de canhão ou viradas de registro por safra
    pub trocas_safra: f64,
    /// horas por troca
    pub horas_por_troca: f64,
    /// horas fixas por safra (instalar/recolher)
    pub horas_fixas_safra: f64,
    /// horas de bomba ligada por dia no pico (informativo)
    pub horas_bomba_dia_pico: f64,
    /// observações (pontos fracos, avisos)
    #[serde(default)]
    pub obs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CustoOpcao {
    pub nome: String,
    pub compra: f64,
    pub combustivel_r_safra: f64,
    pub trabalho_h_safra: f64,
    pub trabalho_r_safra: f64,
    /// reposição + combustível + trabalho (R$/safra)
    pub operacional_safra: f64,
    /// compra + operacional × safras_horizonte
    pub total_horizonte: f64,
    /// total_horizonte / safras_horizonte
    pub por_safra: f64,
    pub horas_bomba_dia_pico: f64,
    pub obs: Vec<String>,
}

/// Contas simples (sem juros): ver campos de `CustoOpcao`. trabalho_h = trocas·horas_por_troca + horas_fixas.
pub fn avaliar(_op: &Opcao, _pr: &Premissas) -> CustoOpcao {
    todo!("Codex K")
}

/// Avalia todas e ordena pelo `total_horizonte` crescente (a mais barata primeiro).
pub fn comparar(_ops: &[Opcao], _pr: &Premissas) -> Vec<CustoOpcao> {
    todo!("Codex K")
}

/// Opção "canhão" a partir de uma simulação (`crate::simular`):
/// - compra = resultado.materiais.total_sem_opcionais();
/// - regas na safra = necessidade_liquida(cenário, ciclo) / (lâmina bruta por rega × eficiência média) –
///   i.e. volume bruto da safra ÷ volume bruto de uma rega cheia (demanda.lamina_bruta_mm);
/// - combustível = regas × resultado.gasolina_l_por_rega;
/// - trocas = regas × nº de canhões no projeto (1 canhão móvel: cada posição é uma mudança);
///   se projeto.fixo_por_posicao, trocas = regas × nº de canhões × 0,2 (só abrir/fechar registro → usar
///   horas_por_troca_registro);
/// - horas_bomba_dia_pico = resultado.horas_por_rega × pico_liquido / (lâmina bruta × eficiência média).
pub fn opcao_canhao(_d: &Dados, _projeto: &Projeto, _r: &Resultado, _pr: &Premissas, _nome: &str) -> Opcao {
    todo!("Codex K")
}

/// Opção "gotejo" a partir de `gotejo::projetar`: compra = materiais.total_sem_opcionais(); reposição;
/// combustível; trocas = trocas_safra × horas_por_troca_registro; horas fixas = área_ha × horas_instalar_recolher.
pub fn opcao_gotejo(_d: &Dados, _r: &crate::gotejo::ResultadoGotejo, _pr: &Premissas, _nome: &str) -> Opcao {
    todo!("Codex K")
}
