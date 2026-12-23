mod edicao;
mod gravacao;
mod sistemas;

use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand};
use irriga_core::{catalogo_oci, simular, Dados, Materiais, Projeto};
use serde::Serialize;
use serde_json::json;

use edicao::{CanhaoCmd, CatalogoCmd, ProjetoCmd};
use sistemas::{Aspersores, Comparacao, Gotejo, Gravidade};

const AVISO_ALPHA: &str =
    "VERSÃO ALPHA de testes, ainda em construção. Os resultados são aproximados.
Gostou da ideia? Sinta-se livre para colaborar: https://github.com/matheus-fsc/irriga";

#[derive(Parser)]
#[command(version, about = "Simula a irrigação, compara custos e edita projetos", after_help = AVISO_ALPHA)]
struct Cli {
    #[arg(long, global = true, help = "Emite a resposta em JSON")]
    json: bool,
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Calcula a irrigação e o custo dos materiais.
    Simular {
        #[command(flatten)]
        entrada: EntradaSimulacao,
        #[arg(long, help = "Simula o vento predominante")]
        vento: bool,
    },
    /// Lista os materiais a comprar.
    Compra(EntradaSimulacao),
    /// Compara o custo de sistemas de irrigação ao longo de várias safras.
    Comparar(Comparacao),
    /// Dimensiona o gotejo setorizado a partir da posição da bomba.
    Gotejo(Gotejo),
    /// Aspersores pequenos em turnos: misto (canhão + bordas), linha móvel ou malha fixa.
    Aspersores(Aspersores),
    /// Gotejo por gravidade: mangueira da captação alta → reservatório escavado → fita (sem bomba).
    Gravidade(Gravidade),
    /// Lista aspersores e fitas de um catálogo .oci.cat (OpenCADIrrigation, CC0).
    CatalogoOci {
        #[arg(value_name = "ARQUIVO", help = "Caminho do arquivo .oci.cat")]
        arquivo: PathBuf,
    },
    /// Consulta e edita os modelos de canhão.
    Catalogo {
        #[command(subcommand)]
        comando: CatalogoCmd,
    },
    /// Cria ou mostra um projeto.
    Projeto {
        #[command(subcommand)]
        comando: ProjetoCmd,
    },
    /// Edita as posições dos canhões de um projeto.
    Canhao {
        #[command(subcommand)]
        comando: CanhaoCmd,
    },
}

#[derive(Args)]
struct EntradaSimulacao {
    #[arg(long, value_name = "PASTA")]
    dados: PathBuf,
    #[arg(long, value_name = "ARQUIVO")]
    projeto: PathBuf,
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match executar(cli) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("Erro: {erro}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn executar(cli: Cli) -> Result<(), String> {
    match cli.comando {
        Comando::Projeto { comando } => edicao::projeto(comando, cli.json),
        Comando::Catalogo { comando } => edicao::catalogo(comando, cli.json),
        Comando::Canhao { comando } => edicao::canhao(comando, cli.json),
        Comando::Simular { entrada, vento } => relatorio_simulacao(entrada, vento, cli.json),
        Comando::Compra(entrada) => relatorio_compra(entrada, cli.json),
        Comando::Comparar(opcoes) => sistemas::comparar(opcoes, cli.json),
        Comando::Gotejo(opcoes) => sistemas::gotejo(opcoes, cli.json),
        Comando::Aspersores(opcoes) => sistemas::aspersores(opcoes, cli.json),
        Comando::Gravidade(opcoes) => sistemas::gravidade(opcoes, cli.json),
        Comando::CatalogoOci { arquivo } => relatorio_catalogo_oci(&arquivo, cli.json),
    }
}

fn carregar_projeto(arquivo: &Path) -> Result<Projeto, String> {
    Projeto::carregar(arquivo).map_err(|erro| format!("{}: {erro}", arquivo.display()))
}

fn emitir<T: Serialize>(json: bool, valor: &T, humano: impl FnOnce()) -> Result<(), String> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(valor).map_err(|e| e.to_string())?
        );
    } else {
        humano();
    }
    Ok(())
}

impl EntradaSimulacao {
    fn carregar(&self) -> Result<(Dados, Projeto), String> {
        let projeto = carregar_projeto(&self.projeto)?;
        for (i, canhao) in projeto.canhoes.iter().enumerate() {
            if projeto.modelo(&canhao.modelo).is_none() {
                return Err(format!(
                    "Canhão {} usa um modelo ausente do catálogo: {}.",
                    i + 1,
                    canhao.modelo
                ));
            }
        }
        Ok((Dados::carregar(&self.dados)?, projeto))
    }
}

fn resumo_compra(materiais: &Materiais) -> serde_json::Value {
    let itens: Vec<_> = materiais
        .itens
        .iter()
        .map(|item| {
            json!({
                "item": item.item,
                "quantidade": item.quantidade,
                "preco_unit": item.preco_unit,
                "total": item.total(),
                "opcional": item.opcional(),
                "obs": item.obs,
            })
        })
        .collect();
    json!({
        "cano_50_m": materiais.cano_50_m,
        "cano_75_m": materiais.cano_75_m,
        "itens": itens,
        "total_sem_opcionais": materiais.total_sem_opcionais(),
        "total_com_opcionais": materiais.total(),
    })
}

fn imprimir_totais(materiais: &Materiais) {
    println!(
        "Total sem opcionais R$ {:.2}\nTotal com opcionais R$ {:.2}",
        materiais.total_sem_opcionais(),
        materiais.total()
    );
}

fn imprimir_itens(materiais: &Materiais) {
    for item in &materiais.itens {
        println!(
            "{} × {} a R$ {:.2} = R$ {:.2} · {}",
            item.quantidade,
            item.item,
            item.preco_unit,
            item.total(),
            item.obs
        );
    }
    imprimir_totais(materiais);
}

fn relatorio_simulacao(entrada: EntradaSimulacao, vento: bool, json: bool) -> Result<(), String> {
    let (dados, projeto) = entrada.carregar()?;
    let turno = dados.demanda.turno_rega_dias;
    if !turno.is_finite() || turno <= 0.0 {
        return Err("turno_rega_dias deve ser maior que zero em demanda.json.".into());
    }
    let r = simular(&dados, &projeto, vento);
    let horas_por_dia = r.horas_por_rega / turno;
    let resposta = json!({
        "metricas": r.metricas,
        "canhoes": r.canhoes,
        "horas_por_rega": r.horas_por_rega,
        "horas_por_dia": horas_por_dia,
        "gasolina_l_por_rega": r.gasolina_l_por_rega,
        "total_compra": r.materiais.total(),
    });
    emitir(json, &resposta, || {
        let m = r.metricas;
        println!(
            "CUC {:.1}% · DU {:.1}% · Área seca {:.1}% · Água fora {:.1}%",
            100.0 * m.cuc,
            100.0 * m.du,
            100.0 * m.seca,
            100.0 * m.fora
        );
        for (i, c) in r.canhoes.iter().enumerate() {
            println!(
                "Canhão {} · {:.2} mca · {:.2} m³/h · raio {:.2} m · setor {:.1}° com abertura de {:.1}° · {:.2} h por rega",
                i + 1, c.p_mca, c.q_m3h, c.r_m, c.setor_ini, c.setor_larg, c.t_h
            );
            println!(
                "  Intensidade média {:.2} mm/h, pico {:.2} mm/h · risco de escoamento: {}",
                c.intensidade.media_mm_h, c.intensidade.pico_mm_h, c.risco_escoamento
            );
        }
        println!(
            "{:.2} h por rega · {:.2} h/dia · {:.2} L de gasolina por rega",
            r.horas_por_rega, horas_por_dia, r.gasolina_l_por_rega
        );
        imprimir_totais(&r.materiais);
    })
}

fn relatorio_compra(entrada: EntradaSimulacao, json: bool) -> Result<(), String> {
    let (dados, projeto) = entrada.carregar()?;
    let r = simular(&dados, &projeto, false);
    let m = &r.materiais;
    emitir(json, &resumo_compra(m), || {
        println!(
            "Tubulação · {:.2} m de 50 mm · {:.2} m de 75 mm",
            m.cano_50_m, m.cano_75_m
        );
        imprimir_itens(m);
    })
}

fn relatorio_catalogo_oci(arquivo: &Path, json: bool) -> Result<(), String> {
    let cat = catalogo_oci::ler(arquivo)?;
    let aspersores = catalogo_oci::aspersores(&cat);
    let fitas = catalogo_oci::fitas(&cat);
    let resposta = json!({
        "marca": cat.brand,
        "fonte": cat.source,
        "fontes": cat.sources,
        "licenca": cat.license,
        "atualizado": cat.updated,
        "aspersores": aspersores.iter().map(|m| json!({
            "nome": m.nome,
            "pressao_nominal_mca": m.pressao_nominal_mca,
            "vazao_m3h": m.vazao_m3h,
            "raio_m": m.raio_m,
            "setorial": m.angulo_min < 360.0,
            "angulo_min": m.angulo_min,
            "fonte": m.fonte,
        })).collect::<Vec<_>>(),
        "fitas": fitas.iter().map(|f| json!({
            "nome": f.nome,
            "pressao_nominal_mca": f.pressao_nominal_mca,
            "vazao_l_h_m": f.vazao_l_h_m,
            "d_int_mm": f.d_int_mm,
            "espacamento_m": null, // spacing está no nome/catalogo original; emissor linear não guarda spacing separado
            "fonte": f.fonte,
        })).collect::<Vec<_>>(),
    });
    emitir(json, &resposta, || {
        println!(
            "{} ({}), licença {} · {} aspersores, {} fitas",
            cat.brand,
            cat.source,
            cat.license,
            aspersores.len(),
            fitas.len()
        );
        if !aspersores.is_empty() {
            println!("\nAspersores (por bocal):");
            for m in &aspersores {
                let tipo = if m.angulo_min < 360.0 {
                    "setorial"
                } else {
                    "giro completo"
                };
                println!(
                    "- {} | P {:.1} mca | Q {:.3} m³/h | R {:.1} m | {}",
                    m.nome, m.pressao_nominal_mca, m.vazao_m3h, m.raio_m, tipo
                );
            }
        }
        if !fitas.is_empty() {
            println!("\nFitas gotejadoras:");
            for f in &fitas {
                println!(
                    "- {} | P {:.1} mca | {:.3} L/h/m | DI {:.1} mm",
                    f.nome, f.pressao_nominal_mca, f.vazao_l_h_m, f.d_int_mm
                );
            }
        }
    })
}
