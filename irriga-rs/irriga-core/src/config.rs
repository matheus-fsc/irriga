//! Configuração (espelho de `config.yaml`, exportado como `testes/dados/config.json`).
//! Só os campos que o núcleo usa; o resto do JSON é ignorado.
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

use crate::emissor::ModeloEmissor;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub tubos: Tubos,
    pub bomba: Bomba,
    pub succao: Succao,
    pub relevo: Relevo,
    #[serde(rename = "aspersor_A")]
    pub aspersor_a: AspersorA,
    /// aspersores pequenos (só a altura da haste é usada)
    #[serde(rename = "aspersor_B", default)]
    pub aspersor_b: AspersorB,
    pub layout: Layout,
    pub movel: Movel,
    pub precos: Precos,
    pub solo: Solo,
    pub catalogo_canhoes: Vec<ModeloEmissor>,
    #[serde(default)]
    pub catalogo_gotejo: Vec<crate::gotejo::EmissorLinear>,
    /// preços de itens de baixa pressão (chave → R$), ver config.yaml
    #[serde(default)]
    pub precos_baixa_pressao: HashMap<String, f64>,
    #[serde(default)]
    pub custos: Option<crate::custos::Premissas>,
    /// direção das fileiras (graus, 0 = leste, anti-horário); a fita de gotejo segue a fileira
    #[serde(default)]
    pub direcao_plantio_graus: Option<f64>,
    #[serde(default)]
    pub cultura: Option<Cultura>,
    /// modo gravidade (mangueira da captação alta → reservatório escavado → fita); ver config.yaml
    #[serde(default)]
    pub gravidade: Option<CfgGravidade>,
}

/// Seção `gravidade` do config.yaml (preços e hipóteses do reservatório escavado com lona).
#[derive(Debug, Clone, Deserialize)]
pub struct CfgGravidade {
    pub ponta_mangueira_utm: [f64; 2],
    pub vazao_medida_m3h: f64,
    /// [comprimento m, diâmetro interno mm] de cada trecho da adutora existente
    pub adutora_trechos: Vec<[f64; 2]>,
    pub d_int_mangueira_mm: f64,
    pub preco_mangueira_1pol_100m: f64,
    pub preco_lona_m2: f64,
    pub talude_h_v: f64,
    pub borda_livre_m: f64,
    pub fundo_morto_m: f64,
    pub ancoragem_m: f64,
    pub retro_r_h: f64,
    pub retro_m3_h: f64,
    pub retro_horas_min: f64,
    pub escavacao_manual_m3_dia: f64,
    pub saida_reservatorio: f64,
    pub folga_volume: f64,
}

/// Só o que o Rust usa da seção `cultura` do config.yaml.
#[derive(Debug, Clone, Deserialize)]
pub struct Cultura {
    /// espaçamento entre fileiras do milho (m) – 0,80 informado
    pub espacamento_linhas_m: f64,
}

impl Config {
    /// Espaçamento entre fileiras do plantio (m); 0,80 se o config não informar.
    pub fn espacamento_fileiras_m(&self) -> f64 {
        self.cultura
            .as_ref()
            .map_or(0.8, |c| c.espacamento_linhas_m)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tubos {
    #[serde(rename = "C_hazen")]
    pub c_hazen: f64,
    /// chave = diâmetro nominal ("50", "75", "100")
    pub opcoes: HashMap<String, OpcaoTubo>,
    pub folga_desenho: f64,
    #[serde(default)]
    pub existentes: HashMap<String, f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OpcaoTubo {
    pub d_int_mm: f64,
    pub preco_pn40: f64,
    pub preco_pn60: f64,
    pub preco_pn80: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cenarios {
    #[serde(default)]
    pub pessimista: Option<f64>,
    #[serde(default)]
    pub base: Option<f64>,
    #[serde(default)]
    pub otimista: Option<f64>,
}

impl Cenarios {
    /// Média dos valores presentes (é o que o Python usa para consumo e eficiência).
    pub fn media(&self) -> f64 {
        let v: Vec<f64> = [self.pessimista, self.base, self.otimista]
            .into_iter()
            .flatten()
            .collect();
        v.iter().sum::<f64>() / v.len() as f64
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bomba {
    #[serde(rename = "H0_mca")]
    pub h0_mca: f64,
    #[serde(rename = "Qmax_m3h")]
    pub qmax_m3h: f64,
    pub rendimento: Cenarios,
    pub potencia_motor_cv: f64,
    pub perda_altitude_por_300m: f64,
    pub fator_continuo: f64,
    #[serde(default, rename = "consumo_medido_L_h")]
    pub consumo_medido_l_h: Option<f64>,
    #[serde(rename = "consumo_L_kWh")]
    pub consumo_l_kwh: Cenarios,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Succao {
    pub diametro_mm: f64,
    pub comprimento_m: f64,
    #[serde(rename = "K_valvula_pe_crivo")]
    pub k_valvula_pe_crivo: f64,
    #[serde(rename = "K_curvas")]
    pub k_curvas: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Relevo {
    pub altura_succao_m: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AspersorA {
    pub altura_tubo_subida_m: f64,
    #[serde(default = "exp_padrao")]
    pub expoente_raio_pressao: f64,
}
fn exp_padrao() -> f64 {
    0.3
}

#[derive(Debug, Clone, Deserialize)]
pub struct AspersorB {
    /// haste acima do milho (m)
    pub altura_tubo_subida_m: f64,
}

impl Default for AspersorB {
    fn default() -> Self {
        AspersorB {
            altura_tubo_subida_m: 2.5,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Layout {
    pub vento_desloc_frac_raio: f64,
    /// espaçamento entre posições em fração do DIÂMETRO molhado [ENUNCIADO 55–65 %]
    #[serde(default)]
    pub espacamento_frac_diametro: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Movel {
    pub cano_50_existente_m: f64,
    pub pressao_minima_aceita_mca: f64,
    pub preco_cano_50_rosca_barra: f64,
    pub pressao_alvo_linha_fixa_mca: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Precos {
    pub registro_esfera_75: f64,
    pub te_50: f64,
    pub registro_esfera_50: f64,
    pub adaptador_rosca: f64,
    pub valvula_pe_crivo: f64,
    pub manometro: f64,
    pub valvula_alivio: f64,
    pub tripe_canhao: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Solo {
    pub vib_mm_h: Cenarios,
}

impl Config {
    pub fn carregar(caminho: impl AsRef<Path>) -> Result<Self, String> {
        let txt = std::fs::read_to_string(caminho.as_ref())
            .map_err(|e| format!("{}: {e}", caminho.as_ref().display()))?;
        serde_json::from_str(&txt).map_err(|e| format!("config.json: {e}"))
    }
    /// Diâmetro interno (mm) de uma opção de tubo ("50", "75", "100").
    pub fn d_int(&self, nominal: &str) -> f64 {
        self.tubos.opcoes[nominal].d_int_mm
    }
}
