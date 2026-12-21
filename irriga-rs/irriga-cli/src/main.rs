//! irriga – linha de comando. DONO: Codex D.
//! Subcomandos previstos (todos com --json para agentes/MCP):
//!   irriga simular  --dados <pasta> --projeto <arquivo> [--vento]   → métricas, canhões, horas, gasolina
//!   irriga compra   --dados <pasta> --projeto <arquivo>             → lista de compra e totais
//!   irriga catalogo --projeto <arquivo> [listar|adicionar|editar]    → modelos de emissor
//!   irriga projeto  novo|mostrar|canhao (adicionar|mover|remover|travar|motivo) …
fn main() {
    eprintln!("irriga-cli: em construção (Codex D)");
    std::process::exit(2);
}
