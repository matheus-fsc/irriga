//! Testes da hidráulica (Codex A) contra scripts/comum.py.
mod comum;
use comum::*;
use irriga_core::hidraulica as h;

#[test]
fn hazen_williams() {
    for c in caso("hidraulica.json")["hazen_williams"]
        .as_array()
        .unwrap()
    {
        let j = h::hazen_williams_j(f(&c["Q_m3h"]), f(&c["d_mm"]), f(&c["C"]));
        perto(j, f(&c["J_m_m"]), f(&c["J_m_m"]) * 1e-9, "J");
    }
}

#[test]
fn velocidade_simples() {
    // 18 m³/h em 71 mm → 1,2629 m/s
    perto(
        h::velocidade(18.0, 71.0),
        18.0 / 3600.0 / (std::f64::consts::PI * 0.071f64.powi(2) / 4.0),
        1e-12,
        "v",
    );
}

#[test]
fn succao_e_bomba() {
    let d = dados();
    let k = caso("hidraulica.json");
    for c in k["perdas_succao"].as_array().unwrap() {
        perto(
            h::perdas_succao(&d.cfg, f(&c["Q_m3h"])),
            f(&c["perdas_mca"]),
            1e-6,
            "sucção",
        );
    }
    for c in k["curva_bomba"].as_array().unwrap() {
        perto(
            h::curva_bomba(&d.cfg, f(&c["Q_m3h"])),
            f(&c["H_mca"]),
            1e-9,
            "curva",
        );
    }
}

#[test]
fn ponto_de_operacao() {
    let d = dados();
    for c in caso("hidraulica.json")["ponto_operacao"]
        .as_array()
        .unwrap()
    {
        let tr: Vec<(f64, f64)> = c["trechos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (f(&t[0]), f(&t[1])))
            .collect();
        let p = h::ponto_operacao(&d.cfg, f(&c["K"]), f(&c["desnivel_m"]), &tr);
        perto(p.q_m3h, f(&c["Q_m3h"]), 0.01, "Q");
        perto(p.h_mca, f(&c["H_mca"]), 0.05, "H");
        perto(p.p_mca, f(&c["P_mca"]), 0.05, "P");
        perto(p.perdas_mca, f(&c["perdas_mca"]), 0.05, "perdas");
    }
}

#[test]
fn rede_dos_projetos() {
    let d = dados();
    for c in caso("projetos.json")["casos"].as_array().unwrap() {
        let nome = c["nome"].as_str().unwrap();
        let proj: irriga_core::Projeto = serde_json::from_value(c["projeto"].clone()).unwrap();
        let r = h::rede_arvore(&d.cfg, &d.dem, &proj);
        let e = &c["esperado"];
        let et = e["trechos"].as_array().unwrap();
        assert_eq!(r.trechos.len(), et.len(), "{nome}: nº de trechos");
        for (t, x) in r.trechos.iter().zip(et) {
            assert_eq!(
                (t.i, t.j),
                (
                    x["i"].as_u64().unwrap() as usize,
                    x["j"].as_u64().unwrap() as usize
                ),
                "{nome}: árvore"
            );
            perto(
                t.l_m,
                f(&x["L_m"]),
                0.01,
                &format!("{nome}: L trecho {}", t.j),
            );
            perto(
                t.l75_m,
                f(&x["L75_m"]),
                0.01,
                &format!("{nome}: L75 trecho {}", t.j),
            );
        }
        for (k, (hc, x)) in r
            .canhoes
            .iter()
            .zip(e["canhoes"].as_array().unwrap())
            .enumerate()
        {
            perto(
                hc.p_mca,
                f(&x["P_mca"]),
                0.05,
                &format!("{nome}: P canhão {}", k + 1),
            );
            perto(
                hc.q_m3h,
                f(&x["Q_m3h"]),
                0.02,
                &format!("{nome}: Q canhão {}", k + 1),
            );
            perto(
                hc.h_mca,
                f(&x["H_mca"]),
                0.05,
                &format!("{nome}: H canhão {}", k + 1),
            );
            perto(
                hc.r_m,
                f(&x["R_m"]),
                0.05,
                &format!("{nome}: R canhão {}", k + 1),
            );
        }
    }
}

#[test]
fn rede_vazia() {
    let d = dados();
    let mut p: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["vazio"]["projeto"].clone()).unwrap();
    p.canhoes.clear();
    let r = h::rede_arvore(&d.cfg, &d.dem, &p);
    assert_eq!(r.pontos.len(), 1);
    assert!(r.trechos.is_empty() && r.canhoes.is_empty());
}

#[test]
fn rotacao_leis_de_afinidade() {
    let d = dados();
    for q in [0.0, 10.0, 20.0, 30.0] {
        perto(
            h::curva_bomba_rotacao(&d.cfg, q, 1.0),
            h::curva_bomba(&d.cfg, q),
            1e-9,
            "n=1 igual à curva",
        );
    }
    // shutoff escala com n²
    perto(
        h::curva_bomba_rotacao(&d.cfg, 0.0, 0.6),
        d.cfg.bomba.h0_mca * 0.36,
        1e-9,
        "H0·n²",
    );
    // inverso
    let n = h::rotacao_para(&d.cfg, 9.5, 18.0);
    perto(
        h::curva_bomba_rotacao(&d.cfg, 9.5, n),
        18.0,
        1e-9,
        "rotacao_para",
    );
    // ponto genérico com sistema = 5 + 0,05·Q² na rotação 0,7
    let (q, hh) = h::ponto_operacao_curva(&d.cfg, 0.7, |q| 5.0 + 0.05 * q * q);
    perto(hh, 5.0 + 0.05 * q * q, 1e-6, "equilíbrio");
    assert!(q > 0.0 && q < d.cfg.bomba.qmax_m3h * 0.7);
    // sistema impossível
    assert_eq!(h::ponto_operacao_curva(&d.cfg, 0.5, |_| 100.0).0, 0.0);
    perto(
        h::consumo_l_h(&d.cfg, 1.0),
        d.cfg.bomba.consumo_l_kwh.media(),
        1e-12,
        "consumo",
    );
}
