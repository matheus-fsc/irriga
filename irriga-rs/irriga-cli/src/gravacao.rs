use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use irriga_core::Projeto;
use serde_json::{json, Value};

use crate::{carregar_projeto, emitir};

#[derive(Args)]
pub struct Edicao {
    #[arg(long, value_name = "ARQUIVO")]
    projeto: PathBuf,
    #[arg(
        long,
        value_name = "ARQUIVO",
        help = "Salva o projeto em outro arquivo"
    )]
    saida: Option<PathBuf>,
    #[arg(long, default_value = "cli", help = "Autor no histórico")]
    autor: String,
}

pub fn atualizar(
    opcoes: Edicao,
    acao: &str,
    json: bool,
    alterar: impl FnOnce(&mut Projeto) -> Result<Value, String>,
) -> Result<(), String> {
    let saida = opcoes.saida.as_deref().unwrap_or(&opcoes.projeto);
    gravar(saida, &opcoes.autor, acao, json, |destino| {
        let origem = fs::canonicalize(&opcoes.projeto).map_err(|e| erro_io(&opcoes.projeto, e))?;
        let mut projeto = carregar_projeto(&origem)?;
        if projeto.protegido && origem == destino {
            return Err("Projeto protegido. Informe --saida com um arquivo diferente.".into());
        }
        if origem != destino
            && destino.try_exists().map_err(|e| erro_io(destino, e))?
            && carregar_projeto(destino)?.protegido
        {
            return Err(format!(
                "O arquivo de saída é um projeto protegido ({}).",
                saida.display()
            ));
        }
        let detalhes = alterar(&mut projeto)?;
        projeto.protegido = false;
        Ok((projeto, detalhes))
    })
}

pub fn novo(saida: &Path, autor: &str, projeto: Projeto, json: bool) -> Result<(), String> {
    gravar(saida, autor, "projeto novo", json, |destino| {
        if destino.try_exists().map_err(|e| erro_io(destino, e))? {
            return Err(format!("Já existe um arquivo em {}.", saida.display()));
        }
        let detalhes = json!({"nome": projeto.nome, "bomba": projeto.bomba});
        Ok((projeto, detalhes))
    })
}

fn gravar(
    saida: &Path,
    autor: &str,
    acao: &str,
    json: bool,
    preparar: impl FnOnce(&Path) -> Result<(Projeto, Value), String>,
) -> Result<(), String> {
    let destino = caminho_absoluto(saida)?;
    let mut nome_temporario = std::ffi::OsString::from(".");
    nome_temporario.push(
        destino
            .file_name()
            .ok_or("Informe um arquivo de projeto.")?,
    );
    nome_temporario.push(".irriga.tmp");
    let temporario = destino.with_file_name(nome_temporario);
    // O arquivo temporário também impede duas gravações simultâneas no mesmo destino.
    let mut arquivo = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporario)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                format!(
                    "Já existe um arquivo de gravação em {}.",
                    temporario.display()
                )
            } else {
                erro_io(&temporario, e)
            }
        })?;
    let resultado = (|| {
        let (mut projeto, detalhes) = preparar(&destino)?;
        let historico = projeto
            .extra
            .entry("historico")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or("O histórico do projeto deve ser um array.")?;
        historico.push(json!({
            "quando": utc_rfc3339()?,
            "autor": autor,
            "acao": acao,
            "detalhes": detalhes
        }));
        serde_json::to_writer_pretty(&mut arquivo, &projeto).map_err(|e| erro_io(saida, e))?;
        arquivo.write_all(b"\n").map_err(|e| erro_io(saida, e))?;
        arquivo.sync_all().map_err(|e| erro_io(saida, e))?;
        drop(arquivo);
        fs::rename(&temporario, &destino).map_err(|e| erro_io(saida, e))?;
        Ok::<_, String>(projeto)
    })();
    if resultado.is_err() {
        let _ = fs::remove_file(&temporario);
    }
    let projeto = resultado?;
    emitir(
        json,
        &json!({"arquivo": saida.display().to_string(), "projeto": projeto}),
        || println!("Projeto “{}” salvo em {}.", projeto.nome, saida.display()),
    )
}

fn caminho_absoluto(path: &Path) -> Result<PathBuf, String> {
    let nome = path.file_name().ok_or("Informe um arquivo de projeto.")?;
    match fs::canonicalize(path) {
        Ok(caminho) => Ok(caminho),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if path.symlink_metadata().is_ok() {
                return Err(erro_io(path, e));
            }
            let pai = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            fs::canonicalize(pai)
                .map(|pai| pai.join(nome))
                .map_err(|e| erro_io(path, e))
        }
        Err(e) => Err(erro_io(path, e)),
    }
}

fn erro_io(path: &Path, erro: impl std::fmt::Display) -> String {
    format!("{}: {erro}", path.display())
}

fn utc_rfc3339() -> Result<String, String> {
    let segundos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "O relógio do sistema está antes de 1970.")?
        .as_secs();
    let mut dias = segundos / 86_400;
    let mut ano = 1970;
    let bissexto = |a| a % 4 == 0 && (a % 100 != 0 || a % 400 == 0);
    loop {
        let dias_no_ano = 365 + u64::from(bissexto(ano));
        if dias < dias_no_ano {
            break;
        }
        dias -= dias_no_ano;
        ano += 1;
        if ano > 9999 {
            return Err("O ano do relógio do sistema está fora do intervalo RFC3339.".into());
        }
    }
    let mut mes = 1;
    for duracao in [
        31,
        28 + u64::from(bissexto(ano)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if dias < duracao {
            break;
        }
        dias -= duracao;
        mes += 1;
    }
    let dia = dias + 1;
    let (hora, minuto, segundo) = (segundos / 3600 % 24, segundos / 60 % 60, segundos % 60);
    Ok(format!(
        "{ano:04}-{mes:02}-{dia:02}T{hora:02}:{minuto:02}:{segundo:02}Z"
    ))
}
