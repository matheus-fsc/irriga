//! Demanda por safra (Claude) – confere com saidas/calendario_rega.csv.
mod comum;
use comum::*;

#[test]
fn necessidade_da_safra() {
    let d = dados();
    let dm = &d.demanda;
    // otimista, ciclo inteiro (125 d): Σ total_fase_m3·eficiência / área  → do CSV: (0+580+1827+918)·0,75/área
    let area = d.geo.lavoura.area();
    assert!((area - 14_500.0).abs() < 600.0, "área {area}");
    let mm = dm.necessidade_liquida_mm("otimista", 125);
    let esperado = 0.86 * 35.0 + (2.91 - 0.54) * 40.0 + (1.6 - 0.01) * 30.0;
    perto(mm, esperado, 1e-6, "otimista 125 d");
    // silagem ~100 d: a fase final entra só 5 dias
    let mm100 = dm.necessidade_liquida_mm("otimista", 100);
    perto(
        mm100,
        esperado - (1.6 - 0.01) * 25.0,
        1e-6,
        "otimista 100 d",
    );
    assert!(dm.necessidade_liquida_mm("pessimista", 100) > mm100);
    assert_eq!(dm.necessidade_liquida_mm("inexistente", 100), 0.0);
    perto(
        dm.pico_liquido_mm_dia("otimista", 100),
        2.91 - 0.54,
        1e-9,
        "pico",
    );
}
