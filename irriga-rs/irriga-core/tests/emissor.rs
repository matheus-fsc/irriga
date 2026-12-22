//! Testes do emissor (Codex D): lei de potência (pronta) e tabela do fabricante.
mod comum;
use comum::*;
use irriga_core::emissor::{ModeloEmissor, PontoDesempenho, TabelaDesempenho};

fn phelps() -> ModeloEmissor {
    ModeloEmissor {
        nome: "Phelps 619".into(),
        vazao_m3h: 20.0,
        pressao_nominal_mca: 35.0,
        raio_m: 30.0,
        preco: 435.0,
        ja_tem: 1,
        angulo_min: 180.0,
        fonte: String::new(),
        tabela: None,
    }
}

/// Nelson Big Gun série 75, bocal taper ring 0,70" (17,8 mm), 24° – catálogo Nelson 2020, tabela métrica.
/// (bar → mca: × 10,197)
fn nelson_075_070() -> TabelaDesempenho {
    let bar_q_r = [
        (1.75, 15.7, 26.0),
        (2.0, 16.8, 27.5),
        (2.5, 18.7, 29.5),
        (3.0, 20.4, 32.0),
        (3.5, 22.0, 34.0),
        (4.0, 23.4, 36.0),
        (4.5, 24.8, 37.5),
        (5.0, 26.1, 39.0),
        (5.5, 27.3, 40.5),
    ];
    TabelaDesempenho {
        pontos: bar_q_r
            .iter()
            .map(|&(b, q, r)| PontoDesempenho {
                p_mca: b * 10.197,
                q_m3h: q,
                r_m: r,
            })
            .collect(),
    }
}

#[test]
fn lei_de_potencia() {
    for c in caso("hidraulica.json")["raio_na_pressao"]
        .as_array()
        .unwrap()
    {
        perto(
            phelps().raio_na_pressao(f(&c["P_mca"]), f(&c["expoente"])),
            f(&c["R_m"]),
            1e-9,
            "R",
        );
    }
    perto(phelps().k_orificio(), 20.0 / 35f64.sqrt(), 1e-12, "K");
}

#[test]
fn tabela_interpola_nos_pontos_e_entre_eles() {
    let t = nelson_075_070();
    perto(t.raio(2.5 * 10.197), 29.5, 1e-9, "R no ponto");
    perto(t.vazao(2.5 * 10.197), 18.7, 1e-9, "Q no ponto");
    perto(t.raio(2.25 * 10.197), 28.5, 1e-9, "R no meio");
    perto(t.vazao(2.25 * 10.197), 17.75, 1e-9, "Q no meio");
}

#[test]
fn tabela_extrapola_com_sentido() {
    let t = nelson_075_070();
    let r_baixo = t.raio(1.5 * 10.197);
    assert!(
        r_baixo < 26.0 && r_baixo > 22.0,
        "R abaixo da faixa: {r_baixo}"
    );
    let q_baixo = t.vazao(1.5 * 10.197);
    perto(
        q_baixo,
        15.7 * (1.5f64 / 1.75).sqrt(),
        1e-9,
        "Q abaixo da faixa (orifício)",
    );
    let r_alto = t.raio(6.0 * 10.197);
    assert!(r_alto > 40.5 && r_alto < 44.0, "R acima da faixa: {r_alto}");
}

#[test]
fn k_orificio_da_tabela() {
    let t = nelson_075_070();
    let num: f64 = t.pontos.iter().map(|p| p.q_m3h * p.p_mca.sqrt()).sum();
    let den: f64 = t.pontos.iter().map(|p| p.p_mca).sum();
    perto(t.k_orificio(), num / den, 1e-12, "K");
    let mut m = phelps();
    m.tabela = Some(t.clone());
    perto(
        m.raio_na_pressao(2.5 * 10.197, 0.3),
        29.5,
        1e-9,
        "modelo usa a tabela",
    );
}
