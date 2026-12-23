use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const DADOS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../testes/dados");
const NELSON: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../testes/dados/catalogo_nelson.json"
);
const NOME_NELSON: &str = "Nelson Big Gun 75 – taper ring 0,70\" 24°";
const PROTEGIDO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../exemplos/sitio_exemplo.json"
);

struct Pasta(PathBuf);

impl Pasta {
    fn nova() -> Self {
        static ID: AtomicU32 = AtomicU32::new(0);
        let agora = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "irriga-cli-{}-{}-{}",
            std::process::id(),
            agora.as_nanos(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn executar(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_irriga"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }

    fn texto(&self, args: &[&str]) -> String {
        let output = self.executar(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        String::from_utf8(output.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        serde_json::from_str(&self.texto(&args)).unwrap()
    }

    fn falha(&self, args: &[&str], mensagem: &str) {
        let output = self.executar(args);
        assert!(!output.status.success(), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let erro = String::from_utf8_lossy(&output.stderr);
        assert!(erro.contains(mensagem), "{args:?}: {erro}");
    }

    fn novo(&self) -> Value {
        self.json(&[
            "projeto",
            "novo",
            "--dados",
            DADOS,
            "--nome",
            "Sítio de teste",
            "--bomba",
            "4.5,-2",
            "--saida",
            "projeto.json",
            "--autor",
            "pessoa",
        ])
    }

    fn ler(&self, arquivo: &str) -> Value {
        serde_json::from_slice(&self.bytes(arquivo)).unwrap()
    }

    fn bytes(&self, arquivo: &str) -> Vec<u8> {
        fs::read(self.0.join(arquivo)).unwrap()
    }

    fn salvar(&self, arquivo: &str, valor: &Value) {
        fs::write(self.0.join(arquivo), serde_json::to_vec(valor).unwrap()).unwrap();
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn projeto_novo_mostrar_e_historico() {
    let dir = Pasta::nova();
    let novo = dir.novo();
    let p = &novo["projeto"];
    assert_eq!(novo["arquivo"], "projeto.json");
    assert_eq!(p["nome"], "Sítio de teste");
    assert_eq!(p["bomba"], json!([4.5, -2.0]));
    assert_eq!(p["protegido"], false);
    assert_eq!(p["canhoes"], json!([]));
    let config: Value =
        serde_json::from_str(include_str!("../../testes/dados/config.json")).unwrap();
    assert_eq!(
        p["P_alvo"].as_f64(),
        config["movel"]["pressao_alvo_linha_fixa_mca"].as_f64()
    );
    assert_eq!(
        p["catalogo"].as_array().unwrap().len(),
        config["catalogo_canhoes"].as_array().unwrap().len()
    );
    let historico = p["historico"].as_array().unwrap();
    assert_eq!(historico.len(), 1);
    assert_eq!(historico[0]["autor"], "pessoa");
    assert_eq!(historico[0]["acao"], "projeto novo");
    assert_eq!(historico[0]["detalhes"]["bomba"], p["bomba"]);
    let quando = historico[0]["quando"].as_str().unwrap();
    assert_eq!(quando.len(), 20);
    for (i, c) in quando.bytes().enumerate() {
        match i {
            4 | 7 => assert_eq!(c, b'-'),
            10 => assert_eq!(c, b'T'),
            13 | 16 => assert_eq!(c, b':'),
            19 => assert_eq!(c, b'Z'),
            _ => assert!(c.is_ascii_digit()),
        }
    }
    assert_eq!(
        dir.json(&["projeto", "mostrar", "--projeto", "projeto.json"]),
        *p
    );
    assert_eq!(dir.ler("projeto.json"), *p);
    assert!(dir
        .texto(&["projeto", "mostrar", "--projeto", "projeto.json"])
        .contains("Sítio de teste"));
    dir.falha(
        &[
            "projeto",
            "novo",
            "--dados",
            DADOS,
            "--nome",
            "Outro",
            "--bomba",
            "0,0",
            "--saida",
            "projeto.json",
        ],
        "Já existe",
    );
    assert_eq!(dir.ler("projeto.json"), *p);
}

#[test]
fn catalogo_importa_valida_renomeia_e_remove() {
    let dir = Pasta::nova();
    dir.novo();
    let adicionar = [
        "catalogo",
        "adicionar",
        "--projeto",
        "projeto.json",
        "--arquivo",
        NELSON,
    ];
    let p = dir.json(&adicionar);
    let modelo = p["projeto"]["catalogo"].as_array().unwrap().last().unwrap();
    assert_eq!(modelo["nome"], NOME_NELSON);
    assert_eq!(modelo["tabela"]["pontos"].as_array().unwrap().len(), 9);
    assert_eq!(modelo["tabela"]["pontos"][0]["P_mca"], 17.84475);
    assert_eq!(modelo["tabela"]["pontos"][8]["P_mca"], 56.0835);
    assert_eq!(
        dir.json(&["catalogo", "listar", "--projeto", "projeto.json"])["catalogo"],
        p["projeto"]["catalogo"]
    );
    dir.falha(&adicionar, "Já existe um modelo");

    let mut mudanca = modelo.clone();
    mudanca["nome"] = json!("Nelson 75");
    mudanca["vazao_m3h"] = json!(0);
    dir.salvar("modelo.json", &mudanca);
    let editar = [
        "catalogo",
        "editar",
        NOME_NELSON,
        "--projeto",
        "projeto.json",
        "--arquivo",
        "modelo.json",
    ];
    dir.falha(&editar, "maiores que zero");
    mudanca["vazao_m3h"] = json!(20.4);
    let pontos = mudanca["tabela"]["pontos"].as_array_mut().unwrap();
    pontos.swap(0, 1);
    dir.salvar("modelo.json", &mudanca);
    dir.falha(&editar, "pressão estritamente crescente");
    mudanca["tabela"]["pontos"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    dir.salvar("modelo.json", &mudanca);

    dir.json(&[
        "canhao",
        "adicionar",
        "--projeto",
        "projeto.json",
        "--posicao",
        "40,50",
        "--modelo",
        NOME_NELSON,
    ]);
    let p = dir.json(&editar);
    assert_eq!(p["projeto"]["canhoes"][0]["modelo"], "Nelson 75");
    let h = p["projeto"]["historico"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(h["acao"], "catalogo editar");
    assert_eq!(
        h["detalhes"],
        json!({"nome_anterior": NOME_NELSON, "nome": "Nelson 75"})
    );
    let remover = [
        "catalogo",
        "remover",
        "Nelson 75",
        "--projeto",
        "projeto.json",
    ];
    let bytes = dir.bytes("projeto.json");
    dir.falha(&remover, "está em uso");
    assert_eq!(dir.bytes("projeto.json"), bytes);

    dir.json(&["canhao", "remover", "1", "--projeto", "projeto.json"]);
    let p = dir.json(&remover);
    assert!(!p["projeto"]["catalogo"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["nome"] == "Nelson 75"));
}

#[test]
fn canhao_edita_setor_modelo_motivo_e_respeita_trava() {
    let dir = Pasta::nova();
    let novo = dir.novo();
    let primeiro = novo["projeto"]["catalogo"][0]["nome"].as_str().unwrap();
    let segundo = novo["projeto"]["catalogo"][1]["nome"].as_str().unwrap();
    let p = dir.json(&[
        "canhao",
        "adicionar",
        "--projeto",
        "projeto.json",
        "--posicao",
        "10,20",
        "--modelo",
        primeiro,
    ]);
    assert_eq!(p["projeto"]["canhoes"][0]["setor_auto"], true);
    assert_eq!(p["projeto"]["historico"][1]["autor"], "cli");
    assert_eq!(p["projeto"]["historico"][1]["detalhes"]["numero"], 1);

    for numero in ["0", "2"] {
        dir.falha(
            &["canhao", "travar", numero, "--projeto", "projeto.json"],
            "inexistente",
        );
    }
    dir.json(&["canhao", "travar", "1", "--projeto", "projeto.json"]);
    let mover = [
        "canhao",
        "mover",
        "1",
        "--posicao",
        "-30,40",
        "--projeto",
        "projeto.json",
    ];
    let remover = ["canhao", "remover", "1", "--projeto", "projeto.json"];
    let bytes = dir.bytes("projeto.json");
    dir.falha(&mover, "travado");
    dir.falha(&remover, "travado");
    assert_eq!(dir.bytes("projeto.json"), bytes);

    dir.json(&["canhao", "destravar", "1", "--projeto", "projeto.json"]);
    let p = dir.json(&mover);
    assert_eq!(p["projeto"]["canhoes"][0]["x"], -30.0);
    assert_eq!(p["projeto"]["canhoes"][0]["y"], 40.0);
    dir.json(&[
        "canhao",
        "motivo",
        "1",
        "Cobre o canto",
        "--projeto",
        "projeto.json",
        "--autor",
        "agente",
    ]);
    dir.falha(
        &[
            "canhao",
            "modelo",
            "1",
            "Inexistente",
            "--projeto",
            "projeto.json",
        ],
        "ausente",
    );
    dir.json(&[
        "canhao",
        "modelo",
        "1",
        segundo,
        "--projeto",
        "projeto.json",
    ]);
    dir.falha(
        &[
            "canhao",
            "setor",
            "1",
            "--inicio",
            "0",
            "--largura",
            "361",
            "--projeto",
            "projeto.json",
        ],
        "abertura",
    );
    let p = dir.json(&[
        "canhao",
        "setor",
        "1",
        "--inicio",
        "-20",
        "--largura",
        "185",
        "--projeto",
        "projeto.json",
    ]);
    let c = &p["projeto"]["canhoes"][0];
    assert_eq!(c["setor_auto"], false);
    assert_eq!(c["ini"], 340.0);
    assert_eq!(c["larg"], 185.0);
    assert_eq!(c["modelo"], segundo);
    assert_eq!(c["motivo"], "Cobre o canto");
    assert_eq!(p["projeto"]["historico"][5]["autor"], "agente");
    let p = dir.json(&[
        "canhao",
        "setor",
        "1",
        "--auto",
        "--projeto",
        "projeto.json",
    ]);
    assert_eq!(p["projeto"]["canhoes"][0]["setor_auto"], true);
    assert_eq!(dir.json(&remover)["projeto"]["canhoes"], json!([]));
}

#[test]
fn protegido_exige_outro_arquivo_e_preserva_campos_extras() {
    let dir = Pasta::nova();
    let mut original: Value = serde_json::from_slice(&fs::read(PROTEGIDO).unwrap()).unwrap();
    original["anotacao"] = json!({"responsavel": "pessoa"});
    original["canhoes"][0]["inspecao"] = json!({"data": "2026-12-21"});
    dir.salvar("protegido.json", &original);
    let bytes = dir.bytes("protegido.json");
    let travar = ["canhao", "travar", "1", "--projeto", "protegido.json"];
    dir.falha(&travar, "--saida");
    let com_saida = |destino| {
        travar
            .into_iter()
            .chain(["--saida", destino])
            .collect::<Vec<_>>()
    };
    dir.falha(&com_saida("./protegido.json"), "--saida");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("protegido.json", dir.0.join("atalho.json")).unwrap();
        dir.falha(&com_saida("atalho.json"), "--saida");
    }

    dir.salvar("outro-protegido.json", &original);
    dir.falha(
        &com_saida("outro-protegido.json"),
        "arquivo de saída é um projeto protegido",
    );
    assert_eq!(dir.bytes("outro-protegido.json"), bytes);

    let p = dir.json(&com_saida("copia.json"));
    assert_eq!(p["arquivo"], "copia.json");
    assert_eq!(dir.bytes("protegido.json"), bytes);
    assert_eq!(p["projeto"]["protegido"], false);
    assert_eq!(p["projeto"]["canhoes"][0]["travado"], true);
    assert_eq!(p["projeto"]["anotacao"], original["anotacao"]);
    assert_eq!(
        p["projeto"]["canhoes"][0]["inspecao"],
        original["canhoes"][0]["inspecao"]
    );
    let p = dir.json(&["canhao", "destravar", "1", "--projeto", "copia.json"]);
    assert_eq!(p["projeto"]["historico"][0]["acao"], "canhao travar");
    assert_eq!(p["projeto"]["historico"][1]["acao"], "canhao destravar");
    assert_eq!(p["projeto"]["canhoes"][0]["travado"], false);
}

#[test]
fn gravacao_em_andamento_preserva_projeto() {
    let dir = Pasta::nova();
    dir.novo();
    let original = dir.bytes("projeto.json");
    fs::write(
        dir.0.join(".projeto.json.irriga.tmp"),
        b"edicao em andamento",
    )
    .unwrap();
    dir.falha(
        &[
            "catalogo",
            "adicionar",
            "--projeto",
            "projeto.json",
            "--arquivo",
            NELSON,
        ],
        "Já existe um arquivo de gravação",
    );
    assert_eq!(dir.bytes("projeto.json"), original);
    assert_eq!(
        dir.bytes(".projeto.json.irriga.tmp"),
        b"edicao em andamento"
    );
}

#[test]
fn comparar_ordena_custos_e_aplica_premissas_da_cli() {
    let dir = Pasta::nova();
    let resposta = dir.json(&[
        "comparar",
        "--dados",
        DADOS,
        "--projeto",
        PROTEGIDO,
        "--cenario",
        "otimista",
        "--ciclo",
        "80",
        "--gasolina",
        "7.25",
        "--hora",
        "0",
        "--safras",
        "3",
    ]);
    let pr = &resposta["premissas"];
    assert_eq!(pr["cenario"], "otimista");
    assert_eq!(pr["ciclo_dias_silagem"], 80);
    assert_eq!(pr["preco_gasolina_l"], 7.25);
    assert_eq!(pr["valor_hora_trabalho"], 0.0);
    assert_eq!(pr["safras_horizonte"], 3);
    assert_eq!(pr["horas_por_troca_canhao"], 0.5);

    let opcoes = resposta["opcoes"].as_array().unwrap();
    for nome in ["Canhão móvel (projeto)", "Canhão só 50 mm"] {
        let custo = opcoes.iter().find(|op| op["nome"] == nome).unwrap();
        assert_eq!(custo["trabalho_r_safra"], 0.0);
        assert!(custo["trabalho_h_safra"].as_f64().unwrap() > 0.0);
        assert!(custo["combustivel_r_safra"].as_f64().unwrap() > 0.0);
        assert_eq!(custo["reposicao_por_safra"], 0.0);
        let total = custo["total_horizonte"].as_f64().unwrap();
        assert!((total / 3.0 - custo["por_safra"].as_f64().unwrap()).abs() < 1e-9);
    }
    assert!(opcoes.windows(2).all(|par| {
        par[0]["total_horizonte"].as_f64().unwrap() <= par[1]["total_horizonte"].as_f64().unwrap()
    }));
    // O catálogo real também exercita a recuperação do pânico enquanto projetar estiver em aberto.
    let indisponiveis = resposta["indisponiveis"].as_array().unwrap();
    if let Some(indisponivel) = indisponiveis.first() {
        assert_eq!(indisponivel["nome"], "Gotejo setorizado");
        assert!(!indisponivel["motivo"].as_str().unwrap().is_empty());
        assert_eq!(opcoes.len(), 2);
    } else {
        assert!(opcoes.iter().any(|op| op["nome"] == "Gotejo setorizado"));
    }
}

#[test]
fn comparar_com_gotejo_indisponivel_retorna_sucesso() {
    let dir = Pasta::nova();
    for arquivo in ["geo.json", "dem.json", "demanda.json"] {
        fs::copy(PathBuf::from(DADOS).join(arquivo), dir.0.join(arquivo)).unwrap();
    }
    let mut cfg: Value =
        serde_json::from_slice(&fs::read(PathBuf::from(DADOS).join("config.json")).unwrap())
            .unwrap();
    cfg["catalogo_gotejo"] = json!([]);
    dir.salvar("config.json", &cfg);

    let args = ["comparar", "--dados", ".", "--projeto", PROTEGIDO];
    let texto = dir.texto(&args);
    assert!(texto.contains("Canhão móvel (projeto)"));
    assert!(texto.contains("Canhão só 50 mm"));
    assert!(texto.contains("Canhão desacelerado"));
    assert!(texto.contains("Gotejo setorizado indisponível"));
    assert!(texto.contains("catálogo de emissores de gotejo está vazio"));

    let resposta = dir.json(&args);
    // 3 de canhão + 3 de aspersores pequenos (misto, linha móvel, malha fixa)
    assert_eq!(resposta["opcoes"].as_array().unwrap().len(), 6);
    for (chave, valor) in cfg["custos"].as_object().unwrap() {
        assert_eq!(&resposta["premissas"][chave], valor, "premissa {chave}");
    }
    let indisponiveis = resposta["indisponiveis"].as_array().unwrap();
    assert_eq!(indisponiveis.len(), 1);
    assert_eq!(indisponiveis[0]["nome"], "Gotejo setorizado");
    assert!(indisponiveis[0]["motivo"]
        .as_str()
        .unwrap()
        .contains("catálogo"));

    dir.falha(
        &["gotejo", "--dados", ".", "--projeto", PROTEGIDO, "--json"],
        "Gotejo indisponível",
    );
}

#[test]
fn comparar_e_gotejo_rejeitam_argumentos_invalidos() {
    let dir = Pasta::nova();
    for (comando, opcao, valor) in [
        ("comparar", "--cenario", "base"),
        ("comparar", "--ciclo", "0"),
        ("comparar", "--gasolina", "NaN"),
        ("comparar", "--hora", "-1"),
        ("comparar", "--safras", "0"),
        ("gotejo", "--espacamento", "0"),
        ("gotejo", "--espacamento", "inf"),
        ("gotejo", "--rotacao-max", "1.5"),
        ("gotejo", "--emissor", "0"),
        ("gotejo", "--emissor", "999"),
    ] {
        let parametro = format!("{opcao}={valor}");
        dir.falha(
            &[
                comando,
                "--dados",
                DADOS,
                "--projeto",
                PROTEGIDO,
                &parametro,
                "--json",
            ],
            opcao,
        );
    }
}

#[test]
#[ignore = "depende de hidráulica+lâmina"]
fn simular_mostra_metricas_e_horas_por_dia() {
    let dir = Pasta::nova();
    let r = dir.json(&[
        "simular",
        "--dados",
        DADOS,
        "--projeto",
        PROTEGIDO,
        "--vento",
    ]);
    for chave in ["cuc", "du", "seca", "fora"] {
        assert!(r["metricas"][chave].is_number());
    }
    let projeto: Value = serde_json::from_slice(&fs::read(PROTEGIDO).unwrap()).unwrap();
    assert_eq!(
        r["canhoes"].as_array().unwrap().len(),
        projeto["canhoes"].as_array().unwrap().len()
    );
    assert!(r["canhoes"][0]["intensidade"]["media_mm_h"].is_number());
    assert!(r["canhoes"][0]["risco_escoamento"].is_string());
    let dias = 9.0;
    let horas_por_rega = r["horas_por_rega"].as_f64().unwrap();
    assert!((r["horas_por_dia"].as_f64().unwrap() - horas_por_rega / dias).abs() < 1e-10);
}

#[test]
#[ignore = "depende de hidráulica+lâmina"]
fn compra_mostra_itens_e_totais() {
    let dir = Pasta::nova();
    let r = dir.json(&["compra", "--dados", DADOS, "--projeto", PROTEGIDO]);
    let itens = r["itens"].as_array().unwrap();
    assert!(itens.iter().any(|i| i["opcional"] == true));
    let total_com = r["total_com_opcionais"].as_f64().unwrap();
    let total_sem = r["total_sem_opcionais"].as_f64().unwrap();
    assert!(total_com > total_sem && total_sem > 0.0);
}
