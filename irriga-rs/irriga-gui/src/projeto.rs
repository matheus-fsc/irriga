use irriga_core::{Config, Projeto, Resultado};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use crate::historico::Historico;

pub const ATUAL: &str = "dados/projetos/atual_13_posicoes.json";

pub fn abrir(caminho: &Path, cfg: &Config) -> Result<Projeto, String> {
    let ler = || -> Result<Projeto, String> {
        let texto = fs::read_to_string(caminho).map_err(|e| e.to_string())?;
        let mut documento: Value = serde_json::from_str(&texto).map_err(|e| e.to_string())?;
        let campos = documento
            .as_object_mut()
            .ok_or("Esperado um objeto de projeto.")?;
        campos
            .entry("catalogo")
            .or_insert_with(|| json!(cfg.catalogo_canhoes));
        campos
            .entry("P_alvo")
            .or_insert_with(|| json!(cfg.movel.pressao_alvo_linha_fixa_mca));
        let projeto: Projeto = serde_json::from_value(documento).map_err(|e| e.to_string())?;
        if projeto.catalogo.is_empty() {
            return Err("O catálogo precisa ter pelo menos um modelo.".into());
        }
        for (i, canhao) in projeto.canhoes.iter().enumerate() {
            if projeto.modelo(&canhao.modelo).is_none() {
                return Err(format!(
                    "Canhão nº {} usa um modelo ausente do catálogo: {}.",
                    i + 1,
                    canhao.modelo
                ));
            }
        }
        Ok(projeto)
    };
    ler().map_err(|erro| format!("{}: {erro}", caminho.display()))
}

pub fn pode_gravar(projeto: &Projeto, origem: Option<&Path>, destino: &Path) -> Result<(), String> {
    let protegido = || {
        format!(
            "Projeto protegido. Escolha outro arquivo para salvar: {}",
            destino.display()
        )
    };

    if projeto.protegido && origem.is_some_and(|origem| mesmo_arquivo(origem, destino)) {
        return Err(protegido());
    }
    match fs::read(destino) {
        Ok(bytes) => {
            let documento = serde_json::from_slice::<Value>(&bytes).ok();
            if documento
                .as_ref()
                .and_then(|doc| doc["protegido"].as_bool())
                == Some(true)
            {
                return Err(protegido());
            }
        }
        Err(erro) if erro.kind() == io::ErrorKind::NotFound => {}
        Err(erro) => return Err(format!("{}: {erro}", destino.display())),
    }
    Ok(())
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    a == b || fs::canonicalize(a).is_ok_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b))
}

pub fn gravar(
    projeto: &Projeto,
    historico: &Historico,
    origem: Option<&Path>,
    destino: &Path,
    como: bool,
    resultado: Option<&Resultado>,
) -> Result<Projeto, String> {
    pode_gravar(projeto, origem, destino)?;

    let mut copia = projeto.clone();
    if como {
        copia.protegido = false;
        if let Some(nome) = destino.file_stem().and_then(|s| s.to_str()) {
            copia.nome = nome.replace('_', " ");
        }
    }
    historico.aplicar(&mut copia);
    if let Some(resultado) = resultado {
        copia
            .extra
            .insert("metricas".into(), json!(resultado.metricas));
        for (canhao, r) in copia.canhoes.iter_mut().zip(&resultado.canhoes) {
            canhao.extra.insert(
                "resultado".into(),
                json!({
                    "P_mca": r.p_mca, "Q_m3h": r.q_m3h, "R_m": r.r_m, "t_h": r.t_h,
                    "setor_ini": r.setor_ini, "setor_larg": r.setor_larg,
                }),
            );
        }
    } else {
        copia.extra.remove("metricas");
        for canhao in &mut copia.canhoes {
            canhao.extra.remove("resultado");
        }
    }
    let pasta = destino
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    static SEQUENCIA: AtomicU64 = AtomicU64::new(0);
    let (temporario, mut arquivo) = loop {
        let n = SEQUENCIA.fetch_add(1, Ordering::Relaxed);
        let temporario = pasta.join(format!(".irriga-{}-{n}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)
        {
            Ok(arquivo) => break (temporario, arquivo),
            Err(erro) if erro.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(erro) => return Err(format!("{}: {erro}", temporario.display())),
        }
    };
    let escrita = serde_json::to_writer_pretty(&mut arquivo, &copia)
        .map_err(io::Error::from)
        .and_then(|()| arquivo.sync_all());
    drop(arquivo);
    let resultado = escrita
        .map_err(|erro| format!("{}: {erro}", destino.display()))
        .and_then(|()| pode_gravar(projeto, origem, destino))
        .and_then(|()| {
            fs::rename(&temporario, destino)
                .map_err(|erro| format!("{}: {erro}", destino.display()))
        });
    if resultado.is_err() {
        let _ = fs::remove_file(&temporario);
    }
    resultado.map(|()| copia)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn protege_origem_e_destinos_protegidos_e_permite_copia() {
        struct Pasta(std::path::PathBuf);
        impl Drop for Pasta {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let pasta = Pasta(std::env::temp_dir().join(format!(
            "irriga-gui-teste-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        )));
        fs::create_dir(&pasta.0).unwrap();
        let original = pasta.0.join("original.json");
        let outro_protegido = pasta.0.join("outro.json");
        let copia = pasta.0.join("nova_copia.json");
        let conteudo = json!({
            "nome": "Original", "protegido": true, "bomba": [0, 0],
            "P_alvo": 25, "catalogo": [], "canhoes": [], "metadado": 42
        });
        fs::write(&original, conteudo.to_string()).unwrap();
        fs::write(&outro_protegido, conteudo.to_string()).unwrap();
        let projeto = Projeto::carregar(&original).unwrap();
        let mut historico = Historico::default();
        historico.registrar("mover_bomba", json!({"depois": [3, 4]}));
        assert!(gravar(&projeto, &historico, Some(&original), &original, true, None).is_err());
        assert!(gravar(
            &projeto,
            &historico,
            Some(&original),
            &outro_protegido,
            true,
            None
        )
        .is_err());
        let salva = gravar(&projeto, &historico, Some(&original), &copia, true, None).unwrap();
        assert!(!salva.protegido);
        assert_eq!(salva.nome, "nova copia");
        assert_eq!(Projeto::carregar(&copia).unwrap().extra["metadado"], 42);
        assert_eq!(salva.extra["historico"][0]["acao"], "mover_bomba");
        assert_eq!(fs::read_to_string(original).unwrap(), conteudo.to_string());
    }
}
