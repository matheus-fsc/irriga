//! Testes de custo por safra e comparação (Codex K).
mod comum;
use comum::*;
use irriga_core::custos as c;

fn op(nome: &str, compra: f64, rep: f64, comb: f64, trocas: f64, h: f64, fixas: f64) -> c::Opcao {
    c::Opcao {
        nome: nome.into(),
        compra,
        reposicao_por_safra: rep,
        combustivel_l_safra: comb,
        trocas_safra: trocas,
        horas_por_troca: h,
        horas_fixas_safra: fixas,
        horas_bomba_dia_pico: 0.0,
        obs: vec![],
        area_nao_irrigada_m2: 0.0,
    }
}

#[test]
fn contas_basicas() {
    let pr = c::Premissas::default();
    let a = c::avaliar(&op("a", 1000.0, 200.0, 100.0, 40.0, 0.5, 10.0), &pr);
    perto(a.combustivel_r_safra, 650.0, 1e-9, "comb");
    perto(a.trabalho_h_safra, 30.0, 1e-9, "horas");
    perto(a.trabalho_r_safra, 450.0, 1e-9, "trabalho R$");
    perto(
        a.operacional_safra,
        200.0 + 650.0 + 450.0,
        1e-9,
        "operacional",
    );
    perto(a.total_horizonte, 1000.0 + 5.0 * 1300.0, 1e-9, "horizonte");
    perto(a.por_safra, a.total_horizonte / 5.0, 1e-9, "por safra");
    let mut sem_trabalho = pr.clone();
    sem_trabalho.valor_hora_trabalho = 0.0;
    assert_eq!(
        c::avaliar(&op("a", 0.0, 0.0, 0.0, 10.0, 1.0, 0.0), &sem_trabalho).trabalho_r_safra,
        0.0
    );
}

#[test]
fn comparar_ordena() {
    let pr = c::Premissas::default();
    let v = c::comparar(
        &[
            op("caro", 9000.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            op("barato", 100.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            op("meio", 3000.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        ],
        &pr,
    );
    let nomes: Vec<_> = v.iter().map(|x| x.nome.as_str()).collect();
    assert_eq!(nomes, ["barato", "meio", "caro"]);
}

#[test]
fn premissas_do_config() {
    let d = dados();
    let pr = d.cfg.custos.clone().expect("config.custos");
    assert_eq!(pr.ciclo_dias_silagem, 100);
    assert!(pr.preco_gasolina_l > 0.0);
}

#[test]
fn opcao_canhao_do_projeto_atual() {
    let d = dados();
    let pr = d.cfg.custos.clone().unwrap();
    let proj: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["casos"][0]["projeto"].clone()).unwrap();
    let r = irriga_core::simular(&d, &proj, false);
    let o = c::opcao_canhao(&d, &proj, &r, &pr, "canhão móvel");
    perto(o.compra, r.materiais.total_sem_opcionais(), 1e-9, "compra");
    let liq = d
        .demanda
        .necessidade_liquida_mm(&pr.cenario, pr.ciclo_dias_silagem);
    let regas = liq / (d.demanda.lamina_bruta_mm * d.demanda.eficiencia_media);
    perto(
        o.combustivel_l_safra,
        regas * r.gasolina_l_por_rega,
        1e-6,
        "combustível",
    );
    perto(
        o.trocas_safra,
        regas * proj.canhoes.len() as f64,
        1e-6,
        "trocas",
    );
    perto(
        o.horas_por_troca,
        pr.horas_por_troca_canhao,
        1e-12,
        "h/troca",
    );
}

#[test]
fn opcao_gotejo_e_comparacao() {
    let d = dados();
    let pr = d.cfg.custos.clone().unwrap();
    let proj: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["casos"][0]["projeto"].clone()).unwrap();
    let g = irriga_core::gotejo::projetar(
        &d,
        proj.bomba,
        &irriga_core::gotejo::OpcoesGotejo::padrao(&d),
    )
    .unwrap();
    let o = c::opcao_gotejo(&d, &g, &pr, "gotejo");
    perto(o.compra, g.materiais.total_sem_opcionais(), 1e-9, "compra");
    perto(
        o.reposicao_por_safra,
        g.reposicao_por_safra,
        1e-9,
        "reposição",
    );
    perto(
        o.horas_por_troca,
        pr.horas_por_troca_registro,
        1e-12,
        "h/troca",
    );
    perto(
        o.horas_fixas_safra,
        d.geo.lavoura.area() / 10_000.0 * pr.horas_instalar_recolher_fita_por_ha,
        1e-6,
        "fixas",
    );
    let r = irriga_core::simular(&d, &proj, false);
    let v = c::comparar(&[c::opcao_canhao(&d, &proj, &r, &pr, "canhão"), o], &pr);
    assert_eq!(v.len(), 2);
    // gotejo deve dar menos horas de trabalho por safra que mudar canhão
    let h = |n: &str| v.iter().find(|x| x.nome == n).unwrap().trabalho_h_safra;
    assert!(h("gotejo") < h("canhão"));
}

#[test]
fn perda_de_producao_na_area_fora() {
    let pr = c::Premissas {
        valor_producao_r_m2: 1.2,
        ..Default::default()
    };
    let mut o = op("a", 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    o.area_nao_irrigada_m2 = 1000.0;
    let a = c::avaliar(&o, &pr);
    perto(a.perda_producao_r_safra, 1000.0 * 1.2 * 0.5, 1e-9, "perda");
    perto(a.operacional_safra, 600.0, 1e-9, "entra no operacional");
}

#[test]
fn canhao_desacelerado_e_area_fora() {
    let d = dados();
    let mut proj: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["casos"][0]["projeto"].clone()).unwrap();
    let cheio = irriga_core::simular(&d, &proj, false);
    proj.rotacao = 0.7;
    let lento = irriga_core::simular(&d, &proj, false);
    assert!(lento
        .canhoes
        .iter()
        .zip(&cheio.canhoes)
        .all(|(a, b)| a.p_mca < b.p_mca && a.r_m < b.r_m));
    assert!(
        lento.gasolina_l_por_rega < cheio.gasolina_l_por_rega,
        "desacelerado gasta menos por rega"
    );
    // área fora: um quadrado de 30 m em volta do canhão 1
    proj.rotacao = 1.0;
    let c1 = proj.canhoes[0].clone();
    proj.fora = vec![irriga_core::geo::Poligono(vec![
        [c1.x - 15.0, c1.y - 15.0],
        [c1.x + 15.0, c1.y - 15.0],
        [c1.x + 15.0, c1.y + 15.0],
        [c1.x - 15.0, c1.y + 15.0],
        [c1.x - 15.0, c1.y - 15.0],
    ])];
    let r = irriga_core::simular(&d, &proj, false);
    let tirado = d.grade.n_dentro() as f64 - r.area_irrigada_m2;
    assert!(tirado > 100.0 && tirado <= 900.0, "área tirada {tirado}");
    let pr = d.cfg.custos.clone().unwrap();
    perto(
        c::opcao_canhao(&d, &proj, &r, &pr, "x").area_nao_irrigada_m2,
        tirado + r.metricas.seca * r.area_irrigada_m2,
        1e-9,
        "área fora + pouca água na opção",
    );
    // gotejo respeita a área fora
    let mut og = irriga_core::gotejo::OpcoesGotejo::padrao(&d);
    let base = irriga_core::gotejo::projetar(&d, proj.bomba, &og)
        .unwrap()
        .comprimento_total_m;
    og.fora = proj.fora.clone();
    let menos = irriga_core::gotejo::projetar(&d, proj.bomba, &og)
        .unwrap()
        .comprimento_total_m;
    assert!(menos < base - 50.0, "fita {menos} vs {base}");
}
