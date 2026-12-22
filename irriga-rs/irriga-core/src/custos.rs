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
    /// valor da produção por m² por safra (R$/m²) – usado para cobrar a área deixada SEM irrigação.
    /// 0 = não considera. [INFORMAR] ex.: 45 t/ha × R$ 0,30/kg ≈ R$ 1,35/m²
    #[serde(default)]
    pub valor_producao_r_m2: f64,
    /// fração da produção perdida numa área não irrigada (0–1). [ESTIMATIVA] padrão 0,5
    #[serde(default = "meia")]
    pub perda_sem_irrigar_frac: f64,
    /// horas para mudar UMA linha de aspersores pequenos de lugar (aspersores, hastes e canos). [ESTIMATIVA]
    #[serde(default = "uma_hora")]
    pub horas_por_mudanca_linha: f64,
}

fn uma_hora() -> f64 {
    1.0
}

fn meia() -> f64 {
    0.5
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
            valor_producao_r_m2: 0.0,
            perda_sem_irrigar_frac: 0.5,
            horas_por_mudanca_linha: uma_hora(),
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
    /// área sem irrigação adequada (m²): deixada de fora (`Projeto::fora`) + área com pouca água
    #[serde(default)]
    pub area_nao_irrigada_m2: f64,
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
    /// produção perdida na área não irrigada (R$/safra)
    pub perda_producao_r_safra: f64,
    /// compra + operacional × safras_horizonte
    pub total_horizonte: f64,
    /// total_horizonte / safras_horizonte
    pub por_safra: f64,
    pub horas_bomba_dia_pico: f64,
    pub obs: Vec<String>,
}

/// Contas simples (sem juros): ver campos de `CustoOpcao`. trabalho_h = trocas·horas_por_troca + horas_fixas.
pub fn avaliar(op: &Opcao, pr: &Premissas) -> CustoOpcao {
    let combustivel_r_safra = op.combustivel_l_safra * pr.preco_gasolina_l;
    let trabalho_h_safra = op.trocas_safra * op.horas_por_troca + op.horas_fixas_safra;
    let trabalho_r_safra = trabalho_h_safra * pr.valor_hora_trabalho;
    let perda_producao_r_safra =
        op.area_nao_irrigada_m2 * pr.valor_producao_r_m2 * pr.perda_sem_irrigar_frac;
    let operacional_safra =
        op.reposicao_por_safra + combustivel_r_safra + trabalho_r_safra + perda_producao_r_safra;
    let safras = f64::from(pr.safras_horizonte);
    let total_horizonte = op.compra + operacional_safra * safras;
    CustoOpcao {
        nome: op.nome.clone(),
        compra: op.compra,
        combustivel_r_safra,
        trabalho_h_safra,
        trabalho_r_safra,
        operacional_safra,
        perda_producao_r_safra,
        total_horizonte,
        por_safra: total_horizonte / safras,
        horas_bomba_dia_pico: op.horas_bomba_dia_pico,
        obs: op.obs.clone(),
    }
}

/// Avalia todas e ordena pelo `total_horizonte` crescente (a mais barata primeiro).
pub fn comparar(ops: &[Opcao], pr: &Premissas) -> Vec<CustoOpcao> {
    let mut custos: Vec<_> = ops.iter().map(|op| avaliar(op, pr)).collect();
    custos.sort_by(|a, b| a.total_horizonte.total_cmp(&b.total_horizonte));
    custos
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
pub fn opcao_canhao(
    d: &Dados,
    projeto: &Projeto,
    r: &Resultado,
    pr: &Premissas,
    nome: &str,
) -> Opcao {
    let demanda = &d.demanda;
    let lamina_liquida_por_rega = demanda.lamina_bruta_mm * demanda.eficiencia_media;
    let regas = demanda.necessidade_liquida_mm(&pr.cenario, pr.ciclo_dias_silagem)
        / lamina_liquida_por_rega;
    let pico = demanda.pico_liquido_mm_dia(&pr.cenario, pr.ciclo_dias_silagem);
    let (trocas_por_posicao, horas_por_troca) = if projeto.fixo_por_posicao {
        (0.2, pr.horas_por_troca_registro)
    } else {
        (1.0, pr.horas_por_troca_canhao)
    };

    let pressao_minima = d.cfg.movel.pressao_minima_aceita_mca;
    let abaixo_da_pressao = r
        .canhoes
        .iter()
        .filter(|c| c.p_mca < pressao_minima)
        .count();
    let mut obs = Vec::new();
    if abaixo_da_pressao > 0 {
        obs.push(format!(
            "{abaixo_da_pressao} de {} posições operam abaixo da pressão mínima de {pressao_minima:.2} mca.",
            r.canhoes.len()
        ));
    }

    obs.push(format!(
        "Uniformidade {:.0} %, área com pouca água {:.0} %, rotação do motor {:.0} %.",
        r.metricas.cuc * 100.0,
        r.metricas.seca * 100.0,
        projeto.rotacao * 100.0
    ));
    Opcao {
        // área deixada de fora + área com pouca água (< ½ da média), que também perde produção
        area_nao_irrigada_m2: (d.grade.n_dentro() as f64 - r.area_irrigada_m2).max(0.0)
            + r.metricas.seca * r.area_irrigada_m2,
        nome: nome.into(),
        compra: r.materiais.total_sem_opcionais(),
        reposicao_por_safra: 0.0,
        combustivel_l_safra: regas * r.gasolina_l_por_rega,
        trocas_safra: regas * projeto.canhoes.len() as f64 * trocas_por_posicao,
        horas_por_troca,
        horas_fixas_safra: 0.0,
        horas_bomba_dia_pico: r.horas_por_rega * pico / lamina_liquida_por_rega,
        obs,
    }
}

/// Opção "gotejo" a partir de `gotejo::projetar`: compra = materiais.total_sem_opcionais().
/// Usa a reposição, o combustível e o número de trocas do projeto de gotejo. Cada troca usa
/// horas_por_troca_registro e as horas fixas são área_ha × horas_instalar_recolher_fita_por_ha.
pub fn opcao_gotejo(
    d: &Dados,
    r: &crate::gotejo::ResultadoGotejo,
    pr: &Premissas,
    nome: &str,
) -> Opcao {
    Opcao {
        nome: nome.into(),
        compra: r.materiais.total_sem_opcionais(),
        reposicao_por_safra: r.reposicao_por_safra,
        combustivel_l_safra: r.combustivel_l_safra,
        trocas_safra: r.trocas_safra,
        horas_por_troca: pr.horas_por_troca_registro,
        horas_fixas_safra: d.geo.lavoura.area() / 10_000.0 * pr.horas_instalar_recolher_fita_por_ha,
        horas_bomba_dia_pico: r.horas_dia_pico,
        obs: r.avisos.clone(),
        area_nao_irrigada_m2: 0.0,
    }
}
