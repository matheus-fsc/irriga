//! Utilidades dos testes: caminhos e leitura dos casos exportados do Python.
#![allow(dead_code)]
use serde_json::Value;
use std::path::PathBuf;

pub fn testes() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("testes")
}
pub fn caso(nome: &str) -> Value {
    let p = testes().join("casos").join(nome);
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap()
}
pub fn dados() -> irriga_core::Dados {
    irriga_core::Dados::carregar(testes().join("dados")).expect("pacote de dados")
}
pub fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("não é número: {v}"))
}
#[track_caller]
pub fn perto(obtido: f64, esperado: f64, tol: f64, o_que: &str) {
    assert!(
        (obtido - esperado).abs() <= tol,
        "{o_que}: obtido {obtido}, esperado {esperado} (tol {tol})"
    );
}
