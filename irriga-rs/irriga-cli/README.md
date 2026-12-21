# irriga

A CLI simula a rega, dimensiona sistemas de gotejo, compara seus custos com os de canhões e edita projetos JSON compartilhados com o núcleo do irriga.

Instale o binário a partir de `irriga-rs/` com `cargo install --path irriga-cli`. Os exemplos abaixo partem dessa pasta. Durante o desenvolvimento, também é possível usar `cargo run -p irriga-cli --` seguido dos argumentos.

## Uso

```sh
irriga projeto novo --dados testes/dados --nome "Sítio" --bomba 450204,7780062 --saida sitio.json
irriga projeto mostrar --projeto sitio.json

irriga catalogo adicionar --projeto sitio.json --arquivo testes/dados/catalogo_nelson.json
irriga catalogo listar --projeto sitio.json --json
irriga catalogo editar 'Nelson Big Gun 75 – taper ring 0,70" 24°' --projeto sitio.json --arquivo modelo-revisado.json

irriga canhao adicionar --projeto sitio.json --posicao 450120,7780080 --modelo "Phelps 619 (20.000 L/h, 30 m)"
irriga canhao mover 1 --projeto sitio.json --posicao 450121,7780082
irriga canhao motivo 1 "Cobre o canto da lavoura" --projeto sitio.json --autor pessoa
irriga canhao modelo 1 "Phelps 9.000 L/h (25 m)" --projeto sitio.json
irriga canhao setor 1 --inicio 90 --largura 180 --projeto sitio.json
irriga canhao setor 1 --auto --projeto sitio.json
irriga canhao travar 1 --projeto sitio.json
irriga canhao destravar 1 --projeto sitio.json
irriga canhao remover 1 --projeto sitio.json
irriga catalogo remover 'Nelson Big Gun 75 – taper ring 0,70" 24°' --projeto sitio.json

irriga simular --dados testes/dados --projeto ../dados/projetos/atual_13_posicoes.json --vento --json
irriga compra --dados testes/dados --projeto ../dados/projetos/atual_13_posicoes.json
irriga comparar --dados testes/dados --projeto ../dados/projetos/atual_13_posicoes.json --cenario pessimista --ciclo 100 --gasolina 6.50 --hora 15 --safras 5
irriga gotejo --dados testes/dados --projeto ../dados/projetos/atual_13_posicoes.json --espacamento 1.6 --rotacao-max 0.75 --emissor 1 --json

irriga canhao travar 1 --projeto ../dados/projetos/atual_13_posicoes.json --saida alternativa.json --autor agente
```

- `projeto novo` lê `catalogo_canhoes` e `movel.pressao_alvo_linha_fixa_mca` de `config.json`. Use `--dados` para indicar a pasta da configuração. O padrão é a pasta corrente. Escolha um arquivo de saída novo.
- `catalogo adicionar` e `catalogo editar` leem um objeto de modelo por arquivo, como [o modelo Nelson](../testes/dados/catalogo_nelson.json). A edição substitui o modelo inteiro e, caso mude o nome, atualiza as referências dos canhões. Para excluir um modelo, primeiro troque o modelo dos canhões que o usam. Vazão, pressão, raio e ângulo mínimo são positivos. O ângulo mínimo pode chegar a 360°. Preço e número de unidades já disponíveis aceitam zero. Uma tabela exige fonte, dois ou mais pontos positivos e pressões estritamente crescentes. O modelo Nelson usa a linha de 3 bar como referência nominal.
- As coordenadas da bomba e dos canhões são UTM em metros, no formato `X,Y`, com ponto decimal. A numeração segue a ordem atual do projeto, começando em 1. Após remover uma posição, as seguintes são renumeradas. Para mover ou remover uma posição travada, destrave-a primeiro.
- O setor manual usa graus no sentido anti-horário a partir do leste. O início é normalizado para `[0, 360)` e a abertura deve estar em `(0, 360]`. `--auto` volta a usar o setor calculado pelo núcleo.
- Toda gravação acrescenta uma entrada a `historico`. Use `--autor` para identificá-la. O padrão é `cli`. Para editar um projeto protegido, passe `--saida` com um caminho diferente. A cópia pode ser editada no lugar. A proteção também vale para um projeto existente indicado em `--saida`.
- `comparar` usa `custos` de `config.json` quando presente. Os padrões são cenário pessimista, ciclo de 100 dias, gasolina a R$ 6,50/L, trabalho a R$ 15/h e horizonte de cinco safras. Os argumentos substituem essas premissas. O cenário aceita `otimista` ou `pessimista`. O ciclo e o horizonte são inteiros positivos. Os preços são números finitos a partir de zero. Use `--hora 0` para excluir do custo as horas de trabalho da família.
- `gotejo` usa a posição da bomba do projeto e o catálogo `catalogo_gotejo` de `config.json`. O espaçamento é positivo em metros, com padrão de 1,6 m. A rotação máxima é uma fração em `(0, 1]`, com padrão de 0,75. `--emissor` indica a posição no catálogo e começa em 1, que também é o padrão. Use ponto decimal na linha de comando.

## Contrato de saída JSON

Passe `--json` em qualquer comando listado. Um sucesso retorna código 0 e um único objeto JSON em stdout. Uma falha retorna código diferente de 0, stdout vazio e diagnóstico em stderr. A ordem dos campos dos objetos é livre. Os arrays de catálogo e canhões seguem a ordem do projeto. Valores monetários usam reais. Os esquemas abaixo usam `?` para campos opcionais e `[]` para arrays.

### `simular`

```text
{
  metricas: { cuc: número, du: número, seca: número, fora: número },
  canhoes: [{
    p_mca: número, h_mca: número, q_m3h: número, r_m: número,
    setor_ini: número, setor_larg: número, t_h: número,
    intensidade: { media_mm_h: número, pico_mm_h: número },
    risco_escoamento: "ok" | "atenção" | "escoamento"
  }],
  horas_por_rega: número,
  horas_por_dia: número,
  gasolina_l_por_rega: número,
  total_compra: número
}
```

As métricas são frações. `seca` mede a área com menos de metade da média da lâmina e `fora` mede a fração de água aplicada fora da lavoura. Cada entrada de `canhoes` corresponde à posição no projeto. `p_mca` é a pressão no emissor e `h_mca` é a altura manométrica da bomba. O setor usa graus e `t_h` indica as horas por posição em uma rega. `horas_por_dia` divide as horas por rega por `demanda.turno_rega_dias`. `total_compra` inclui opcionais. A opção `--vento` usa o vento predominante do núcleo.

### `compra`

```text
{
  cano_50_m: número,
  cano_75_m: número,
  itens: [{
    item: texto, quantidade: inteiro, preco_unit: número, total: número,
    opcional: booleano, obs: texto
  }],
  total_sem_opcionais: número,
  total_com_opcionais: número
}
```

Os comprimentos são os usados no projeto. As quantidades de barras na lista já descontam o estoque quando aplicável. O cálculo usa a simulação com vento desativado.

### `comparar`

```text
{
  premissas: {
    cenario: texto, ciclo_dias_silagem: inteiro, safras_horizonte: inteiro,
    preco_gasolina_l: número, valor_hora_trabalho: número,
    horas_por_troca_canhao: número, horas_por_troca_registro: número,
    horas_instalar_recolher_fita_por_ha: número, filtro_perda_mca: número
  },
  opcoes: [{
    nome: texto, compra: número, combustivel_r_safra: número,
    trabalho_h_safra: número, trabalho_r_safra: número, reposicao_por_safra: número,
    operacional_safra: número, total_horizonte: número, por_safra: número,
    horas_bomba_dia_pico: número, obs: texto[]
  }],
  indisponiveis: [{ nome: texto, motivo: texto }]
}
```

`opcoes` contém as opções calculadas em ordem crescente de `total_horizonte`. A compra exclui opcionais. O custo operacional soma combustível, trabalho e reposição por safra. O total soma a compra ao custo operacional de todas as safras. `por_safra` divide o total pelo número de safras.

O comando simula “Canhão móvel (projeto)” e “Canhão só 50 mm”, com pressão alvo zero na segunda simulação. “Gotejo setorizado” usa o mesmo cenário e ciclo que os canhões, com os demais parâmetros padrão de gotejo. Se o cálculo de gotejo falhar, o comando retorna código 0 e registra o gotejo em `indisponiveis` com o motivo. Quando as três opções são calculadas, esse array fica vazio.

### `gotejo`

```text
{
  emissor: texto, espacamento_linhas_m: número, rotacao_max: número,
  cenario: texto, ciclo_dias: inteiro,
  azimute_graus: número, linhas: inteiro, comprimento_total_m: número,
  setores: [{
    numero: inteiro, linhas: inteiro, comprimento_m: número, vazao_m3h: número,
    rotacao: número, p_entrada_mca: número, h_bomba_mca: número, horas_safra: número
  }],
  lamina_bruta_safra_mm: número, horas_dia_pico: número, combustivel_l_safra: número,
  reposicao_por_safra: número, materiais: objeto de compra, avisos: texto[]
}
```

`linhas` é a contagem de trechos de fita. Os setores seguem a ordem do projeto de gotejo e são numerados a partir de 1. `rotacao` e `rotacao_max` são frações da rotação máxima da bomba. `p_entrada_mca` é a pressão na entrada das linhas e `h_bomba_mca` é a altura manométrica da bomba. `materiais` usa o mesmo esquema de `compra`. Uma falha no cálculo de gotejo retorna código diferente de 0.

### `projeto mostrar` e `catalogo listar`

`projeto mostrar` retorna o objeto `Projeto` abaixo. `catalogo listar` retorna `{ catalogo: Modelo[] }`.

```text
Projeto {
  nome: texto, protegido: booleano, bomba: [número, número],
  P_alvo: número, fixo_por_posicao: booleano, catalogo: Modelo[], canhoes: Canhao[],
  historico?: Registro[],
  ...campos extras do projeto
}

Modelo {
  nome: texto, vazao_m3h: número, pressao_nominal_mca: número, raio_m: número,
  preco: número, ja_tem: inteiro, angulo_min: número, fonte: texto,
  tabela?: { pontos: [{ P_mca: número, Q_m3h: número, R_m: número }] }
}

Canhao {
  x: número, y: número, modelo: texto, setor_auto: booleano, ini: número,
  larg: número, travado: booleano, motivo: texto,
  ...campos extras do canhão
}

Registro {
  quando: texto RFC3339 UTC (YYYY-MM-DDTHH:MM:SSZ),
  autor: texto, acao: texto, detalhes: objeto
}
```

Os campos extras de `Projeto` e `Canhao` ficam na raiz dos respectivos objetos. A entrada de `catalogo adicionar` e `catalogo editar` segue o esquema `Modelo`, com `preco`, `ja_tem`, `angulo_min` e `fonte` opcionais. Os padrões são 0, 0, 180 e texto vazio. A tabela Nelson usa a conversão `P_mca = bar × 10,197`.

### Comandos de gravação

Todos retornam `{ arquivo: texto, projeto: Projeto }`. `arquivo` é o caminho usado na linha de comando para gravar. O último registro de `projeto.historico` recebe o nome do comando em `acao` e os seguintes campos em `detalhes`.

| Comando e valor de `acao` | Objeto `detalhes` |
| --- | --- |
| `projeto novo` | `{ nome: texto, bomba: [número, número] }` |
| `catalogo adicionar` | `{ nome: texto }` |
| `catalogo editar` | `{ nome_anterior: texto, nome: texto }` |
| `catalogo remover` | `{ nome: texto }` |
| `canhao adicionar` | `{ numero: inteiro, canhao: Canhao }` |
| `canhao mover` | `{ numero: inteiro, alteracao: { posicao_anterior: [número, número], posicao: [número, número] } }` |
| `canhao remover` | `{ numero: inteiro, alteracao: { canhao: Canhao } }` |
| `canhao travar` | `{ numero: inteiro, alteracao: { travado: true } }` |
| `canhao destravar` | `{ numero: inteiro, alteracao: { travado: false } }` |
| `canhao motivo` | `{ numero: inteiro, alteracao: { motivo: texto } }` |
| `canhao modelo` | `{ numero: inteiro, alteracao: { modelo_anterior: texto, modelo: texto } }` |
| `canhao setor` | `{ numero: inteiro, alteracao: { setor_auto: booleano, ini: número, larg: número } }` |

A gravação usa um temporário `.NOME.irriga.tmp` na pasta de destino. Ele impede que duas instâncias da CLI gravem ao mesmo tempo no mesmo caminho. Se o processo for interrompido à força, remova o temporário após confirmar que a gravação terminou.
