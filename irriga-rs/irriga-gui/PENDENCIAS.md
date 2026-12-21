# Pendências

- Integrar as implementações de hidráulica, lâmina e tabelas de desempenho do `irriga-core`. Neste worktree esses módulos ainda contêm `todo!()`. Se o motor real entrar em pânico, a barra de status informa o uso da demonstração.
- Corrigir no núcleo os três avisos `doc_lazy_continuation` apontados pelo Clippy em `lib.rs` e `hidraulica.rs`. Para verificar só a GUI, use `cargo clippy -p irriga-gui --no-deps -- -D warnings`.
- Medir a taxa de quadros em máquinas de referência após a integração do núcleo. Pan e zoom reutilizam as texturas, e mover um objeto dispara o cálculo em segundo plano ao soltar.

## Captura sem janela

Em `irriga-rs/`, execute `cargo run --release -p irriga-gui -- --falso --captura /tmp/irriga.png`. A captura gera um PNG de 1440 × 900 e requer um adaptador compatível com wgpu. Em Linux com Mesa, é possível usar o renderizador de software com `WGPU_BACKEND=gl EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1`.
