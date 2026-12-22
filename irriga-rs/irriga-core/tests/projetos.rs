//! Teste de ponta a ponta: simular() + materiais contra scripts/simulador.py (integra A + B + Claude).
mod comum;
use comum::*;

#[test]
fn projetos_completos() {
    let d = dados();
    for c in caso("projetos.json")["casos"].as_array().unwrap() {
        let nome = c["nome"].as_str().unwrap();
        let proj: irriga_core::Projeto = serde_json::from_value(c["projeto"].clone()).unwrap();
        let r = irriga_core::simular(&d, &proj, c["vento"].as_bool().unwrap());
        let e = &c["esperado"];
        for (k, (rc, x)) in r
            .canhoes
            .iter()
            .zip(e["canhoes"].as_array().unwrap())
            .enumerate()
        {
            let q = format!("{nome}: canhão {}", k + 1);
            perto(rc.setor_ini, f(&x["setor_ini"]), 1e-9, &format!("{q} ini"));
            perto(
                rc.setor_larg,
                f(&x["setor_larg"]),
                1e-9,
                &format!("{q} larg"),
            );
            perto(rc.t_h, f(&x["t_h"]), 0.02, &format!("{q} t_h"));
        }
        let m = &e["metricas"];
        perto(r.metricas.cuc, f(&m["cuc"]), 0.005, &format!("{nome}: CUC"));
        perto(r.metricas.du, f(&m["du"]), 0.005, &format!("{nome}: DU"));
        perto(
            r.metricas.seca,
            f(&m["seca"]),
            0.005,
            &format!("{nome}: seca"),
        );
        perto(
            r.metricas.fora,
            f(&m["fora"]),
            0.005,
            &format!("{nome}: fora"),
        );
        perto(
            r.materiais.cano_50_m,
            f(&e["cano_50_m"]),
            0.05,
            &format!("{nome}: cano 50"),
        );
        perto(
            r.materiais.cano_75_m,
            f(&e["cano_75_m"]),
            0.05,
            &format!("{nome}: cano 75"),
        );
        let em = e["materiais"].as_array().unwrap();
        assert_eq!(r.materiais.itens.len(), em.len(), "{nome}: nº de itens");
        for (i, x) in r.materiais.itens.iter().zip(em) {
            assert_eq!(i.item, x["item"].as_str().unwrap(), "{nome}: item");
            assert_eq!(
                i.quantidade as u64,
                x["quantidade"].as_u64().unwrap(),
                "{nome}: qtd {}",
                i.item
            );
            perto(
                i.preco_unit,
                f(&x["preco_unit"]),
                1e-9,
                &format!("{nome}: preço {}", i.item),
            );
        }
        perto(
            r.materiais.total_sem_opcionais(),
            f(&e["total_sem_opcionais_R"]),
            1e-6,
            &format!("{nome}: total"),
        );
    }
}

#[test]
fn projeto_vazio() {
    let d = dados();
    let p: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["vazio"]["projeto"].clone()).unwrap();
    let r = irriga_core::simular(&d, &p, false);
    assert_eq!((r.metricas.cuc, r.metricas.seca), (0.0, 1.0));
    assert!(r.materiais.itens.is_empty());
}

#[test]
fn projeto_ida_e_volta_json() {
    let c = caso("projetos.json");
    let p: irriga_core::Projeto = serde_json::from_value(c["casos"][0]["projeto"].clone()).unwrap();
    let v = serde_json::to_value(&p).unwrap();
    let p2: irriga_core::Projeto = serde_json::from_value(v).unwrap();
    assert_eq!(p.canhoes.len(), p2.canhoes.len());
    assert_eq!(p.catalogo, p2.catalogo);
}
