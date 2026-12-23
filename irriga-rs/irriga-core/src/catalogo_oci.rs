//! Leitor de catálogos OpenCADIrrigation (`*.oci.cat`, JSON, licença CC0).
//! Converte aspersores e fitas gotejadoras para os tipos do núcleo.
use std::path::Path;

use serde::Deserialize;

use crate::emissor::{ModeloEmissor, PontoDesempenho, TabelaDesempenho};
use crate::gotejo::EmissorLinear;

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogoOci {
    #[serde(default)]
    pub brand: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub catalog: CatalogoConteudo,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CatalogoConteudo {
    #[serde(default)]
    pub outlets: Vec<Outlet>,
    #[serde(default)]
    pub tapes: Vec<Tape>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Outlet {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub nozzles: Vec<Nozzle>,
    #[serde(default, rename = "inletMm")]
    pub inlet_mm: Option<f64>,
    #[serde(default)]
    pub riser: Option<f64>,
    #[serde(default)]
    pub sup: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Nozzle {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub curve: Curva,
    #[serde(default = "arc_padrao")]
    pub arc: f64,
    #[serde(rename = "minH")]
    pub min_h: f64,
    #[serde(rename = "maxH")]
    pub max_h: f64,
    #[serde(rename = "defH")]
    pub def_h: f64,
}

fn arc_padrao() -> f64 {
    360.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct Curva {
    pub k: f64,
    pub x: f64,
    pub ra: f64,
    pub rb: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tape {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "idMm")]
    pub id_mm: f64,
    pub spacing: f64,
    pub emitter: CurvaEmissor,
    #[serde(rename = "minH")]
    pub min_h: f64,
    #[serde(rename = "maxH")]
    pub max_h: f64,
    #[serde(rename = "inletH")]
    pub inlet_h: f64,
    #[serde(default)]
    pub sup: Option<String>,
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CurvaEmissor {
    pub k: f64,
    pub x: f64,
}

/// Lê um arquivo `*.oci.cat` (JSON).
pub fn ler(caminho: &Path) -> Result<CatalogoOci, String> {
    let txt =
        std::fs::read_to_string(caminho).map_err(|e| format!("{}: {e}", caminho.display()))?;
    serde_json::from_str(&txt).map_err(|e| format!("{}: {e}", caminho.display()))
}

fn fonte(cat: &CatalogoOci) -> String {
    let url = cat
        .sources
        .first()
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| cat.source.clone());
    format!("{} via OpenCADIrrigation (CC0): {}", cat.brand, url)
}

fn vazao_m3h(k: f64, x: f64, h_mca: f64) -> f64 {
    k * h_mca.powf(x) * 3600.0
}

fn raio_m(ra: f64, rb: f64, h_mca: f64) -> f64 {
    ra * h_mca.powf(rb)
}

fn tabela_5_pontos(curva: &Curva, min_h: f64, max_h: f64) -> TabelaDesempenho {
    let mut pontos = Vec::with_capacity(5);
    for i in 0..5 {
        let p = min_h + (max_h - min_h) * (i as f64) / 4.0;
        pontos.push(PontoDesempenho {
            p_mca: p,
            q_m3h: vazao_m3h(curva.k, curva.x, p),
            r_m: raio_m(curva.ra, curva.rb, p),
        });
    }
    TabelaDesempenho { pontos }
}

/// Converte os aspersores/canhões (outlets sprinkler|gun) em modelos de emissor, um por bocal.
pub fn aspersores(cat: &CatalogoOci) -> Vec<ModeloEmissor> {
    let fonte = fonte(cat);
    let mut out = Vec::new();
    for o in &cat.catalog.outlets {
        if o.kind != "sprinkler" && o.kind != "gun" {
            continue;
        }
        for n in &o.nozzles {
            let p = n.def_h;
            let angulo_min = if n.arc >= 360.0 { 360.0 } else { 40.0 };
            out.push(ModeloEmissor {
                nome: format!("{} · {}", o.name, n.name),
                vazao_m3h: vazao_m3h(n.curve.k, n.curve.x, p),
                pressao_nominal_mca: p,
                raio_m: raio_m(n.curve.ra, n.curve.rb, p),
                preco: 0.0,
                ja_tem: 0,
                angulo_min,
                fonte: fonte.clone(),
                tabela: Some(tabela_5_pontos(&n.curve, n.min_h, n.max_h)),
            });
        }
    }
    out
}

/// Converte as fitas gotejadoras em emissores lineares.
pub fn fitas(cat: &CatalogoOci) -> Vec<EmissorLinear> {
    let fonte = fonte(cat);
    cat.catalog
        .tapes
        .iter()
        .map(|t| {
            let p = t.inlet_h;
            // q por metro (L/h/m) = k * H^x * 3.6e6 / spacing
            let vazao_l_h_m = t.emitter.k * p.powf(t.emitter.x) * 3_600_000.0 / t.spacing;
            EmissorLinear {
                nome: t.name.clone(),
                vazao_l_h_m,
                pressao_nominal_mca: p,
                expoente_x: t.emitter.x,
                pressao_min_mca: t.min_h,
                pressao_max_mca: t.max_h,
                d_int_mm: t.id_mm,
                preco_por_m: 0.0,
                vida_safras: 1.0,
                eficiencia: 0.9,
                fonte: fonte.clone(),
            }
        })
        .collect()
}
