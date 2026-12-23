//! Testes do gotejo em baixa pressão (Codex G). Sem referência em Python: contas analíticas e invariantes.
mod comum;
use comum::*;
use irriga_core::geo::Poligono;
use irriga_core::gotejo as g;

fn quadrado(l: f64) -> Poligono {
    Poligono(vec![[0.0, 0.0], [l, 0.0], [l, l], [0.0, l], [0.0, 0.0]])
}

#[test]
fn vazao_do_emissor() {
    let d = dados();
    let e = &d.cfg.catalogo_gotejo[0];
    perto(
        e.vazao_na_pressao(e.pressao_nominal_mca),
        e.vazao_l_h_m,
        1e-12,
        "nominal",
    );
    perto(
        e.vazao_na_pressao(4.0 * e.pressao_nominal_mca),
        e.vazao_l_h_m * 4f64.powf(e.expoente_x),
        1e-9,
        "potência",
    );
    assert_eq!(e.vazao_na_pressao(0.0), 0.0);
}

#[test]
fn linhas_num_quadrado() {
    // quadrado 99 m, espaçamento 1,6 m, linhas leste-oeste: offsets 0,8; 2,4; …; 98,4 → 62 linhas de 99 m
    let l = g::tracar_linhas(&quadrado(99.0), 1.6, 0.0);
    assert_eq!(l.len(), 62);
    for x in &l {
        perto(x.comprimento_m, 99.0, 1e-6, "comprimento");
    }
    // girado 90°: mesma contagem
    assert_eq!(g::tracar_linhas(&quadrado(99.0), 1.6, 90.0).len(), l.len());
}

#[test]
fn linhas_em_poligono_concavo() {
    // "U": uma linha horizontal na altura y=30 cruza os dois braços → 2 trechos
    let u = Poligono(vec![
        [0.0, 0.0],
        [90.0, 0.0],
        [90.0, 60.0],
        [60.0, 60.0],
        [60.0, 20.0],
        [30.0, 20.0],
        [30.0, 60.0],
        [0.0, 60.0],
        [0.0, 0.0],
    ]);
    let l = g::tracar_linhas(&u, 2.0, 0.0);
    let em30: Vec<_> = l.iter().filter(|x| (x.a[1] - 31.0).abs() < 1e-9).collect();
    assert_eq!(em30.len(), 2, "linha y=31 deve virar 2 trechos");
    for x in em30 {
        perto(x.comprimento_m, 30.0, 1e-6, "braço");
    }
    // área coberta ≈ área do polígono
    let total: f64 = l.iter().map(|x| x.comprimento_m).sum::<f64>() * 2.0;
    perto(
        total,
        u.area(),
        u.area() * 0.03,
        "comprimento × espaçamento ≈ área",
    );
}

#[test]
fn lavoura_real_e_azimute() {
    let d = dados();
    let az = g::melhor_azimute(&d.geo.lavoura, 1.6);
    assert!((0.0..180.0).contains(&az));
    let l = g::tracar_linhas(&d.geo.lavoura, 1.6, az);
    let total: f64 = l.iter().map(|x| x.comprimento_m).sum();
    perto(
        total * 1.6,
        d.geo.lavoura.area(),
        d.geo.lavoura.area() * 0.04,
        "≈ área",
    );
    let n_az0 = g::tracar_linhas(&d.geo.lavoura, 1.6, 0.0).len();
    assert!(
        l.len() <= n_az0,
        "melhor azimute não pode ter mais linhas que 0°"
    );
}

#[test]
fn christiansen_e_lateral() {
    // valores clássicos (m = 1,852): N=1 → 1,0; N grande → 1/(m+1) ≈ 0,351
    perto(
        g::fator_christiansen(1),
        1.0 / 2.852 + 0.5 + (0.852f64).sqrt() / 6.0,
        1e-12,
        "F(1)",
    );
    perto(g::fator_christiansen(10_000), 1.0 / 2.852, 1e-3, "F(∞)");
    // lateral: HW com Q de entrada × F
    let (l, dmm, q) = (100.0, 16.0, 8.0);
    let qin = q * l / 1000.0;
    let esperado =
        irriga_core::hidraulica::hazen_williams_j(qin, dmm, 140.0) * l * g::fator_christiansen(500);
    perto(
        g::perda_lateral_mca(l, dmm, q),
        esperado,
        1e-9,
        "perda lateral",
    );
}

#[test]
fn setores_respeitam_a_vazao() {
    let l = g::tracar_linhas(&quadrado(99.0), 1.6, 0.0);
    let q_m = 8.0 / 1000.0; // m³/h por metro
    let s = g::setorizar(&l, q_m, 9.5, 1.6);
    let total: usize = s.iter().map(|x| x.linhas.len()).sum();
    assert_eq!(total, l.len(), "toda linha em exatamente um setor");
    for x in &s {
        assert!(x.vazao_m3h <= 9.5 + 1e-9, "setor acima do máximo");
        perto(x.vazao_m3h, x.comprimento_m * q_m, 1e-9, "vazão = comp × q");
        perto(x.area_m2, x.comprimento_m * 1.6, 1e-9, "área");
    }
    // 62 linhas × 99 m × 8 L/h/m = 49,1 m³/h → ⌈49,1/9,5⌉ = 6 setores, equilibrados (±1 linha)
    assert_eq!(s.len(), 6);
    let (mn, mx) = s.iter().fold((usize::MAX, 0), |(a, b), x| {
        (a.min(x.linhas.len()), b.max(x.linhas.len()))
    });
    assert!(mx - mn <= 1, "setores desequilibrados: {mn}..{mx}");
    // ordem preservada
    let ordem: Vec<usize> = s.iter().flat_map(|x| x.linhas.clone()).collect();
    assert!(ordem.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn projeto_na_lavoura_real() {
    let d = dados();
    let proj: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["casos"][0]["projeto"].clone()).unwrap();
    let op = g::OpcoesGotejo::padrao(&d);
    let r = g::projetar(&d, proj.bomba, &op).expect("projeto de gotejo");
    assert!(!r.setores.is_empty());
    assert_eq!(r.hid.len(), r.setores.len());
    for h in &r.hid {
        assert!(
            h.rotacao <= op.rotacao_max + 1e-9,
            "rotação {} > máx",
            h.rotacao
        );
        assert!(
            h.p_entrada_mca >= op.emissor.pressao_min_mca
                && h.p_entrada_mca <= op.emissor.pressao_max_mca
        );
        assert!(h.uniformidade > 0.5 && h.uniformidade <= 0.95 + 1e-9);
        perto(
            h.combustivel_l_h,
            irriga_core::hidraulica::consumo_l_h(&d.cfg, h.potencia_eixo_kw),
            1e-9,
            "consumo",
        );
    }
    // lâmina bruta = líquida / eficiência
    let liq = d.demanda.necessidade_liquida_mm(&op.cenario, op.ciclo_dias);
    perto(
        r.lamina_bruta_safra_mm,
        liq / op.emissor.eficiencia,
        1e-6,
        "lâmina bruta",
    );
    // combustível = Σ consumo × horas
    let comb: f64 = r
        .hid
        .iter()
        .map(|h| h.combustivel_l_h * h.horas_safra)
        .sum();
    perto(r.combustivel_l_safra, comb, 1e-6, "combustível");
    // volume aplicado = área × lâmina
    let vol: f64 = r.hid.iter().map(|h| h.vazao_m3h * h.horas_safra).sum();
    let area: f64 = r.setores.iter().map(|s| s.area_m2).sum();
    perto(vol, area * r.lamina_bruta_safra_mm / 1000.0, 1e-3, "volume");
    // fita: comprimento e reposição
    perto(
        r.reposicao_por_safra,
        r.comprimento_total_m * op.emissor.preco_por_m / op.emissor.vida_safras,
        r.comprimento_total_m * op.emissor.preco_por_m * 0.2,
        "reposição ≈ fita/vida (rolos inteiros)",
    );
    assert!(r
        .materiais
        .itens
        .iter()
        .any(|i| i.item.to_lowercase().contains("filtro")));
    // baixa pressão deve gastar bem menos combustível por mm que o canhão (≥ 40 % menos)
    let canhao = irriga_core::simular(&d, &proj, false);
    let por_mm_canhao = canhao.gasolina_l_por_rega / d.demanda.lamina_bruta_mm;
    let por_mm_gotejo =
        r.combustivel_l_safra / r.lamina_bruta_safra_mm * (d.geo.lavoura.area() / area);
    assert!(
        por_mm_gotejo < 0.6 * por_mm_canhao,
        "gotejo {por_mm_gotejo} L/mm vs canhão {por_mm_canhao}"
    );
}

#[test]
fn cabeceira_no_meio_divide_as_linhas() {
    // quadrado 100 m, linhas leste-oeste: cabeceira a 50 % → cada linha vira 2 laterais de 50 m com entrada no meio
    let linhas = g::tracar_linhas(&quadrado(100.0), 2.0, 0.0);
    let n = linhas.len();
    let (laterais, cab) = g::dividir_na_cabeceira(linhas, 0.5);
    assert_eq!(laterais.len(), 2 * n);
    assert_eq!(cab.len(), n);
    for l in &laterais {
        perto(l.comprimento_m, 50.0, 1e-9, "metade");
        perto(l.a[0], 50.0, 1e-9, "entrada na cabeceira");
    }
    // um lado inteiro primeiro, depois o outro (setores de um lado só)
    assert!(laterais[..n].iter().all(|l| l.b[0] < 1.0));
    assert!(laterais[n..].iter().all(|l| l.b[0] > 99.0));
    let total: f64 = laterais.iter().map(|l| l.comprimento_m).sum();
    perto(total, 100.0 * n as f64, 1e-6, "fita conservada");
}

#[test]
fn arvore_minima_em_linha_reta() {
    let pts = [[0.0, 0.0], [3.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
    let a = g::arvore_minima(&pts);
    assert_eq!(a.len(), 3);
    let soma: f64 = a
        .iter()
        .map(|[p, q]| (p[0] - q[0]).hypot(p[1] - q[1]))
        .sum();
    perto(soma, 3.0, 1e-12, "MST colinear");
}

#[test]
fn tracado_escolhido_nao_perde_para_os_fixos() {
    let d = dados();
    let proj: irriga_core::Projeto =
        serde_json::from_value(caso("projetos.json")["casos"][0]["projeto"].clone()).unwrap();
    let mut op = g::OpcoesGotejo::padrao(&d);
    // com a bomba fixa a busca (direção × cabeceira) é exaustiva. Com `otimizar_bomba` ela é em duas etapas
    // (direção primeiro, bomba depois) e pode parar num ótimo local.
    op.otimizar_bomba = false;
    let melhor = g::projetar(&d, proj.bomba, &op).expect("ótimo");
    for (az, cab) in [(130.0, -1.0), (30.0, 0.5), (170.0, -1.0)] {
        let mut o = op.clone();
        o.azimute_graus = Some(az);
        o.cabeceira = Some(cab);
        let r = g::projetar(&d, proj.bomba, &o).expect("fixo");
        assert!(
            melhor.pontuacao <= r.pontuacao + 1e-6,
            "{az}°/{cab}: {} < {}",
            r.pontuacao,
            melhor.pontuacao
        );
    }
    // a rede de cano liga bomba + todas as entradas
    let n_entradas = {
        let mut v: Vec<[f64; 2]> = Vec::new();
        for l in &melhor.linhas {
            if !v
                .iter()
                .any(|q| (q[0] - l.a[0]).hypot(q[1] - l.a[1]) < 1e-6)
            {
                v.push(l.a);
            }
        }
        v.len()
    };
    assert_eq!(melhor.canos.len(), n_entradas);
}
