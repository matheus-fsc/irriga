# irriga – dimensionamento de irrigação por aspersão guiado por IA (software livre)

Projeto acadêmico para ajudar produtores, agrônomos e técnicos a dimensionar irrigação
por aspersão: área (KML) → relevo → clima/demanda (FAO-56) → posicionamento de canhões/aspersores →
lâmina e uniformidade → rede de tubos e bomba → custos e lista de compra → relatório.

- `scripts/` – implementação de referência em Python (gera os números usados como teste).
- `irriga-rs/` – núcleo, CLI e interface em Rust (em construção).
- `config.yaml` – parâmetros, cada um marcado como [INFORMADO], [FONTE], [ESTIMATIVA] ou [HIPÓTESE].

Licença: GPL-3.0-or-later (ver `LICENSE`). Métodos de terceiros são citados em `dados/referencias/LEIA-ME.md`.
