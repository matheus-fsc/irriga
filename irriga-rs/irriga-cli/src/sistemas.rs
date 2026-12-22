use std::panic;

use clap::Args;
use irriga_core::aspersao::{self, Arranjo, OpcoesAspersao, ResultadoAspersao};
use irriga_core::custos::{self, CustoOpcao, Premissas};
use irriga_core::geo::Pt;
use irriga_core::gotejo::{self, OpcoesGotejo, ResultadoGotejo};
use irriga_core::{simular, Dados};
use serde::Serialize;
use serde_json::json;

use crate::{carregar_projeto, emitir, imprimir_itens, resumo_compra, EntradaSimulacao};

const NOME_GOTEJO: &str = "Gotejo setorizado";

#[derive(Args)]
pub struct Comparacao {
    #[command(flatten)]
    entrada: EntradaSimulacao,
    #[arg(long, value_parser = ["otimista", "pessimista"])]
    cenario: Option<String>,
    #[arg(long, value_name = "DIAS", value_parser = clap::value_parser!(u32).range(1..))]
    ciclo: Option<u32>,
    #[arg(long, value_name = "R$/L", value_parser = nao_negativo)]
    gasolina: Option<f64>,
    #[arg(long, value_name = "R$/h", value_parser = nao_negativo)]
    hora: Option<f64>,
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    safras: Option<u32>,
    #[arg(long, value_name = "FRAÇÃO", value_parser = fracao_positiva, default_value_t = 0.7,
        help = "Rotação do motor na opção \"canhão desacelerado\" (1 = acelerado)")]
    rotacao: f64,
    #[arg(long, value_name = "HORAS", value_parser = nao_negativo, help = "Horas para mudar o canhão de lugar")]
    troca_canhao: Option<f64>,
    #[arg(long, value_name = "SAFRAS", value_parser = positivo, help = "Quantas safras a fita dura")]
    vida_fita: Option<f64>,
    #[arg(long, value_name = "R$/m²", value_parser = nao_negativo,
        help = "Valor da produção por m² por safra (cobra a área deixada sem irrigação)")]
    valor_producao: Option<f64>,
}

#[derive(Args)]
pub struct Gotejo {
    #[command(flatten)]
    entrada: EntradaSimulacao,
    #[arg(long, value_name = "METROS", value_parser = positivo, help = "Distância entre as linhas de fita")]
    espacamento: Option<f64>,
    #[arg(long, value_name = "FRAÇÃO", value_parser = fracao_positiva, help = "Limite da rotação relativa da bomba")]
    rotacao_max: Option<f64>,
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..),
        help = "Número do emissor em config.json, começando em 1")]
    emissor: Option<u32>,
    #[arg(
        long,
        value_name = "GRAUS",
        allow_hyphen_values = true,
        help = "Direção das linhas (0 = leste, anti-horário). Sem ela, o programa escolhe a mais barata"
    )]
    azimute: Option<f64>,
    #[arg(
        long,
        value_name = "FRAÇÃO",
        allow_hyphen_values = true,
        help = "Cabeceira em fração de cada linha (0,5 = meio); -1 = alimentar pela ponta. Sem ela, escolhe a mais barata"
    )]
    cabeceira: Option<f64>,
}

fn nao_negativo(valor: &str) -> Result<f64, String> {
    match valor.parse::<f64>() {
        Ok(n) if n.is_finite() && n >= 0.0 => Ok(n),
        _ => Err("informe um número finito maior ou igual a zero".into()),
    }
}

fn positivo(valor: &str) -> Result<f64, String> {
    match valor.parse::<f64>() {
        Ok(n) if n.is_finite() && n > 0.0 => Ok(n),
        _ => Err("informe um número finito maior que zero".into()),
    }
}

fn fracao_positiva(valor: &str) -> Result<f64, String> {
    match valor.parse::<f64>() {
        Ok(n) if n > 0.0 && n <= 1.0 => Ok(n),
        _ => Err("informe uma fração maior que zero e menor ou igual a 1".into()),
    }
}

#[derive(Serialize)]
struct LinhaComparacao<'a> {
    #[serde(flatten)]
    custo: &'a CustoOpcao,
    reposicao_por_safra: f64,
}

pub fn comparar(args: Comparacao, json: bool) -> Result<(), String> {
    let (dados, mut projeto) = args.entrada.carregar()?;
    let mut premissas = dados.cfg.custos.clone().unwrap_or_default();
    premissas.cenario = args.cenario.unwrap_or(premissas.cenario);
    premissas.ciclo_dias_silagem = args.ciclo.unwrap_or(premissas.ciclo_dias_silagem);
    premissas.preco_gasolina_l = args.gasolina.unwrap_or(premissas.preco_gasolina_l);
    premissas.valor_hora_trabalho = args.hora.unwrap_or(premissas.valor_hora_trabalho);
    premissas.safras_horizonte = args.safras.unwrap_or(premissas.safras_horizonte);
    premissas.horas_por_troca_canhao = args
        .troca_canhao
        .unwrap_or(premissas.horas_por_troca_canhao);
    premissas.valor_producao_r_m2 = args.valor_producao.unwrap_or(premissas.valor_producao_r_m2);
    if premissas.safras_horizonte == 0 {
        return Err("O horizonte da comparação precisa ter pelo menos uma safra. Confira config.json ou use --safras.".into());
    }

    let projeto_original = projeto.clone();
    let resultado = simular(&dados, &projeto, false);
    let canhao = custos::opcao_canhao(
        &dados,
        &projeto,
        &resultado,
        &premissas,
        "Canhão móvel (projeto)",
    );
    projeto.p_alvo = 0.0;
    let resultado = simular(&dados, &projeto, false);
    let canhao_50 =
        custos::opcao_canhao(&dados, &projeto, &resultado, &premissas, "Canhão só 50 mm");
    projeto.rotacao = args.rotacao;
    let resultado = simular(&dados, &projeto, false);
    let lento = custos::opcao_canhao(
        &dados,
        &projeto,
        &resultado,
        &premissas,
        &format!("Canhão desacelerado ({:.0} %)", args.rotacao * 100.0),
    );
    // só a área deixada de fora de propósito (a área com pouca água é própria de cada sistema)
    let area_fora = (dados.grade.n_dentro() as f64 - resultado.area_irrigada_m2).max(0.0);
    let mut opcoes = vec![canhao, canhao_50, lento];

    let gotejo = opcoes_gotejo(&dados).and_then(|mut op| {
        op.cenario.clone_from(&premissas.cenario);
        op.ciclo_dias = premissas.ciclo_dias_silagem;
        op.fora.clone_from(&projeto.fora);
        op.azimute_graus = gotejo::azimute_do_plantio(&dados, &projeto);
        if let Some(v) = args.vida_fita {
            op.emissor.vida_safras = v;
        }
        projetar_gotejo(&dados, projeto.bomba, &op)
    });
    let indisponivel = match gotejo {
        Ok(r) => {
            let mut o = custos::opcao_gotejo(&dados, &r, &premissas, NOME_GOTEJO);
            o.area_nao_irrigada_m2 = area_fora;
            opcoes.push(o);
            None
        }
        Err(motivo) => Some(motivo),
    };

    let mut indisponiveis_asp = Vec::new();
    for arranjo in Arranjo::TODOS {
        match projetar_aspersao(&dados, &projeto_original, arranjo, &premissas) {
            Ok(r) => opcoes.push(r.opcao),
            Err(motivo) => indisponiveis_asp.push((arranjo.nome(), motivo)),
        }
    }

    let custos = custos::comparar(&opcoes, &premissas);
    let linhas: Vec<_> = custos
        .iter()
        .map(|custo| {
            let opcao = opcoes
                .iter()
                .find(|op| op.nome == custo.nome)
                .expect("cada custo corresponde a uma opção");
            LinhaComparacao {
                custo,
                reposicao_por_safra: opcao.reposicao_por_safra,
            }
        })
        .collect();
    let indisponiveis: Vec<_> = indisponivel
        .iter()
        .map(|motivo| json!({"nome": NOME_GOTEJO, "motivo": motivo}))
        .chain(
            indisponiveis_asp
                .iter()
                .map(|(nome, motivo)| json!({"nome": nome, "motivo": motivo})),
        )
        .collect();
    let resposta = json!({
        "premissas": premissas,
        "opcoes": linhas,
        "indisponiveis": indisponiveis,
    });

    emitir(json, &resposta, || {
        println!(
            "Cenário {} · ciclo de {} dias · horizonte de {} safras",
            premissas.cenario, premissas.ciclo_dias_silagem, premissas.safras_horizonte
        );
        println!(
            "Gasolina R$ {:.2}/L · trabalho R$ {:.2}/h\n",
            premissas.preco_gasolina_l, premissas.valor_hora_trabalho
        );
        println!(
            "{:<34}  {:>12}  {:>18}  {:>16}  {:>18}  {:>12}  {:>12}",
            "Sistema",
            "Compra R$",
            "Gasolina R$/safra",
            "Trabalho h/safra",
            "Reposição R$/safra",
            "Total R$",
            "R$/safra"
        );
        for linha in &linhas {
            let c = linha.custo;
            println!(
                "{:<34}  {:>12.2}  {:>18.2}  {:>16.2}  {:>18.2}  {:>12.2}  {:>12.2}",
                c.nome,
                c.compra,
                c.combustivel_r_safra,
                c.trabalho_h_safra,
                linha.reposicao_por_safra,
                c.total_horizonte,
                c.por_safra
            );
        }
        for c in &custos {
            for obs in &c.obs {
                println!("{} · {obs}", c.nome);
            }
        }
        if let Some(motivo) = indisponivel {
            println!("{NOME_GOTEJO} indisponível · {motivo}");
        }
        for (nome, motivo) in &indisponiveis_asp {
            println!("{nome} indisponível · {motivo}");
        }
    })
}

pub fn gotejo(args: Gotejo, json: bool) -> Result<(), String> {
    let projeto = carregar_projeto(&args.entrada.projeto)?;
    let dados = Dados::carregar(&args.entrada.dados)?;
    let mut op = opcoes_gotejo(&dados).map_err(|erro| format!("Gotejo indisponível · {erro}"))?;
    if let Some(numero) = args.emissor {
        let catalogo = &dados.cfg.catalogo_gotejo;
        op.emissor = catalogo
            .get((numero - 1) as usize)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "--emissor {numero} fora do catálogo de gotejo. Escolha de 1 a {}.",
                    catalogo.len()
                )
            })?;
    }
    op.espacamento_linhas_m = args.espacamento.unwrap_or(op.espacamento_linhas_m);
    op.rotacao_max = args.rotacao_max.unwrap_or(op.rotacao_max);
    op.fora.clone_from(&projeto.fora);
    op.azimute_graus = args
        .azimute
        .or_else(|| gotejo::azimute_do_plantio(&dados, &projeto))
        .filter(|a| *a >= 0.0);
    op.cabeceira = args.cabeceira.or(op.cabeceira);
    let r = projetar_gotejo(&dados, projeto.bomba, &op)
        .map_err(|erro| format!("Gotejo indisponível · {erro}"))?;
    let setores: Vec<_> = r
        .setores
        .iter()
        .zip(&r.hid)
        .enumerate()
        .map(|(i, (setor, hid))| {
            json!({
                "numero": i + 1,
                "linhas": setor.linhas.len(),
                "comprimento_m": setor.comprimento_m,
                "vazao_m3h": hid.vazao_m3h,
                "rotacao": hid.rotacao,
                "p_entrada_mca": hid.p_entrada_mca,
                "h_bomba_mca": hid.h_bomba_mca,
                "horas_safra": hid.horas_safra,
            })
        })
        .collect();
    let resposta = json!({
        "emissor": op.emissor.nome,
        "espacamento_linhas_m": op.espacamento_linhas_m,
        "rotacao_max": op.rotacao_max,
        "cenario": op.cenario,
        "ciclo_dias": op.ciclo_dias,
        "azimute_graus": r.azimute_graus,
        "cabeceira": r.cabeceira,
        "cabeceira_frac": r.cabeceira_frac,
        "cabeceira_reta": r.cabeceira_reta,
        "bomba": r.bomba,
        "tes": r.tes,
        "dobras": r.dobras,
        "linhas": r.linhas.len(),
        "linhas_de_fita": r.n_linhas_fita,
        "comprimento_total_m": r.comprimento_total_m,
        "setores": setores,
        "lamina_bruta_safra_mm": r.lamina_bruta_safra_mm,
        "horas_dia_pico": r.horas_dia_pico,
        "combustivel_l_safra": r.combustivel_l_safra,
        "reposicao_por_safra": r.reposicao_por_safra,
        "pontuacao": r.pontuacao,
        "materiais": resumo_compra(&r.materiais),
        "avisos": r.avisos,
    });
    emitir(json, &resposta, || {
        println!("Gotejo setorizado · {}", op.emissor.nome);
        println!(
            "{} linhas de fita ({} trechos) · {:.2} m de fita · {} setores",
            r.n_linhas_fita,
            r.linhas.len(),
            r.comprimento_total_m,
            r.setores.len()
        );
        println!("{}", descrever_tracado(&r));
        for (i, hid) in r.hid.iter().enumerate() {
            println!(
                "Setor {} · {:.2} m³/h · rotação {:.1}% · pressão na entrada {:.2} mca · {:.2} h/safra",
                i + 1, hid.vazao_m3h, 100.0 * hid.rotacao, hid.p_entrada_mca, hid.horas_safra
            );
        }
        println!(
            "Gasolina {:.2} L/safra · bomba {:.2} h/dia no pico · reposição R$ {:.2}/safra",
            r.combustivel_l_safra, r.horas_dia_pico, r.reposicao_por_safra
        );
        println!("Materiais");
        imprimir_itens(&r.materiais);
        for aviso in &r.avisos {
            println!("Aviso · {aviso}");
        }
    })
}

/// "Linhas a 130° · cabeceira no meio (50 %), 98 m de cano" – texto do traçado escolhido.
pub fn descrever_tracado(r: &ResultadoGotejo) -> String {
    let linhas = format!("Linhas a {:.0}°", r.azimute_graus);
    match &r.cabeceira {
        Some(c) => format!(
            "{linhas} · cabeceira {} a {:.0} % {} ({} entradas), fita para os dois lados · rede de cano 50: {:.0} m, {} tês, {} dobras",
            if r.cabeceira_reta { "reta" } else { "acompanhando a lavoura" },
            100.0 * r.cabeceira_frac,
            if r.cabeceira_reta { "do comprimento da lavoura" } else { "de cada linha" },
            c.len(),
            r.materiais.cano_50_m,
            r.tes,
            r.dobras,
        ),
        None => format!("{linhas} · cada linha alimentada pela ponta · rede de cano 50: {:.0} m", r.materiais.cano_50_m),
    }
}

fn opcoes_gotejo(dados: &Dados) -> Result<OpcoesGotejo, String> {
    if dados.cfg.catalogo_gotejo.is_empty() {
        return Err("O catálogo de emissores de gotejo está vazio em config.json.".into());
    }
    Ok(OpcoesGotejo::padrao(dados))
}

fn projetar_gotejo(dados: &Dados, bomba: Pt, op: &OpcoesGotejo) -> Result<ResultadoGotejo, String> {
    // A CLI executa um comando por processo. Restaura o hook antes de emitir a resposta.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let resultado = panic::catch_unwind(|| gotejo::projetar(dados, bomba, op));
    panic::set_hook(hook);
    resultado.unwrap_or_else(|payload| {
        let detalhe = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("sem detalhes");
        let detalhe = if detalhe.starts_with("not yet implemented") {
            "cálculo ainda em implementação"
        } else {
            detalhe
        };
        Err(format!("O cálculo do gotejo foi interrompido ({detalhe})."))
    })
}

#[derive(Args)]
pub struct Aspersores {
    #[command(flatten)]
    entrada: EntradaSimulacao,
    #[arg(long, value_parser = ["misto", "movel", "fixo"], default_value = "misto",
        help = "misto = canhão + aspersores nas bordas; movel = linha que muda de lugar; fixo = malha fixa")]
    arranjo: String,
}

/// Projeta aspersores pequenos com as premissas dadas, as áreas fora e a direção de plantio do projeto.
pub fn projetar_aspersao(
    dados: &Dados,
    projeto: &irriga_core::Projeto,
    arranjo: Arranjo,
    premissas: &Premissas,
) -> Result<ResultadoAspersao, String> {
    let mut op = OpcoesAspersao::padrao(dados, arranjo);
    op.premissas = premissas.clone();
    op.fora.clone_from(&projeto.fora);
    op.azimute_graus = gotejo::azimute_do_plantio(dados, projeto);
    aspersao::projetar(dados, projeto, &op)
}

pub fn aspersores(args: Aspersores, json: bool) -> Result<(), String> {
    let (dados, projeto) = args.entrada.carregar()?;
    let arranjo = match args.arranjo.as_str() {
        "movel" => Arranjo::LinhaMovel,
        "fixo" => Arranjo::MalhaFixa,
        _ => Arranjo::Misto,
    };
    let premissas = dados.cfg.custos.clone().unwrap_or_default();
    let r = projetar_aspersao(&dados, &projeto, arranjo, &premissas)?;
    let resposta = json!({
        "arranjo": r.nome,
        "modelo": r.modelo,
        "espacamento_m": r.espacamento_m,
        "azimute_graus": r.azimute_graus,
        "bomba": r.bomba,
        "linha_principal_mm": r.principal,
        "aspersores": r.aspersores,
        "aspersores_comprados": r.aspersores_comprados,
        "turnos": r.turnos,
        "metricas": r.metricas,
        "horas_por_rega": r.horas_por_rega,
        "gasolina_l_por_rega": r.gasolina_l_por_rega,
        "custo": r.custo,
        "compra": resumo_compra(&r.materiais),
        "avisos": r.avisos,
    });
    emitir(json, &resposta, || {
        println!("{} · {}", r.nome, r.modelo);
        println!(
            "{} aspersores ({} comprados), espaçamento {:.1} m, linhas a {:.0}°, principal {} mm",
            r.aspersores.len(),
            r.aspersores_comprados,
            r.espacamento_m,
            r.azimute_graus,
            r.principal
        );
        println!(
            "Uniformidade CUC {:.0} % · DU {:.0} % · pouca água {:.1} % · água fora {:.1} %",
            r.metricas.cuc * 100.0,
            r.metricas.du * 100.0,
            r.metricas.seca * 100.0,
            r.metricas.fora * 100.0
        );
        println!(
            "Por rega: {:.1} h de bomba · {:.1} L de gasolina",
            r.horas_por_rega, r.gasolina_l_por_rega
        );
        for (i, t) in r.turnos.iter().enumerate() {
            println!(
                "  turno {}: {} aspersores · {:.1} m³/h · {:.0} mca na bomba · rotação {:.0} % · {:.1} h",
                i + 1,
                t.n_aspersores,
                t.q_m3h,
                t.h_bomba_mca,
                t.rotacao * 100.0,
                t.horas_por_rega
            );
        }
        println!(
            "Compra R$ {:.2} · R$ {:.2}/safra em {} safras",
            r.custo.compra, r.custo.por_safra, premissas.safras_horizonte
        );
        imprimir_itens(&r.materiais);
        for a in &r.avisos {
            println!("Aviso · {a}");
        }
    })
}

#[derive(Args)]
pub struct Gravidade {
    #[command(flatten)]
    entrada: EntradaSimulacao,
    #[arg(long, value_name = "METROS", value_parser = positivo, default_value_t = 2.0,
        help = "Fundura total da cava do reservatório")]
    profundidade: f64,
    #[arg(
        long,
        help = "Procura no relevo o lugar mais barato por m² regado (senão usa o reservatório do projeto)"
    )]
    procurar: bool,
}

/// Gotejo por gravidade: mangueira da captação alta → reservatório escavado com lona → fita.
pub fn gravidade(args: Gravidade, json: bool) -> Result<(), String> {
    use irriga_core::gravidade;
    let (dados, projeto) = args.entrada.carregar()?;
    let mut op = opcoes_gotejo(&dados)?;
    op.fora.clone_from(&projeto.fora);
    op.azimute_graus = gotejo::azimute_do_plantio(&dados, &projeto);
    let r = if args.procurar {
        gravidade::melhor_local(&dados, args.profundidade, &op, 15.0, 250.0)
            .map(|(_, r)| r)
            .ok_or("Nenhum lugar com queda suficiente perto da lavoura")?
    } else {
        let prof = projeto
            .reservatorio
            .as_ref()
            .map_or(args.profundidade, |r| r.profundidade_m);
        let pos = projeto
            .reservatorio
            .as_ref()
            .map(|r| [r.x, r.y])
            .ok_or("O projeto não tem reservatório: use --procurar ou ponha um na interface")?;
        gravidade::projetar_em(&dados, pos, prof, &op, true)?
    };
    let g = &r.gotejo;
    let area: f64 = g.setores.iter().map(|s| s.area_m2).sum();
    let resposta = json!({
        "reservatorio": r.reservatorio,
        "cota_terreno": r.cota_terreno,
        "cota_agua_min": r.cota_agua_min,
        "mangueira_extra_m": r.mangueira_extra_m,
        "vazao_entrada_m3h": r.vazao_entrada_m3h,
        "volume_dia_m3": r.volume_dia_m3,
        "demanda_dia_m3": r.demanda_dia_m3,
        "cobertura": r.cobertura,
        "area_fita_m2": area,
        "area_max_m2": r.area_max_m2,
        "setores": g.setores.len(),
        "horas_rega_pico": g.horas_dia_pico * r.cobertura,
        "volume_util_m3": r.volume_util_m3,
        "cava": {"lado_topo_m": r.lado_topo_m, "lado_fundo_m": r.lado_fundo_m, "profundidade_m": r.profundidade_m,
                 "escavacao_m3": r.escavacao_m3, "lona_m2": r.lona_m2},
        "custo_total": r.custo_total,
        "compra": resumo_compra(&g.materiais),
        "avisos": r.avisos.iter().chain(&g.avisos).collect::<Vec<_>>(),
    });
    emitir(json, &resposta, || {
        println!(
            "Reservatório em ({:.0}, {:.0}) · terreno {:.1} m · água (mín.) {:.1} m · mangueira nova {:.0} m",
            r.reservatorio[0], r.reservatorio[1], r.cota_terreno, r.cota_agua_min, r.mangueira_extra_m
        );
        println!(
            "Chega {:.2} m³/h = {:.0} m³/dia · a fita pede {:.0} m³/dia no pico ({:.0} % coberto) · área com fita {:.0} m², a água dá para ~{:.0} m²",
            r.vazao_entrada_m3h, r.volume_dia_m3, r.demanda_dia_m3, 100.0 * r.cobertura, area, r.area_max_m2
        );
        println!(
            "{} setores · rega no pico {:.1} h/dia · {:.1} registros/dia · gasolina 0",
            g.setores.len(),
            g.horas_dia_pico * r.cobertura,
            g.trocas_dia_pico
        );
        println!(
            "Cava: {:.0} m³ úteis → {:.1} × {:.1} m em cima, {:.1} m no fundo, {:.1} m de fundura · escavação {:.0} m³ · lona {:.0} m²",
            r.volume_util_m3, r.lado_topo_m, r.lado_topo_m, r.lado_fundo_m, r.profundidade_m, r.escavacao_m3, r.lona_m2
        );
        println!("Compra: R$ {:.0}", r.custo_total);
        imprimir_itens(&g.materiais);
        if r.recorte.is_some() {
            println!("(a parte mais longe do reservatório ficou sem fita para caber na água da mangueira)");
        }
        for a in r.avisos.iter().chain(&g.avisos) {
            println!("AVISO: {a}");
        }
    })
}
