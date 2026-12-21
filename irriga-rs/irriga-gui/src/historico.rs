use irriga_core::Projeto;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct Historico {
    pendentes: Vec<Value>,
    editando_motivo: bool,
}

impl Historico {
    pub fn vazio(&self) -> bool {
        self.pendentes.is_empty()
    }

    pub fn finalizar_motivo(&mut self) {
        self.editando_motivo = false;
    }

    pub fn registrar(&mut self, acao: &str, detalhes: Value) {
        let quando = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        // Agrupa as teclas digitadas no mesmo motivo, conservando seu valor original.
        if self.editando_motivo && acao == "motivo" {
            if let Some(ultimo) = self.pendentes.last_mut().filter(|ultimo| {
                ultimo["acao"] == acao && ultimo["detalhes"]["canhao"] == detalhes["canhao"]
            }) {
                ultimo["quando"] = json!(quando);
                ultimo["detalhes"]["depois"] = detalhes["depois"].clone();
                if ultimo["detalhes"]["antes"] == ultimo["detalhes"]["depois"] {
                    self.pendentes.pop();
                }
                return;
            }
        }
        self.editando_motivo = acao == "motivo";
        self.pendentes.push(json!({
            "quando": quando,
            "autor": "pessoa",
            "acao": acao,
            "detalhes": detalhes,
        }));
    }

    pub fn aplicar(&self, projeto: &mut Projeto) {
        if self.vazio() {
            return;
        }
        let historico = projeto
            .extra
            .entry("historico")
            .or_insert_with(|| json!([]));
        if !historico.is_array() {
            *historico = json!([historico.take()]);
        }
        historico
            .as_array_mut()
            .expect("histórico convertido em lista")
            .extend(self.pendentes.iter().cloned());
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preserva_registros_e_acumula_edicoes_do_motivo() {
        let mut projeto = serde_json::from_value(json!({
            "nome": "Teste", "bomba": [0, 0], "P_alvo": 25,
            "catalogo": [], "canhoes": [], "historico": [{"autor": "agente"}]
        }))
        .unwrap();
        let mut historico = Historico::default();
        historico.registrar("mover_canhao", json!({"canhao": 1, "depois": [1, 2]}));
        historico.registrar("motivo", json!({"canhao": 1, "antes": "", "depois": "P"}));
        historico.registrar(
            "motivo",
            json!({"canhao": 1, "antes": "P", "depois": "Perto da margem"}),
        );
        historico.finalizar_motivo();
        historico.registrar(
            "motivo",
            json!({"canhao": 1, "antes": "Perto da margem", "depois": "Perto do córrego"}),
        );
        historico.aplicar(&mut projeto);
        let registros = projeto.extra["historico"].as_array().unwrap();
        assert_eq!(registros.len(), 4);
        assert_eq!(registros[0]["autor"], "agente");
        assert_eq!(registros[1]["autor"], "pessoa");
        assert!(registros[1]["quando"].is_number());
        assert_eq!(registros[2]["detalhes"]["antes"], "");
        assert_eq!(registros[2]["detalhes"]["depois"], "Perto da margem");
        assert_eq!(registros[3]["detalhes"]["depois"], "Perto do córrego");
    }

    #[test]
    fn descarta_edicao_desfeita_do_motivo() {
        let mut historico = Historico::default();
        historico.registrar("motivo", json!({"canhao": 1, "antes": "A", "depois": "AB"}));
        historico.registrar("motivo", json!({"canhao": 1, "antes": "AB", "depois": "A"}));
        assert!(historico.vazio());
    }
}
