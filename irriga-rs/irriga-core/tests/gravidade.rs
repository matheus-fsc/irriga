//! Modo gravidade: mangueira da captação alta → reservatório escavado → fita.
use irriga_core::gotejo::OpcoesGotejo;
use irriga_core::gravidade;
use irriga_core::Dados;

fn dados() -> Dados {
    Dados::carregar(concat!(env!("CARGO_MANIFEST_DIR"), "/../testes/dados")).unwrap()
}

#[test]
fn sem_extensao_nem_desnivel_a_vazao_e_a_medida() {
    let d = dados();
    let c = d.cfg.gravidade.clone().unwrap();
    let q = gravidade::vazao_chegada(&c, d.cfg.tubos.c_hazen, 780.0, 780.0, 0.0).unwrap();
    assert!((q - c.vazao_medida_m3h).abs() < 1e-3, "{q}");
    // descer 10 m ganha vazão; estender 300 m de 1\" no plano perde
    assert!(gravidade::vazao_chegada(&c, d.cfg.tubos.c_hazen, 780.0, 770.0, 0.0).unwrap() > q);
    assert!(gravidade::vazao_chegada(&c, d.cfg.tubos.c_hazen, 780.0, 780.0, 300.0).unwrap() < q);
    // reservatório muito acima da ponta: a água não chega
    assert!(gravidade::vazao_chegada(&c, d.cfg.tubos.c_hazen, 780.0, 900.0, 0.0).is_none());
}

#[test]
fn cava_guarda_o_volume_pedido() {
    let d = dados();
    let c = d.cfg.gravidade.clone().unwrap();
    for v in [5.0, 24.0, 80.0] {
        let (b, topo, esc, lona) = gravidade::dimensionar(&c, 2.0, v);
        let m = c.talude_h_v;
        let vol = |h: f64| b * b * h + 2.0 * m * b * h * h + 4.0 / 3.0 * m * m * h.powi(3);
        let util = vol(2.0 - c.borda_livre_m) - vol(c.fundo_morto_m);
        // com o fundo no mínimo (0,3 m) a cava pode guardar mais do que o pedido, nunca menos
        assert!(util >= v * 0.99, "{v}: {util}");
        assert!(b <= 0.31 || (util - v).abs() / v < 0.01, "{v}: {util}");
        assert!((topo - (b + 2.0 * m * 2.0)).abs() < 1e-9);
        assert!(
            esc > v && lona > topo * topo,
            "{v}: escavação {esc}, lona {lona}"
        );
    }
}

#[test]
fn reservatorio_no_alto_rega_sem_gasolina_e_cabe_na_agua() {
    let d = dados();
    let op = OpcoesGotejo::padrao(&d);
    let r = gravidade::projetar_em(&d, [449910.0, 7780060.0], 2.0, &op, true).unwrap();
    assert_eq!(r.gotejo.combustivel_l_safra, 0.0);
    assert!(
        r.cobertura > 0.97,
        "a área foi recortada para caber na água: {}",
        r.cobertura
    );
    assert!(r.vazao_entrada_m3h > 0.3 && r.vazao_entrada_m3h < 3.0);
    let itens: Vec<_> = r
        .gotejo
        .materiais
        .itens
        .iter()
        .map(|i| i.item.as_str())
        .collect();
    assert!(!itens.iter().any(|i| i.contains("Válvula de pé")));
    assert!(itens.iter().any(|i| i.contains("Lona")));
    assert!(itens.iter().any(|i| i.contains("Mangueira PE 1")));
    for h in &r.gotejo.hid {
        // a fita recebe a pressão nominal (folga ≥ 0 na queda disponível)
        assert!(h.p_entrada_mca >= op.emissor.pressao_nominal_mca - 1e-9);
    }
    // no plano (dentro da lavoura, cota baixa) não há queda para a fita
    let lav = &d.geo.lavoura.0;
    let n = lav.len() as f64;
    let c = [
        lav.iter().map(|p| p[0]).sum::<f64>() / n,
        lav.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    assert!(gravidade::projetar_em(&d, c, 2.0, &op, true).is_err());
}
