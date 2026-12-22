mod app;
mod captura;
mod catalogo;
mod comparar;
mod historico;
mod icone;
mod mapa;
mod motor;
mod painel_dir;
mod painel_esq;
mod projeto;
mod tema;

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

pub const TAMANHO: [u32; 2] = [1440, 900];

struct Opcoes {
    dados: PathBuf,
    projeto: PathBuf,
    falso: bool,
    captura: Option<PathBuf>,
    comparar: bool,
    gotejo: bool,
}

impl Opcoes {
    fn ler() -> Result<Option<Self>, String> {
        let mut dados = None;
        let mut projeto = None;
        let mut falso = false;
        let mut captura = None;
        let mut comparar = false;
        let mut gotejo = false;
        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            let caminho = |valor: Option<OsString>| {
                valor
                    .filter(|s| !s.is_empty() && !s.to_string_lossy().starts_with("--"))
                    .map(PathBuf::from)
                    .ok_or_else(|| {
                        format!("Informe um caminho depois de {}.", arg.to_string_lossy())
                    })
            };
            match arg.to_str() {
                Some("--dados") => dados = Some(caminho(args.next())?),
                Some("--projeto") => projeto = Some(caminho(args.next())?),
                Some("--falso") => falso = true,
                Some("--comparar") => comparar = true,
                Some("--gotejo") => gotejo = true,
                Some("--captura") => captura = Some(caminho(args.next())?),
                Some("--help" | "-h") => return Ok(None),
                _ => return Err(format!("Argumento desconhecido: {}", arg.to_string_lossy())),
            }
        }
        Ok(Some(Self {
            dados: dados
                .unwrap_or_else(|| localizar("irriga-rs/testes/dados", "testes/dados", "dados")),
            projeto: projeto.unwrap_or_else(|| {
                localizar(projeto::ATUAL, projeto::ATUAL, "atual_13_posicoes.json")
            }),
            falso,
            captura,
            comparar,
            gotejo,
        }))
    }
}

fn localizar(repo: &str, workspace: &str, ao_lado: &str) -> PathBuf {
    let origens = [
        std::env::current_dir().ok(),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(std::path::Path::to_path_buf)),
    ];
    for origem in origens.into_iter().flatten() {
        for dir in origem.ancestors() {
            for relativo in [repo, workspace] {
                let candidato = dir.join(relativo);
                if candidato.exists() {
                    return candidato;
                }
            }
        }
        let candidato = origem.join(ao_lado);
        if candidato.exists() {
            return candidato;
        }
    }
    PathBuf::from(repo)
}

fn executar(opcoes: Opcoes) -> Result<(), String> {
    let dados = irriga_core::Dados::carregar(&opcoes.dados)?;
    let projeto = projeto::abrir(&opcoes.projeto, &dados.cfg)?;
    if let Some(destino) = &opcoes.captura {
        return captura::salvar(&opcoes, dados, projeto, destino);
    }
    let nativo = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(TAMANHO.map(|n| n as f32))
            .with_min_inner_size([1000.0, 640.0])
            .with_icon(icone::gerar()),
        ..Default::default()
    };
    eframe::run_native(
        "Simulador de irrigação",
        nativo,
        Box::new(move |cc| {
            Ok(Box::new(app::App::novo(
                &cc.egui_ctx,
                &opcoes,
                dados,
                projeto,
            )))
        }),
    )
    .map_err(|erro| erro.to_string())
}

fn main() -> ExitCode {
    match Opcoes::ler().and_then(|opcoes| match opcoes {
        Some(opcoes) => executar(opcoes),
        None => {
            println!("Uso: irriga-gui [--dados <pasta>] [--projeto <arquivo.json>] [--falso] [--comparar] [--gotejo] [--captura <arquivo.png>]");
            Ok(())
        }
    }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(erro) => {
            eprintln!("irriga-gui: {erro}");
            ExitCode::FAILURE
        }
    }
}
