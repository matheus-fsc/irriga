use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use irriga_core::emissor::ModeloEmissor;
use irriga_core::{Canhao, Config, Projeto};
use serde_json::{json, Value};

use crate::gravacao::{self, Edicao};
use crate::{carregar_projeto, emitir};

#[derive(Subcommand)]
pub enum ProjetoCmd {
    /// Cria um projeto com o catálogo e a pressão alvo de config.json.
    Novo {
        #[arg(long)]
        nome: String,
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        bomba: String,
        #[arg(long, value_name = "ARQUIVO")]
        saida: PathBuf,
        #[arg(long, default_value = ".", help = "Pasta com config.json")]
        dados: PathBuf,
        #[arg(long, default_value = "cli", help = "Autor no histórico")]
        autor: String,
    },
    /// Mostra o projeto e as posições dos canhões.
    Mostrar {
        #[arg(long, value_name = "ARQUIVO")]
        projeto: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum CatalogoCmd {
    /// Lista os modelos do projeto.
    Listar {
        #[arg(long, value_name = "ARQUIVO")]
        projeto: PathBuf,
    },
    /// Acrescenta um modelo descrito em um arquivo JSON.
    Adicionar {
        #[command(flatten)]
        edicao: Edicao,
        #[arg(long, value_name = "MODELO.json")]
        arquivo: PathBuf,
    },
    /// Substitui um modelo por outro descrito em um arquivo JSON.
    Editar {
        #[command(flatten)]
        edicao: Edicao,
        nome: String,
        #[arg(long, value_name = "MODELO.json")]
        arquivo: PathBuf,
    },
    /// Remove um modelo livre de referências no projeto.
    Remover {
        #[command(flatten)]
        edicao: Edicao,
        nome: String,
    },
}

#[derive(Subcommand)]
pub enum CanhaoCmd {
    /// Acrescenta uma posição com setor automático.
    Adicionar {
        #[command(flatten)]
        edicao: Edicao,
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        posicao: String,
        #[arg(long)]
        modelo: String,
        #[arg(long, default_value = "")]
        motivo: String,
    },
    /// Muda as coordenadas de uma posição destravada.
    Mover {
        #[command(flatten)]
        alvo: Alvo,
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        posicao: String,
    },
    /// Remove uma posição destravada.
    Remover(Alvo),
    /// Trava a posição.
    Travar(Alvo),
    /// Destrava a posição.
    Destravar(Alvo),
    /// Atualiza a justificativa para a posição.
    Motivo {
        #[command(flatten)]
        alvo: Alvo,
        texto: String,
    },
    /// Troca o modelo usado na posição.
    Modelo {
        #[command(flatten)]
        alvo: Alvo,
        nome: String,
    },
    /// Define o setor automático ou manual.
    Setor {
        #[command(flatten)]
        alvo: Alvo,
        #[arg(long, conflicts_with_all = ["inicio", "largura"])]
        auto: bool,
        #[arg(long, required_unless_present = "auto", allow_negative_numbers = true)]
        inicio: Option<f64>,
        #[arg(long, required_unless_present = "auto", allow_negative_numbers = true)]
        largura: Option<f64>,
    },
}

#[derive(Args)]
pub struct Alvo {
    #[command(flatten)]
    edicao: Edicao,
    #[arg(help = "Número do canhão no projeto, começando em 1")]
    numero: usize,
}

pub fn projeto(comando: ProjetoCmd, json: bool) -> Result<(), String> {
    match comando {
        ProjetoCmd::Novo {
            nome,
            bomba,
            saida,
            dados,
            autor,
        } => {
            if nome.trim().is_empty() {
                return Err("Informe um nome para o projeto.".into());
            }
            let bomba = coordenadas(&bomba)?;
            let cfg = Config::carregar(dados.join("config.json"))?;
            let novo = Projeto {
                nome,
                protegido: false,
                bomba,
                p_alvo: cfg.movel.pressao_alvo_linha_fixa_mca,
                fixo_por_posicao: false,
                catalogo: cfg.catalogo_canhoes,
                canhoes: Vec::new(),
                rotacao: 1.0,
                fora: Vec::new(),
                direcao_plantio: None,
                reservatorio: None,
                extra: Default::default(),
            };
            gravacao::novo(&saida, &autor, novo, json)
        }
        ProjetoCmd::Mostrar { projeto } => {
            let p = carregar_projeto(&projeto)?;
            emitir(json, &p, || {
                println!("{}", p.nome);
                println!(
                    "Bomba em {}, {} · pressão alvo {:.2} mca",
                    p.bomba[0], p.bomba[1], p.p_alvo
                );
                if p.protegido {
                    println!("Projeto protegido");
                }
                println!(
                    "{} modelo(s) no catálogo · {} canhão(ões)",
                    p.catalogo.len(),
                    p.canhoes.len()
                );
                for (i, c) in p.canhoes.iter().enumerate() {
                    let trava = if c.travado { "travado" } else { "destravado" };
                    let setor = if c.setor_auto {
                        "setor automático".to_string()
                    } else {
                        format!("setor {:.1}° com abertura de {:.1}°", c.ini, c.larg)
                    };
                    println!(
                        "{}. {} em {}, {} · {setor} · {trava}",
                        i + 1,
                        c.modelo,
                        c.x,
                        c.y
                    );
                    if !c.motivo.is_empty() {
                        println!("   Motivo: {}", c.motivo);
                    }
                }
            })
        }
    }
}

pub fn catalogo(comando: CatalogoCmd, json: bool) -> Result<(), String> {
    match comando {
        CatalogoCmd::Listar { projeto } => {
            let p = carregar_projeto(&projeto)?;
            emitir(json, &json!({"catalogo": p.catalogo}), || {
                if p.catalogo.is_empty() {
                    println!("Catálogo vazio.");
                }
                for m in &p.catalogo {
                    println!(
                        "{} · {:.2} m³/h a {:.2} mca · raio {:.2} m · R$ {:.2} · {} em estoque",
                        m.nome, m.vazao_m3h, m.pressao_nominal_mca, m.raio_m, m.preco, m.ja_tem
                    );
                }
            })
        }
        CatalogoCmd::Adicionar { edicao, arquivo } => {
            let modelo = ler_modelo(&arquivo)?;
            gravacao::atualizar(edicao, "catalogo adicionar", json, |p| {
                nome_livre(p, &modelo.nome)?;
                let detalhes = json!({"nome": modelo.nome});
                p.catalogo.push(modelo);
                Ok(detalhes)
            })
        }
        CatalogoCmd::Editar {
            edicao,
            nome,
            arquivo,
        } => {
            let modelo = ler_modelo(&arquivo)?;
            gravacao::atualizar(edicao, "catalogo editar", json, |p| {
                let i = indice_modelo(p, &nome)?;
                if modelo.nome != nome {
                    nome_livre(p, &modelo.nome)?;
                    for c in p.canhoes.iter_mut().filter(|c| c.modelo == nome) {
                        c.modelo.clone_from(&modelo.nome);
                    }
                }
                let detalhes = json!({"nome_anterior": nome, "nome": modelo.nome});
                p.catalogo[i] = modelo;
                Ok(detalhes)
            })
        }
        CatalogoCmd::Remover { edicao, nome } => {
            gravacao::atualizar(edicao, "catalogo remover", json, |p| {
                let i = indice_modelo(p, &nome)?;
                if p.canhoes.iter().any(|c| c.modelo == nome) {
                    return Err(format!("O modelo “{nome}” está em uso por um canhão."));
                }
                p.catalogo.remove(i);
                Ok(json!({"nome": nome}))
            })
        }
    }
}

pub fn canhao(comando: CanhaoCmd, json: bool) -> Result<(), String> {
    match comando {
        CanhaoCmd::Adicionar {
            edicao,
            posicao,
            modelo,
            motivo,
        } => {
            let [x, y] = coordenadas(&posicao)?;
            gravacao::atualizar(edicao, "canhao adicionar", json, |p| {
                indice_modelo(p, &modelo)?;
                p.canhoes.push(Canhao {
                    x,
                    y,
                    modelo,
                    motivo,
                    setor_auto: true,
                    ini: 0.0,
                    larg: 360.0,
                    travado: false,
                    extra: Default::default(),
                });
                Ok(json!({"numero": p.canhoes.len(), "canhao": p.canhoes.last()}))
            })
        }
        CanhaoCmd::Mover { alvo, posicao } => {
            let [x, y] = coordenadas(&posicao)?;
            alvo.atualizar("canhao mover", json, |p, i| {
                let c = &mut p.canhoes[i];
                exigir_destravado(c, i)?;
                let anterior = [c.x, c.y];
                c.x = x;
                c.y = y;
                Ok(json!({"posicao_anterior": anterior, "posicao": [x, y]}))
            })
        }
        CanhaoCmd::Remover(alvo) => alvo.atualizar("canhao remover", json, |p, i| {
            exigir_destravado(&p.canhoes[i], i)?;
            Ok(json!({"canhao": p.canhoes.remove(i)}))
        }),
        CanhaoCmd::Travar(alvo) => definir_trava(alvo, true, json),
        CanhaoCmd::Destravar(alvo) => definir_trava(alvo, false, json),
        CanhaoCmd::Motivo { alvo, texto } => alvo.atualizar("canhao motivo", json, |p, i| {
            p.canhoes[i].motivo = texto;
            Ok(json!({"motivo": p.canhoes[i].motivo}))
        }),
        CanhaoCmd::Modelo { alvo, nome } => alvo.atualizar("canhao modelo", json, |p, i| {
            indice_modelo(p, &nome)?;
            let anterior = std::mem::replace(&mut p.canhoes[i].modelo, nome);
            Ok(json!({"modelo_anterior": anterior, "modelo": p.canhoes[i].modelo}))
        }),
        CanhaoCmd::Setor {
            alvo,
            auto,
            inicio,
            largura,
        } => {
            let manual = match (inicio, largura) {
                (Some(ini), Some(larg)) if ini.is_finite() && larg > 0.0 && larg <= 360.0 => {
                    Some((ini.rem_euclid(360.0), larg))
                }
                _ if auto => None,
                _ => return Err("Informe início finito e abertura maior que 0° e até 360°.".into()),
            };
            alvo.atualizar("canhao setor", json, |p, i| {
                let c = &mut p.canhoes[i];
                c.setor_auto = auto;
                if let Some((ini, larg)) = manual {
                    c.ini = ini;
                    c.larg = larg;
                }
                Ok(json!({"setor_auto": c.setor_auto, "ini": c.ini, "larg": c.larg}))
            })
        }
    }
}

impl Alvo {
    fn atualizar(
        self,
        acao: &str,
        json: bool,
        alterar: impl FnOnce(&mut Projeto, usize) -> Result<Value, String>,
    ) -> Result<(), String> {
        gravacao::atualizar(self.edicao, acao, json, |p| {
            if !(1..=p.canhoes.len()).contains(&self.numero) {
                return Err(format!(
                    "Canhão {} inexistente. O projeto tem {} posição(ões).",
                    self.numero,
                    p.canhoes.len()
                ));
            }
            let detalhes = alterar(p, self.numero - 1)?;
            Ok(json!({"numero": self.numero, "alteracao": detalhes}))
        })
    }
}

fn definir_trava(alvo: Alvo, travado: bool, json: bool) -> Result<(), String> {
    let acao = if travado {
        "canhao travar"
    } else {
        "canhao destravar"
    };
    alvo.atualizar(acao, json, |p, i| {
        p.canhoes[i].travado = travado;
        Ok(json!({"travado": travado}))
    })
}

fn exigir_destravado(c: &Canhao, indice: usize) -> Result<(), String> {
    if c.travado {
        return Err(format!(
            "Canhão {} travado. Destrave a posição primeiro.",
            indice + 1
        ));
    }
    Ok(())
}

fn coordenadas(texto: &str) -> Result<[f64; 2], String> {
    let (x, y) = texto
        .split_once(',')
        .ok_or("Informe coordenadas no formato X,Y.")?;
    let numero = |s: &str| {
        s.trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or("Informe coordenadas finitas no formato X,Y.")
    };
    Ok([numero(x)?, numero(y)?])
}

fn indice_modelo(projeto: &Projeto, nome: &str) -> Result<usize, String> {
    projeto
        .catalogo
        .iter()
        .position(|m| m.nome == nome)
        .ok_or_else(|| format!("Modelo “{nome}” ausente do catálogo."))
}

fn nome_livre(projeto: &Projeto, nome: &str) -> Result<(), String> {
    if projeto.modelo(nome).is_some() {
        return Err(format!("Já existe um modelo chamado “{nome}”."));
    }
    Ok(())
}

fn ler_modelo(arquivo: &Path) -> Result<ModeloEmissor, String> {
    let contexto = |e: &dyn std::fmt::Display| format!("{}: {e}", arquivo.display());
    let texto = fs::read_to_string(arquivo).map_err(|e| contexto(&e))?;
    let modelo = serde_json::from_str(&texto).map_err(|e| contexto(&e))?;
    validar_modelo(&modelo).map_err(|e| contexto(&e))?;
    Ok(modelo)
}

fn validar_modelo(m: &ModeloEmissor) -> Result<(), &'static str> {
    let positivo = |n: f64| n.is_finite() && n > 0.0;
    if m.nome.trim().is_empty() {
        return Err("Informe o nome do modelo.");
    }
    if ![m.vazao_m3h, m.pressao_nominal_mca, m.raio_m]
        .into_iter()
        .all(positivo)
    {
        return Err("Vazão, pressão nominal e raio devem ser maiores que zero.");
    }
    if !positivo(m.angulo_min) || m.angulo_min > 360.0 {
        return Err("O ângulo mínimo deve ser maior que 0° e até 360°.");
    }
    if !m.preco.is_finite() || m.preco < 0.0 {
        return Err("O preço deve ser maior ou igual a zero.");
    }
    if let Some(tabela) = &m.tabela {
        if m.fonte.trim().is_empty() {
            return Err("Informe a fonte da tabela de desempenho.");
        }
        if tabela.pontos.len() < 2 {
            return Err("A tabela de desempenho deve ter pelo menos dois pontos.");
        }
        if tabela
            .pontos
            .iter()
            .any(|p| ![p.p_mca, p.q_m3h, p.r_m].into_iter().all(positivo))
        {
            return Err("Pressão, vazão e raio de cada ponto devem ser maiores que zero.");
        }
        if tabela.pontos.windows(2).any(|w| w[0].p_mca >= w[1].p_mca) {
            return Err("Ordene os pontos da tabela por pressão estritamente crescente.");
        }
    }
    Ok(())
}
