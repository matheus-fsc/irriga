//! Aspersores pequenos em turnos (misto, linha móvel, malha fixa) na lavoura de teste.
use irriga_core::aspersao::{self, Arranjo, OpcoesAspersao};
use irriga_core::{Dados, Projeto};

fn dados() -> Dados {
    Dados::carregar(concat!(env!("CARGO_MANIFEST_DIR"), "/../testes/dados")).unwrap()
}

fn projeto() -> Projeto {
    Projeto::carregar(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../dados/projetos/atual_13_posicoes.json"
    ))
    .unwrap()
}

#[test]
fn turnos_cabem_na_bomba_e_cobrem_a_lavoura() {
    let d = dados();
    let p = projeto();
    for arranjo in [Arranjo::MalhaFixa, Arranjo::LinhaMovel] {
        let op = OpcoesAspersao::padrao(&d, arranjo);
        let r = aspersao::projetar(&d, &p, &op).unwrap();
        assert!(r.turnos.len() > 1, "{arranjo:?}: mais de um turno");
        let soma: usize = r.turnos.iter().map(|t| t.n_aspersores).sum();
        assert_eq!(soma, r.aspersores.len());
        for t in &r.turnos {
            assert!(t.rotacao <= op.rotacao_max + 1e-9, "turno acima da rotação");
        }
        // lâmina média = lâmina de projeto
        assert!(
            r.metricas.seca < 0.2,
            "{arranjo:?}: pouca água {}",
            r.metricas.seca
        );
        assert!(r.horas_por_rega > 0.0 && r.gasolina_l_por_rega > 0.0);
    }
}

#[test]
fn linha_movel_compra_so_um_turno() {
    let d = dados();
    let p = projeto();
    let fixa = aspersao::projetar(&d, &p, &OpcoesAspersao::padrao(&d, Arranjo::MalhaFixa)).unwrap();
    let movel =
        aspersao::projetar(&d, &p, &OpcoesAspersao::padrao(&d, Arranjo::LinhaMovel)).unwrap();
    let maior = movel.turnos.iter().map(|t| t.n_aspersores).max().unwrap();
    assert_eq!(movel.aspersores_comprados, maior);
    assert_eq!(fixa.aspersores_comprados, fixa.aspersores.len());
    assert!(movel.materiais.total() < fixa.materiais.total());
}

#[test]
fn misto_melhora_a_uniformidade_do_canhao() {
    let d = dados();
    let p = projeto();
    let canhao = irriga_core::simular(&d, &p, false);
    let r = aspersao::projetar(&d, &p, &OpcoesAspersao::padrao(&d, Arranjo::Misto)).unwrap();
    assert!(!r.aspersores.is_empty());
    assert!(r.metricas.cuc > canhao.metricas.cuc);
    assert!(r.metricas.seca < canhao.metricas.seca);
    // compra inclui os canhões/hidrantes do projeto
    assert!(r.materiais.total() > canhao.materiais.total());
}
