//! Testes da lâmina (Codex B) contra scripts/simulador.py.
mod comum;
use comum::*;
use irriga_core::lamina as l;

#[test]
fn grade_e_mascara() {
    // implementado em geo.rs (Claude) – garante que a grade é a mesma do Python
    let d = dados();
    let g = caso("grade.json");
    assert_eq!(
        (d.grade.nx, d.grade.ny),
        (
            g["nx"].as_u64().unwrap() as usize,
            g["ny"].as_u64().unwrap() as usize
        )
    );
    perto(d.grade.x0, f(&g["x0_centro"]), 1e-9, "x0");
    perto(d.grade.y0, f(&g["y0_centro"]), 1e-9, "y0");
    let esperado: Vec<bool> = g["dentro"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|lin| {
            lin.as_str()
                .unwrap()
                .chars()
                .map(|c| c == '1')
                .collect::<Vec<_>>()
        })
        .collect();
    let dif = esperado
        .iter()
        .zip(&d.grade.dentro)
        .filter(|(a, b)| a != b)
        .count();
    assert!(dif <= 2, "{dif} células diferentes na máscara");
}

#[test]
fn setor_automatico() {
    let d = dados();
    for c in caso("setor.json")["casos"].as_array().unwrap() {
        let (ini, larg) = l::setor_auto(
            &d.geo.lavoura,
            c["xr"].as_i64().unwrap(),
            c["yr"].as_i64().unwrap(),
            c["Rr"].as_i64().unwrap(),
            f(&c["angmin"]),
        );
        perto(ini, f(&c["ini"]), 1e-9, &format!("ini {c}"));
        perto(larg, f(&c["larg"]), 1e-9, &format!("larg {c}"));
    }
}

#[test]
fn carimbo_conserva_volume() {
    // posição no meio da grade, giro completo: soma = Q·t_rel
    let d = dados();
    let g = &d.grade;
    let mut m = l::Mapa::zeros(g);
    let (x, y) = (g.x0 + g.nx as f64 / 2.0, g.y0 + g.ny as f64 / 2.0);
    let t = l::carimbo(&mut m, g, x, y, 28.0, 18.0, 0.0, 360.0, None);
    perto(t, std::f64::consts::PI * 28.0 * 28.0 / 18.0, 1e-9, "t_rel");
    perto(m.valores.iter().sum::<f64>(), 18.0 * t, 1e-6, "volume");
}

#[test]
fn metricas_vazio_e_uniforme() {
    let d = dados();
    let m = l::Mapa::zeros(&d.grade);
    let mt = l::metricas(&m, &d.grade);
    assert_eq!((mt.cuc, mt.du, mt.seca, mt.fora), (0.0, 0.0, 1.0, 0.0));
    let mut u = l::Mapa::zeros(&d.grade);
    for (v, dd) in u.valores.iter_mut().zip(&d.grade.dentro) {
        if *dd {
            *v = 10.0;
        }
    }
    let mt = l::metricas(&u, &d.grade);
    perto(mt.cuc, 1.0, 1e-12, "cuc");
    perto(mt.du, 1.0, 1e-12, "du");
    perto(mt.seca, 0.0, 1e-12, "seca");
    perto(mt.fora, 0.0, 1e-12, "fora");
}

#[test]
fn intensidade_e_risco() {
    // 18 m³/h, R 28 m, meia volta: média = 18000/(π·28²/2) = 14,61 mm/h; pico 43,8
    let i = l::intensidade(18.0, 28.0, 180.0);
    perto(
        i.media_mm_h,
        18000.0 / (std::f64::consts::PI * 784.0 / 2.0),
        1e-9,
        "média",
    );
    perto(i.pico_mm_h, 3.0 * i.media_mm_h, 1e-9, "pico");
    assert_eq!(l::risco_escoamento(&i, 30.0), "ok");
    assert_eq!(l::risco_escoamento(&i, 15.0), "atenção");
    assert_eq!(l::risco_escoamento(&i, 8.0), "escoamento");
}
