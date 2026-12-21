//! Gotejamento / mangueira perfurada em BAIXA PRESSÃO, com setores e bomba desacelerada.
//!
//! DONO: Codex G. Contrato (assinaturas e tipos públicos) definido por Claude; testes em tests/gotejo.rs.
//! Ideia (do produtor): trabalhar com pressão baixa e em setores, com o motor desacelerado – a potência cai
//! com o cubo da rotação. Cada setor tem a vazão que a bomba dá numa rotação baixa; vira-se 1–2 registros
//! por dia. Tudo que não tiver fonte é [ESTIMATIVA] e vem do config.yaml (catalogo_gotejo, custos,
//! precos_baixa_pressao).
use serde::{Deserialize, Serialize};

use crate::geo::{Poligono, Pt};
use crate::materiais::Materiais;
use crate::Dados;

/// Emissor linear: fita gotejadora ou mangueira microperfurada. q = q_nom·(P/P_nom)^x por metro.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EmissorLinear {
    pub nome: String,
    /// vazão por metro de linha na pressão nominal (L/h/m)
    pub vazao_l_h_m: f64,
    pub pressao_nominal_mca: f64,
    pub expoente_x: f64,
    pub pressao_min_mca: f64,
    pub pressao_max_mca: f64,
    pub d_int_mm: f64,
    pub preco_por_m: f64,
    /// quantas safras dura (fita fina ≈ 1–3)
    pub vida_safras: f64,
    /// eficiência de aplicação (fração)
    pub eficiencia: f64,
    #[serde(default)]
    pub fonte: String,
}

impl EmissorLinear {
    /// Vazão por metro (L/h/m) na pressão P: q_nom·(P/P_nom)^x (P ≤ 0 → 0).
    pub fn vazao_na_pressao(&self, _p_mca: f64) -> f64 {
        todo!("Codex G")
    }
}

/// Opções do projeto de gotejo (a GUI/CLI preenche; padrões em `OpcoesGotejo::padrao`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpcoesGotejo {
    pub emissor: EmissorLinear,
    /// distância entre linhas de fita (m). Milho 0,8 m entre fileiras → 1,6 m = 1 fita a cada 2 fileiras
    pub espacamento_linhas_m: f64,
    /// direção das linhas (graus, 0 = leste, anti-horário). Padrão: a que dá MENOS linhas (≈ maior eixo)
    pub azimute_graus: Option<f64>,
    /// diâmetro interno do cano principal (mm) – 47 = 50 mm que já existe
    pub d_principal_mm: f64,
    /// rotação relativa máxima que o produtor aceita (1,0 = acelerador no máximo)
    pub rotacao_max: f64,
    /// horas de bomba por dia, no máximo (tanque/autonomia, rotina da família)
    pub horas_max_dia: f64,
    pub ciclo_dias: u32,
    /// "otimista" | "pessimista"
    pub cenario: String,
}

impl OpcoesGotejo {
    /// Padrões: 1º emissor do catálogo, 1,6 m, azimute automático, 47 mm, rotação ≤ 0,75, 8 h/dia,
    /// ciclo e cenário de `cfg.custos` (100 d, "pessimista" se ausente).
    pub fn padrao(d: &Dados) -> Self {
        let custos = d.cfg.custos.clone().unwrap_or_default();
        OpcoesGotejo {
            emissor: d.cfg.catalogo_gotejo.first().cloned().expect("config sem catalogo_gotejo"),
            espacamento_linhas_m: 1.6,
            azimute_graus: None,
            d_principal_mm: d.cfg.d_int("50"),
            rotacao_max: 0.75,
            horas_max_dia: 8.0,
            ciclo_dias: custos.ciclo_dias_silagem,
            cenario: custos.cenario,
        }
    }
}

/// Um trecho de linha (fita) dentro da lavoura.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LinhaGotejo {
    pub a: Pt,
    pub b: Pt,
    pub comprimento_m: f64,
}

/// Linhas paralelas com `espacamento` (m) na direção `azimute_graus`, recortadas pelo polígono.
/// Linhas nos offsets k·esp + esp/2 (a 1ª linha fica a meio espaçamento da borda). Polígono côncavo:
/// uma reta pode gerar vários trechos (pares de interseções ordenadas). Trechos < 1 m são descartados.
/// Ordem: por offset crescente, e dentro do mesmo offset ao longo da direção.
pub fn tracar_linhas(_lavoura: &Poligono, _espacamento_m: f64, _azimute_graus: f64) -> Vec<LinhaGotejo> {
    todo!("Codex G")
}

/// Azimute (0..180, passo 5°) que minimiza o NÚMERO de trechos e, no empate, o comprimento total.
pub fn melhor_azimute(_lavoura: &Poligono, _espacamento_m: f64) -> f64 {
    todo!("Codex G")
}

/// Fator de Christiansen F para N saídas igualmente espaçadas, 1ª saída a um espaçamento do início:
/// F = 1/(m+1) + 1/(2N) + √(m−1)/(6N²), m = 1,852. N ≥ 1.
pub fn fator_christiansen(_n_saidas: usize) -> f64 {
    todo!("Codex G")
}

/// Perda de carga (mca) numa linha lateral de comprimento L com vazão distribuída q (L/h/m), entrada numa
/// ponta: Hazen-Williams com a vazão de entrada (q·L) × F(N), N = L/0,2 (saídas a cada 20 cm, mín. 1).
/// C = 140 (PE/PVC liso).
pub fn perda_lateral_mca(_comprimento_m: f64, _d_int_mm: f64, _vazao_l_h_m: f64) -> f64 {
    todo!("Codex G")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Setor {
    /// índices em `ResultadoGotejo::linhas`
    pub linhas: Vec<usize>,
    pub comprimento_m: f64,
    pub vazao_m3h: f64,
    /// ponto de entrada do setor (média dos inícios das linhas) – onde fica o registro
    pub entrada: Pt,
    pub area_m2: f64,
}

/// Agrupa linhas CONSECUTIVAS (na ordem de `tracar_linhas`) em setores com vazão ≤ `vazao_max_m3h`, gulosamente;
/// equilibra depois: n = nº de setores do guloso, e redistribui para que os setores tenham comprimentos o mais
/// iguais possível (sem quebrar a ordem). Uma linha sozinha acima do máximo vira um setor só dela.
/// area_m2 = comprimento × espaçamento.
pub fn setorizar(_linhas: &[LinhaGotejo], _vazao_por_m_m3h: f64, _vazao_max_m3h: f64, _espacamento_m: f64) -> Vec<Setor> {
    todo!("Codex G")
}

#[derive(Debug, Clone, Serialize)]
pub struct HidSetor {
    /// pressão na entrada das linhas (mca)
    pub p_entrada_mca: f64,
    /// altura que a bomba precisa dar (mca): sucção + desnível + perdas no principal ×1,10 + filtro + p_entrada
    pub h_bomba_mca: f64,
    pub vazao_m3h: f64,
    /// rotação relativa necessária (hidraulica::rotacao_para); > rotacao_max → setor grande demais
    pub rotacao: f64,
    pub potencia_eixo_kw: f64,
    pub combustivel_l_h: f64,
    /// uniformidade de emissão estimada: (q(P_entrada − perda_lateral_da_maior_linha)/q(P_entrada)) × 0,95
    pub uniformidade: f64,
    /// horas de rega por safra neste setor
    pub horas_safra: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoGotejo {
    pub azimute_graus: f64,
    pub linhas: Vec<LinhaGotejo>,
    pub setores: Vec<Setor>,
    pub hid: Vec<HidSetor>,
    pub comprimento_total_m: f64,
    /// lâmina BRUTA da safra (mm) = necessidade líquida / eficiência do emissor
    pub lamina_bruta_safra_mm: f64,
    /// horas de bomba por dia no pico (soma dos setores para repor o pico líquido / eficiência)
    pub horas_dia_pico: f64,
    pub combustivel_l_safra: f64,
    /// registros a virar por dia no pico (≈ nº de setores regados por dia)
    pub trocas_dia_pico: f64,
    pub trocas_safra: f64,
    pub materiais: Materiais,
    /// compra da fita a cada `vida_safras` (R$/safra)
    pub reposicao_por_safra: f64,
    pub avisos: Vec<String>,
}

/// Projeto completo de gotejo para a lavoura, com a bomba em `bomba` (margem do córrego):
/// 1. linhas (azimute de `op` ou `melhor_azimute`); 2. vazão máxima por setor = maior Q que a bomba dá com
///    rotação ≤ op.rotacao_max vencendo o pior setor (iterar: começar com Q da curva em rotacao_max na altura
///    estimada e reduzir 5 % até todos os setores ficarem com rotação ≤ rotacao_max; mínimo 1 linha/setor);
/// 3. hidráulica por setor: principal = distância bomba→entrada × folga_desenho em `d_principal_mm`;
///    desnível = dem.cota(entrada) − (dem.cota(bomba) − 0,5); p_entrada = P_nominal + 0,5·perda_lateral da maior
///    linha (média ≈ nominal); filtro = custos.filtro_perda_mca; potência com rendimento base; consumo
///    `hidraulica::consumo_l_h`;
/// 4. tempo: volume bruto do setor na safra = área·lâmina_bruta/1000 → horas = volume / vazão;
///    horas_dia_pico = Σ (área·pico_liquido/eficiência/1000)/vazão; aviso se > horas_max_dia;
/// 5. materiais (mesmo formato de `materiais::Materiais`, preços de cfg.precos_baixa_pressao/precos):
///    fita em rolos de 2000 m (sobra de rolo conta); conector por linha; filtro de disco; tê+registro por setor;
///    cano principal 50 mm além dos `movel.cano_50_existente_m` (barras de 6 m, árvore bomba→entradas como na
///    rede dos canhões: soma das distâncias da MST × folga); válvula de pé; manômetro.
/// Erros: catálogo vazio, polígono sem linhas, bomba incapaz mesmo com 1 linha por setor.
pub fn projetar(_d: &Dados, _bomba: Pt, _op: &OpcoesGotejo) -> Result<ResultadoGotejo, String> {
    todo!("Codex G")
}
