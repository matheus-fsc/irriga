# irriga

**Simulador livre para o produtor planejar a própria irrigação, saber quanto ela custa e descobrir se vale a pena antes de comprar.**

[![Licença: GPL v3](https://img.shields.io/badge/licen%C3%A7a-GPLv3-blue.svg)](LICENSE)
![Versão alpha](https://img.shields.io/badge/vers%C3%A3o-0.1.0--alpha.1-orange.svg)
![Rust](https://img.shields.io/badge/Rust-interface%20e%20CLI-93450a.svg)

![Aba Canhão: mapa da lavoura com a água por rega, a rede de canos e a lista de compra](docs/imagens/canhao.png)

## A ideia

Um projeto de irrigação sob medida costuma depender de um técnico, e esse custo pesa para quem planta pouco. Muita gente acaba comprando bomba, cano e aspersor no palpite e só descobre depois que a pressão não chega ou que a gasolina não fecha a conta.

O irriga parte do que o produtor já tem: o terreno, a água, os equipamentos guardados e o dinheiro disponível. Com isso ele permite:

- **Desenhar o sistema em cima do terreno real**, com relevo, distância da água e formato da lavoura.
- **Aproveitar o que já existe**, descontando da compra os canos e canhões que o produtor já possui.
- **Comparar sistemas lado a lado**, somando compra, gasolina, trabalho e reposição por safra.
- **Adequar o projeto ao bolso**, irrigando só uma parte da área ou escolhendo uma opção com compra menor.
- **Simular se compensa**, comparando o custo por safra com a produção que seria perdida sem água.

O produtor decide. Um agente de IA pode fazer as contas e testar alternativas, e um técnico pode abrir o mesmo arquivo e corrigir o que for preciso.

## Do desenho no Google Earth até a simulação

```mermaid
flowchart LR
    A[Produtor desenha a lavoura no Google Earth ou outro app] --> B[Baixa o arquivo KML]
    B --> C[Importa o desenho no irriga]
    C --> D[Área, relevo, imagem de satélite e clima]
    D --> E[Interface: canhão, gotejo ou gravidade]
    E --> F[Custos, lista de compra e comparação]
    F --> G{Cabe no bolso e compensa?}
    G -- Não --> E
    G -- Sim --> H[Conferir no campo e cotar na região]
```

1. **Desenhe** a lavoura no Google Earth, ou em outro aplicativo que exporte KML, como um polígono. Marque também a fonte de água.
2. **Baixe o KML.** Se vier um `.kmz`, descompacte, porque o KML está dentro dele.
3. **Importe.** O irriga lê o desenho, calcula a área e busca o relevo e a imagem de satélite do lugar.
4. **Abra a interface** e monte o sistema em cima do mapa.
5. **Compare os custos** e ajuste até caber no orçamento.

> **Como está na alpha:** a importação do KML funciona por scripts em Python, e o botão de importar direto na interface ainda será feito. O passo a passo está em [Usar com outro terreno](#usar-com-outro-terreno).

## A interface

### Canhão

Mostra quanta água cai em cada ponto da lavoura e destaca em vermelho onde falta. Arraste os canhões e a bomba no mapa e o programa refaz pressão, alcance, horas de bomba, gasolina e lista de compra. Ele também avisa quando o motor não dá conta, como na imagem do início.

### Gotejo

Divide a lavoura em setores, traça as linhas de fita seguindo as fileiras do plantio e procura o traçado de cano mais barato.

![Aba Gotejo: sete setores de fita e a rede de cano](docs/imagens/gotejo.png)

### Gravidade, sem bomba

Quando existe uma captação mais alta que a lavoura, o programa dimensiona um reservatório escavado e calcula quanta área a água consegue atender. Neste exemplo a mangueira atende 44 % da lavoura no pico de consumo, com R$ 5.614 de compra e sem gasolina.

![Gotejo por gravidade com reservatório e o limite da área atendida](docs/imagens/gravidade.png)

### Comparar

Coloca os sistemas na mesma tabela. O produtor ajusta preço da gasolina, valor da hora de trabalho, valor da produção e número de safras.

![Aba Comparar: custo por safra de sete sistemas](docs/imagens/comparar.png)

*As telas mostram uma lavoura real usada como referência. Os dados dela não fazem parte do repositório: o exemplo que acompanha o programa é um sítio fictício. Imagens de satélite: © Esri, Maxar, Earthstar Geographics.*

## Um exemplo: vale a pena?

O primeiro caso de estudo é uma lavoura de milho para silagem de cerca de 1,45 ha, a mesma das telas acima. Resultado com clima pessimista, ciclo de 100 dias, gasolina a R$ 6,50/L, trabalho a R$ 15/h e compra diluída em 5 safras:

| Sistema | Compra | Gasolina por safra | Trabalho por safra | Custo por safra |
|---|---:|---:|---:|---:|
| Canhão desacelerado (70 %) | R$ 4.385 | R$ 1.576 | 40 h | R$ 3.053 |
| Gotejo em setores | R$ 5.744 | R$ 1.199 | 31 h | R$ 4.443 |
| Canhão só com cano de 50 mm | R$ 4.385 | R$ 3.149 | 40 h | R$ 4.626 |
| Canhão com o projeto atual | R$ 7.411 | R$ 2.895 | 40 h | R$ 4.977 |
| Aspersores pequenos, linha móvel | R$ 5.781 | R$ 3.140 | 49 h | R$ 5.035 |
| Canhão e aspersores nas bordas | R$ 9.982 | R$ 2.910 | 41 h | R$ 5.516 |
| Aspersores pequenos, malha fixa | R$ 17.626 | R$ 3.175 | 6 h | R$ 6.784 |

**O mais barato nem sempre serve.** O canhão desacelerado ganha no preço, mas a uniformidade cai para 31 % e um terço da área recebe pouca água. A interface mostra esse aviso logo abaixo da tabela.

Para saber se compensa, compare o custo com o que se perderia sem irrigar:

```text
produção protegida = área × valor da produção × fração perdida sem água
                   = 14.464 m² × R$ 1,35/m² × 50 %
                   ≈ R$ 9.763 por safra
```

Nesse cenário o gotejo, a R$ 4.443 por safra, compensaria. Se a perda sem irrigar fosse de 20 %, a produção protegida seria de cerca de R$ 3.905 e ele não se pagaria. O valor da produção e a perda são hipóteses para ilustrar a conta. Troque pelos números da sua lavoura. Hoje essa última conta é feita à parte: a tabela considera apenas a perda nas áreas deixadas sem irrigação.

## Agentes de IA e MCP

A interface e a linha de comando usam o mesmo núcleo de cálculo e o mesmo arquivo de projeto em JSON. Assim, a pessoa e o agente trabalham no mesmo projeto:

```mermaid
flowchart TB
    P[Produtor ou técnico] <--> G[Interface gráfica]
    P <-->|conversa| IA[Agente de IA]
    IA <-->|hoje| CLI[CLI com saída JSON]
    IA <-.->|planejado| MCP[Servidor MCP]
    G <--> N[Núcleo de cálculo e arquivo de projeto]
    CLI <--> N
    MCP <-.-> N
```

Um pedido típico seria:

> Tenho R$ 5 mil, uma bomba de 7 cv e 28 barras de cano de 50 mm. Trabalho sozinho. Qual sistema cabe no meu orçamento e quanto vou gastar por safra?

O agente simula as opções, compara os custos, grava uma alternativa e explica o resultado. Os números saem do núcleo de cálculo, e não do palpite do modelo de linguagem.

Para manter o produtor no controle:

- cada mudança gravada fica no histórico, com autor e data;
- posições travadas ficam protegidas contra mudanças por engano;
- projetos protegidos só podem ser alterados em uma cópia;
- cada canhão pode ter um motivo escrito, para ninguém desfazer uma escolha sem entender.

**Situação atual:** um agente que execute comandos no terminal já consegue usar a CLI com `--json`. O servidor MCP, que vai permitir conectar assistentes compatíveis sem usar o terminal, ainda não foi implementado.

## Baixar a versão alpha

A versão [v0.1.0-alpha.1](https://github.com/matheus-fsc/irriga/releases/tag/v0.1.0-alpha.1) traz a interface e a CLI para Linux x86_64, junto com um sítio de exemplo fictício.

```sh
tar xzf irriga-v0.1.0-alpha.1-linux-x86_64.tar.gz
cd irriga-v0.1.0-alpha.1-linux-x86_64
./irriga-gui
```

### Compilar do código

É preciso ter o [Rust](https://rustup.rs) instalado. A partir da raiz do repositório:

```sh
cd irriga-rs
cargo run --release -p irriga-gui
```

### Usar pela linha de comando

Também a partir de `irriga-rs/`:

```sh
cargo run --release -p irriga-cli -- comparar \
  --dados testes/dados \
  --projeto ../exemplos/sitio_exemplo.json \
  --gasolina 6.50 --hora 15 --safras 5
```

Acrescente `--json` para receber a resposta em formato para agentes. Os comandos estão descritos na [documentação da CLI](irriga-rs/irriga-cli/README.md).

## Usar com outro terreno

Esta parte ainda é técnica e foi testada somente no primeiro caso de estudo. Os scripts esperam estes nomes no KML:

| Desenho | Tipo | O nome precisa conter |
|---|---|---|
| Lavoura | Polígono | `irriga` |
| Córrego | Linha | `corrego` |
| Brejo | Polígono | `brejo` |
| Captação da época de chuva | Polígono | `chuva`, sem a palavra `brejo` |

Hoje os quatro desenhos são necessários.

1. Copie `config.exemplo.yaml` para `config.yaml`. Informe o caminho do KML em `arquivos.kml_original` e revise local, relevo, clima, solo, cultura, bomba, canos que já possui e preços.
2. Fora da zona UTM 23S, ajuste também `local.epsg_utm`.
3. Prepare o ambiente e rode as etapas a partir da raiz:

```sh
python -m venv .venv
.venv/bin/pip install geopandas rasterio matplotlib pillow pyyaml scipy
.venv/bin/python scripts/01_area.py
.venv/bin/python scripts/02_relevo.py
.venv/bin/python scripts/02b_satelite.py
.venv/bin/python scripts/03_demanda.py
```

4. A exportação para a interface ainda pede um projeto inicial. Use o de exemplo como ponto de partida:

```sh
mkdir -p dados/projetos
cp exemplos/sitio_exemplo.json dados/projetos/atual_13_posicoes.json
.venv/bin/python scripts/exportar_casos_teste.py
```

5. Abra a interface com os dados do seu terreno e crie um projeto novo para posicionar os equipamentos:

```sh
cd irriga-rs
cargo run --release -p irriga-gui -- --dados ../dados/local/dados \
  --projeto ../dados/projetos/atual_13_posicoes.json
```

### Os dados da propriedade ficam com o produtor

O arquivo `config.yaml` e as pastas `dados/` e `saidas/` são ignorados pelo git, com exceção das normais do INMET e da lista de referências. Assim, localização, desenho da lavoura e resultados não são publicados por engano. Quem usa um agente de IA na nuvem deve lembrar que os dados lidos por ele são enviados ao provedor.

## De onde vêm os números

- **Demanda de água:** método FAO-56 com as normais climatológicas do INMET de 1991 a 2020.
- **Relevo:** Copernicus DEM de 30 m, que serve para a tendência do terreno e pode errar alguns metros.
- **Perdas nos canos:** fórmula de Hazen-Williams. A versão de referência em Python foi conferida com o EPANET.
- **Equipamentos:** fichas de fabricantes, anúncios e catálogos livres do OpenCADIrrigation.
- **Preços:** consultas de dezembro de 2026. Faça a cotação na sua região.

Cada parâmetro do `config.exemplo.yaml` indica se foi informado pelo produtor, tirado de uma fonte, estimado ou assumido como hipótese.

## Limites desta versão

O irriga ajuda a planejar e a chegar mais preparado à compra, mas os resultados são estimativas. O consumo de gasolina é um exemplo: o modelo prevê cerca de 2 L/h e uma medição no campo deu 0,5 L/h, diferença que ainda precisa ser calibrada.

Antes de comprar, meça a vazão da água na seca, o desnível e a pressão da bomba. Verifique também a outorga ou o cadastro de uso da água e as regras de área de preservação. Obras maiores, instalação elétrica e barragens continuam pedindo um profissional habilitado.

## Próximos passos

- [ ] Importar o KML direto pela interface
- [ ] Servidor MCP para agentes de IA
- [ ] Informar o orçamento e receber as opções que cabem nele
- [ ] Mostrar na comparação se irrigar compensa frente a não irrigar
- [ ] Calibrar a bomba e o consumo com medições de campo
- [ ] Preparar os dados de qualquer terreno sem editar arquivos
- [ ] Versão para Windows

## Estrutura do repositório

| Pasta | Conteúdo |
|---|---|
| `irriga-rs/irriga-core` | Núcleo de cálculo |
| `irriga-rs/irriga-gui` | Interface gráfica |
| `irriga-rs/irriga-cli` | Linha de comando para pessoas e agentes |
| `scripts` | Importação dos dados e implementação de referência em Python |
| `catalogos` | Catálogos livres de aspersores e fitas |
| `exemplos` | Projeto do sítio fictício de exemplo |
| `dados` | Normais climatológicas e referências; o restante fica só no computador de quem usa |

## Licença

Software livre sob a [GPL-3.0-or-later](LICENSE). As fontes e licenças de terceiros estão em [`dados/referencias/LEIA-ME.md`](dados/referencias/LEIA-ME.md) e [`catalogos/LEIAME.md`](catalogos/LEIAME.md).
