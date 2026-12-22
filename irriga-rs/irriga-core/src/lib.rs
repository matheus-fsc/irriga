//! irriga-core – núcleo de cálculo do irriga (Rust puro, sem GDAL/EPANET).
//!
//! Contrato entre os módulos (quem implementa):
//! - `config`, `geo`, `projeto`, `materiais`, `simular` (este arquivo) – Claude
//! - `hidraulica` – Codex A; `lamina` – Codex B; `emissor` (tabelas) – Codex D
//!
//! Referência numérica: implementação Python em `scripts/` → casos em `testes/casos/*.json`
//! (gerados por `scripts/exportar_casos_teste.py`). Cada valor do config tem origem marcada no YAML.
pub mod aspersao;
pub mod catalogo_oci;
pub mod config;
pub mod custos;
pub mod emissor;
pub mod geo;
pub mod gotejo;
pub mod gravidade;
pub mod hidraulica;
pub mod lamina;
pub mod materiais;
pub mod projeto;

use serde::{Deserialize, Serialize};
use std::path::Path;

pub use config::Config;
pub use geo::{Dem, Geo, Grade};
pub use hidraulica::Rede;
pub use lamina::{Intensidade, Mapa, Metricas};
pub use materiais::Materiais;
pub use projeto::{Canhao, Projeto};

/// Demanda da cultura já resolvida pela etapa de clima (testes/dados/demanda.json).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Demanda {
    pub turno_rega_dias: f64,
    pub etc_projeto_mm_dia: f64,
    pub eficiencia_media: f64,
    pub lamina_bruta_mm: f64,
    /// fases da cultura por cenário ("otimista", "pessimista") – ver testes/dados/demanda.json
    #[serde(default)]
    pub fases: std::collections::BTreeMap<String, Vec<Fase>>,
}

/// Uma fase da cultura (FAO-56) com consumo e chuva efetiva médios.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fase {
    pub fase: String,
    pub dias: u32,
    pub etc_mm_dia: f64,
    pub chuva_ef_mm_dia: f64,
}

impl Demanda {
    /// Lâmina LÍQUIDA a repor na safra (mm), somando max(0, etc − chuva) dia a dia até `ciclo_dias`
    /// (ex.: ~100 dias para silagem, que é colhida antes da maturação). Cenário ausente → 0.
    pub fn necessidade_liquida_mm(&self, cenario: &str, ciclo_dias: u32) -> f64 {
        let mut resto = ciclo_dias;
        let mut total = 0.0;
        for f in self.fases.get(cenario).into_iter().flatten() {
            let d = f.dias.min(resto);
            total += (f.etc_mm_dia - f.chuva_ef_mm_dia).max(0.0) * d as f64;
            resto -= d;
            if resto == 0 {
                break;
            }
        }
        total
    }
    /// Pico de necessidade líquida diária (mm/dia) até `ciclo_dias` – dimensiona a vazão e as horas/dia.
    pub fn pico_liquido_mm_dia(&self, cenario: &str, ciclo_dias: u32) -> f64 {
        let mut resto = ciclo_dias;
        let mut pico: f64 = 0.0;
        for f in self.fases.get(cenario).into_iter().flatten() {
            if resto == 0 {
                break;
            }
            pico = pico.max(f.etc_mm_dia - f.chuva_ef_mm_dia);
            resto -= f.dias.min(resto);
        }
        pico.max(0.0)
    }
}

/// Pacote de dados do sítio (pasta com config.json, geo.json, dem.json, demanda.json).
#[derive(Debug, Clone)]
pub struct Dados {
    pub cfg: Config,
    pub geo: Geo,
    pub dem: Dem,
    pub demanda: Demanda,
    pub grade: Grade,
}

fn ler<T: for<'a> Deserialize<'a>>(p: &Path) -> Result<T, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&t).map_err(|e| format!("{}: {e}", p.display()))
}

impl Dados {
    pub const MARGEM_GRADE_M: f64 = 40.0;

    /// Grade com a máscara da área IRRIGADA do projeto (lavoura menos `projeto.fora`).
    pub fn grade_do_projeto(&self, projeto: &Projeto) -> std::borrow::Cow<'_, Grade> {
        if projeto.fora.is_empty() {
            return std::borrow::Cow::Borrowed(&self.grade);
        }
        let mut g = self.grade.clone();
        for j in 0..g.ny {
            for i in 0..g.nx {
                let k = j * g.nx + i;
                if g.dentro[k] && projeto.esta_fora(g.x0 + i as f64, g.y0 + j as f64) {
                    g.dentro[k] = false;
                }
            }
        }
        std::borrow::Cow::Owned(g)
    }

    pub fn carregar(pasta: impl AsRef<Path>) -> Result<Self, String> {
        let p = pasta.as_ref();
        let cfg = Config::carregar(p.join("config.json"))?;
        let geo: Geo = ler(&p.join("geo.json"))?;
        let dem: Dem = ler(&p.join("dem.json"))?;
        let demanda: Demanda = ler(&p.join("demanda.json"))?;
        let grade = Grade::da_lavoura(&geo.lavoura, Self::MARGEM_GRADE_M);
        Ok(Dados {
            cfg,
            geo,
            dem,
            demanda,
            grade,
        })
    }
}

/// Resultado por canhão (mesma ordem do projeto).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResultadoCanhao {
    pub q_m3h: f64,
    pub h_mca: f64,
    pub p_mca: f64,
    pub r_m: f64,
    pub setor_ini: f64,
    pub setor_larg: f64,
    /// horas de rega nesta posição, por rega
    pub t_h: f64,
    pub intensidade: Intensidade,
    /// "ok" | "atenção" | "escoamento" frente à VIB base do solo
    pub risco_escoamento: &'static str,
}

#[derive(Debug, Clone)]
pub struct Resultado {
    /// área efetivamente irrigada (m², células de 1 m dentro da lavoura e fora de `projeto.fora`)
    pub area_irrigada_m2: f64,
    pub rede: Rede,
    pub canhoes: Vec<ResultadoCanhao>,
    /// lâmina por rega (mm) já escalada para a lâmina bruta do projeto
    pub mapa: Mapa,
    pub metricas: Metricas,
    pub horas_por_rega: f64,
    pub gasolina_l_por_rega: f64,
    pub materiais: Materiais,
}

/// Simulação completa (igual a scripts/simulador.py:simular + materiais).
pub fn simular(d: &Dados, projeto: &Projeto, vento: bool) -> Resultado {
    let cfg = &d.cfg;
    let rede = hidraulica::rede_arvore(cfg, &d.dem, projeto);
    let grade = d.grade_do_projeto(projeto);
    let grade: &Grade = &grade;
    let mut mapa = Mapa::zeros(grade);
    let v = vento.then_some(lamina::Vento {
        para_onde_graus: 225.0,
        desloc_frac_raio: cfg.layout.vento_desloc_frac_raio,
    });
    let mut setores = Vec::with_capacity(projeto.canhoes.len());
    let mut tempos = Vec::with_capacity(projeto.canhoes.len());
    for (c, h) in projeto.canhoes.iter().zip(&rede.canhoes) {
        let angmin = projeto
            .modelo(&c.modelo)
            .map(|m| m.angulo_min)
            .unwrap_or(180.0);
        let (ini, larg) = if c.setor_auto {
            lamina::setor_auto(
                &d.geo.lavoura,
                geo::round_py(c.x * 2.0) as i64,
                geo::round_py(c.y * 2.0) as i64,
                geo::round_py(h.r_m * 2.0) as i64,
                angmin,
            )
        } else {
            (c.ini, c.larg)
        };
        setores.push((ini, larg));
        tempos.push(lamina::carimbo(
            &mut mapa, grade, c.x, c.y, h.r_m, h.q_m3h, ini, larg, v,
        ));
    }
    let (soma, n) = mapa
        .valores
        .iter()
        .zip(&grade.dentro)
        .filter(|(_, dd)| **dd)
        .fold((0.0, 0usize), |(s, n), (val, _)| (s + val, n + 1));
    let media = if n > 0 { soma / n as f64 } else { 0.0 };
    let esc = if media > 0.0 {
        d.demanda.lamina_bruta_mm / media
    } else {
        0.0
    };
    for val in &mut mapa.valores {
        *val *= esc;
    }
    let metricas = lamina::metricas(&mapa, grade);
    let vib = cfg.solo.vib_mm_h.base.unwrap_or(15.0);
    let rend = cfg.bomba.rendimento.base.unwrap_or(0.5);
    let consumo = cfg.bomba.consumo_l_kwh.media();
    let mut canhoes = Vec::with_capacity(projeto.canhoes.len());
    let (mut horas, mut gas) = (0.0, 0.0);
    for ((h, (ini, larg)), t) in rede.canhoes.iter().zip(&setores).zip(&tempos) {
        let t_h = if esc > 0.0 { t * esc / 1000.0 } else { 0.0 };
        let i = lamina::intensidade(h.q_m3h, h.r_m, *larg);
        horas += t_h;
        gas += hidraulica::potencia_eixo_kw(h.q_m3h, h.h_mca, rend) * t_h * consumo;
        canhoes.push(ResultadoCanhao {
            q_m3h: h.q_m3h,
            h_mca: h.h_mca,
            p_mca: h.p_mca,
            r_m: h.r_m,
            setor_ini: *ini,
            setor_larg: *larg,
            t_h,
            intensidade: i,
            risco_escoamento: lamina::risco_escoamento(&i, vib),
        });
    }
    let materiais = materiais::materiais(cfg, projeto, &rede.trechos);
    let area_irrigada_m2 = grade.n_dentro() as f64 * grade.passo * grade.passo;
    Resultado {
        area_irrigada_m2,
        rede,
        canhoes,
        mapa,
        metricas,
        horas_por_rega: horas,
        gasolina_l_por_rega: gas,
        materiais,
    }
}
