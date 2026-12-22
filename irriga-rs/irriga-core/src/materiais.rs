//! Lista de compra (igual a scripts/simulador.py:materiais). Implementado (Claude).
use serde::Serialize;

use crate::config::Config;
use crate::hidraulica::Trecho;
use crate::projeto::Projeto;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub item: String,
    pub quantidade: u32,
    pub preco_unit: f64,
    pub obs: String,
}

impl Item {
    pub fn total(&self) -> f64 {
        self.quantidade as f64 * self.preco_unit
    }
    pub fn opcional(&self) -> bool {
        self.item.contains("opcional")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Materiais {
    pub cano_50_m: f64,
    pub cano_75_m: f64,
    pub itens: Vec<Item>,
}

impl Materiais {
    pub fn total(&self) -> f64 {
        self.itens.iter().map(Item::total).sum()
    }
    pub fn total_sem_opcionais(&self) -> f64 {
        self.itens
            .iter()
            .filter(|i| !i.opcional())
            .map(Item::total)
            .sum()
    }
}

fn item(nome: impl Into<String>, q: u32, p: f64, obs: impl Into<String>) -> Item {
    Item {
        item: nome.into(),
        quantidade: q,
        preco_unit: p,
        obs: obs.into(),
    }
}

pub fn materiais(cfg: &Config, projeto: &Projeto, trechos: &[Trecho]) -> Materiais {
    let l75: f64 = trechos.iter().map(|t| t.l75_m).sum();
    let l50: f64 = trechos.iter().map(|t| t.l_m).sum::<f64>() - l75;
    let exist50 = cfg.movel.cano_50_existente_m;
    let b50 = ((l50 - exist50).max(0.0) / 6.0).ceil() as u32;
    let b75 = (l75 / 6.0).ceil() as u32;
    let n = projeto.canhoes.len() as u32;
    let pr = &cfg.precos;
    let mut itens = Vec::new();
    // canhões a comprar, na ordem em que o modelo aparece
    let mut usados: Vec<(String, u32)> = Vec::new();
    for c in &projeto.canhoes {
        match usados.iter_mut().find(|(m, _)| *m == c.modelo) {
            Some((_, q)) => *q += 1,
            None => usados.push((c.modelo.clone(), 1)),
        }
    }
    for (nome, q) in &usados {
        if let Some(m) = projeto.modelo(nome) {
            let precisa = if projeto.fixo_por_posicao { *q } else { 1 };
            let comprar = precisa.saturating_sub(m.ja_tem);
            if comprar > 0 {
                itens.push(item(
                    format!("Canhão {nome}"),
                    comprar,
                    m.preco,
                    m.fonte.clone(),
                ));
            }
        }
    }
    if projeto.fixo_por_posicao && n > 1 {
        itens.push(item(
            "Tripé para canhão",
            n - 1,
            pr.tripe_canhao,
            "1 por posição (1 já existe – A CONFIRMAR); preço = apoio de eucalipto tratado",
        ));
    }
    let um = u32::from(n > 0);
    itens.extend([
        item(
            "Cano 50 mm rosca (barra 6 m)",
            b50,
            cfg.movel.preco_cano_50_rosca_barra,
            format!("usa os {} m que já existem", exist50 as i64),
        ),
        item(
            "Cano 75 mm PN40 (barra 6 m)",
            b75,
            cfg.tubos.opcoes["75"].preco_pn40,
            "só onde a pressão pede",
        ),
        item(
            "Redução 75→50 mm",
            u32::from(b75 > 0),
            pr.adaptador_rosca,
            "ESTIMATIVA",
        ),
        item(
            "Hidrante (tê 50 + registro + adaptador)",
            n,
            pr.te_50 + pr.registro_esfera_50 + pr.adaptador_rosca,
            "1 por posição · ESTIMATIVA",
        ),
        item(
            "Válvula de pé com crivo 2½\"",
            um,
            pr.valvula_pe_crivo,
            "Mercado Livre 21/12",
        ),
        item("Manômetro 0-10 bar", um, pr.manometro, "ESTIMATIVA"),
        item(
            "Válvula de alívio 2\" (opcional)",
            um,
            pr.valvula_alivio,
            "opcional se fechar registro devagar",
        ),
    ]);
    itens.retain(|i| i.quantidade > 0);
    Materiais {
        cano_50_m: l50,
        cano_75_m: l75,
        itens,
    }
}
