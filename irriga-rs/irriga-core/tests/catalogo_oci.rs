use std::path::PathBuf;

use irriga_core::catalogo_oci;

fn dir_catalogos() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalogos")
}

#[test]
fn carrega_todos_os_catalogos() {
    let dir = dir_catalogos();
    let mut n = 0;
    for ent in std::fs::read_dir(&dir).expect("ler pasta catalogos") {
        let ent = ent.unwrap();
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) == Some("cat") {
            let cat = catalogo_oci::ler(&p)
                .unwrap_or_else(|e| panic!("falha ao ler {}: {e}", p.display()));
            // só garante que parseou; alguns podem não ter outlets/tapes
            let _ = catalogo_oci::aspersores(&cat);
            let _ = catalogo_oci::fitas(&cat);
            n += 1;
        }
    }
    assert!(n >= 8, "esperava ao menos 8 arquivos .oci.cat, achei {n}");
}

#[test]
fn naandanjain_5022_30mm_confere() {
    let cat = catalogo_oci::ler(&dir_catalogos().join("naandanjain.oci.cat")).expect("ler");
    let asp = catalogo_oci::aspersores(&cat);
    let m = asp
        .iter()
        .find(|m| m.nome.contains("5022") && m.nome.contains("3.0 mm"))
        .expect("5022 3.0 mm não encontrado");
    assert!(
        (m.vazao_m3h - 0.63).abs() < 0.01,
        "vazao {} m3/h",
        m.vazao_m3h
    );
    assert!((m.raio_m - 12.0).abs() < 0.1, "raio {} m", m.raio_m);
    assert!(
        (m.pressao_nominal_mca - 30.6).abs() < 0.1,
        "P {}",
        m.pressao_nominal_mca
    );
    assert!(
        (m.angulo_min - 360.0).abs() < 1e-9,
        "angulo {}",
        m.angulo_min
    );
    let t = m.tabela.as_ref().expect("tabela");
    assert_eq!(t.pontos.len(), 5);
    assert!((t.pontos[0].p_mca - 20.4).abs() < 0.1);
    assert!((t.pontos[4].p_mca - 40.8).abs() < 0.1);
    // ordem crescente
    for w in t.pontos.windows(2) {
        assert!(w[0].p_mca < w[1].p_mca);
    }
    assert!(m.fonte.contains("OpenCADIrrigation"));
    assert!(m.fonte.contains("CC0"));
    assert!(m.fonte.contains("NaanDanJain"));
}

#[test]
fn naandanjain_427b_e_setorial() {
    let cat = catalogo_oci::ler(&dir_catalogos().join("naandanjain.oci.cat")).expect("ler");
    let asp = catalogo_oci::aspersores(&cat);
    let m = asp
        .iter()
        .find(|m| m.nome.contains("427B") || m.nome.contains("427b"))
        .expect("427B não encontrado");
    assert!(
        (m.angulo_min - 40.0).abs() < 1e-9,
        "427B deveria ser setorial (angulo_min 40), veio {}",
        m.angulo_min
    );
}

#[test]
fn netafim_uniram_16010_04_confere() {
    let cat = catalogo_oci::ler(&dir_catalogos().join("netafim.oci.cat")).expect("ler");
    let fitas = catalogo_oci::fitas(&cat);
    let f = fitas
        .iter()
        .find(|f| f.nome.contains("UniRam") && f.nome.contains("16010") && f.nome.contains("0.40"))
        .expect("UniRam 16010 0.40 não encontrado");
    assert!(
        (f.vazao_l_h_m - 2.5).abs() < 0.05,
        "vazao_l_h_m {}",
        f.vazao_l_h_m
    );
    assert!((f.pressao_nominal_mca - 20.4).abs() < 0.1);
    assert!((f.pressao_min_mca - 5.1).abs() < 0.1);
    assert!((f.pressao_max_mca - 35.7).abs() < 0.1);
    assert!((f.d_int_mm - 14.2).abs() < 0.1);
    assert!((f.expoente_x - 0.02).abs() < 0.001);
    assert!(f.fonte.contains("OpenCADIrrigation"));
}
