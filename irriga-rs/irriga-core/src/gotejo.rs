//! Gotejamento / mangueira perfurada em BAIXA PRESSÃO, com setores e bomba desacelerada.
//!
//! DONO: Codex G. Contrato (assinaturas e tipos públicos) definido por Claude; testes em tests/gotejo.rs.
//! Ideia (do produtor): trabalhar com pressão baixa e em setores, com o motor desacelerado – a potência cai
//! com o cubo da rotação. Cada setor tem a vazão que a bomba dá numa rotação baixa; vira-se 1–2 registros
//! por dia. Tudo que não tiver fonte é [ESTIMATIVA] e vem do config.yaml (catalogo_gotejo, custos,
//! precos_baixa_pressao).
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::geo::{Poligono, Pt};
use crate::hidraulica::{
    consumo_l_h, hazen_williams_j, perdas_succao, ponto_operacao_curva, potencia_eixo_kw,
    rotacao_para,
};
use crate::materiais::{Item, Materiais};
use crate::Dados;

/// Emissor linear: fita gotejadora ou mangueira microperfurada. q = q_nom·(P/P_nom)^x por metro.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EmissorLinear {
    pub nome: String,
    /// vazão por metro de linha na pressão nominal (L/h/m)
    pub vazao_l_h_m: f64,
    pub pressao_nominal_mca: f64,
    pub expoente_x: f64,
    pub pressao_min_mca: f64,
    pub pressao_max_mca: f64,
    pub d_int_mm: f64,
    pub preco_por_m: f64,
    /// quantas safras dura (fita fina ≈ 1–3)
    pub vida_safras: f64,
    /// eficiência de aplicação (fração)
    pub eficiencia: f64,
    #[serde(default)]
    pub fonte: String,
}

impl EmissorLinear {
    /// Vazão por metro (L/h/m) na pressão P: q_nom·(P/P_nom)^x (P ≤ 0 → 0).
    pub fn vazao_na_pressao(&self, p_mca: f64) -> f64 {
        if p_mca <= 0.0 {
            return 0.0;
        }
        self.vazao_l_h_m * (p_mca / self.pressao_nominal_mca).powf(self.expoente_x)
    }
}

/// Opções do projeto de gotejo (a GUI/CLI preenche; padrões em `OpcoesGotejo::padrao`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpcoesGotejo {
    pub emissor: EmissorLinear,
    /// distância entre linhas de fita (m). Milho 0,8 m entre fileiras → 1,6 m = 1 fita a cada 2 fileiras
    pub espacamento_linhas_m: f64,
    /// direção das linhas (graus, 0 = leste, anti-horário). Padrão: a que dá MENOS linhas (≈ maior eixo)
    pub azimute_graus: Option<f64>,
    /// diâmetro interno do cano principal (mm) – 47 = 50 mm que já existe
    pub d_principal_mm: f64,
    /// rotação relativa máxima que o produtor aceita (1,0 = acelerador no máximo)
    pub rotacao_max: f64,
    /// horas de bomba por dia, no máximo (tanque/autonomia, rotina da família)
    pub horas_max_dia: f64,
    pub ciclo_dias: u32,
    /// "otimista" | "pessimista"
    pub cenario: String,
    /// turno de rega de cada setor (dias) [ESTIMATIVA]: solo argiloso segura água → cada setor é regado
    /// a cada ~3 dias por mais tempo, em vez de todo dia por pouco tempo (menos viradas de registro)
    #[serde(default = "turno_padrao")]
    pub turno_dias: f64,
    /// áreas da lavoura que não recebem fita (mesmo significado de `Projeto::fora`)
    #[serde(default)]
    pub fora: Vec<Poligono>,
    /// posição da CABECEIRA (cano que atravessa a lavoura e alimenta a fita para os dois lados), em fração
    /// do comprimento de CADA linha (0,5 = no meio de cada linha: o cano acompanha o formato da lavoura). `Some(-1)` = sem cabeceira
    /// (cada linha alimentada pela ponta). `None` = o programa escolhe a mais barata (com o azimute).
    #[serde(default)]
    pub cabeceira: Option<f64>,
    /// com `cabeceira` dada: true = cabeceira RETA (perpendicular às linhas, na fração do comprimento da
    /// lavoura); false = passa pelo ponto `cabeceira` de cada linha (acompanha a lavoura, mas dobra mais)
    #[serde(default)]
    pub cabeceira_reta: bool,
    /// procurar a posição da bomba ao longo da margem do córrego/brejo (a do projeto é o ponto de partida)
    #[serde(default)]
    pub otimizar_bomba: bool,
}

fn turno_padrao() -> f64 {
    3.0
}

impl OpcoesGotejo {
    /// Padrões: 1º emissor do catálogo, 1,6 m, azimute automático, 47 mm, rotação ≤ 0,75, 8 h/dia,
    /// ciclo e cenário de `cfg.custos` (100 d, "pessimista" se ausente).
    pub fn padrao(d: &Dados) -> Self {
        let custos = d.cfg.custos.clone().unwrap_or_default();
        OpcoesGotejo {
            emissor: d
                .cfg
                .catalogo_gotejo
                .first()
                .cloned()
                .expect("config sem catalogo_gotejo"),
            espacamento_linhas_m: 1.6,
            azimute_graus: None,
            d_principal_mm: d.cfg.d_int("50"),
            rotacao_max: 0.75,
            horas_max_dia: 8.0,
            ciclo_dias: custos.ciclo_dias_silagem,
            cenario: custos.cenario,
            turno_dias: turno_padrao(),
            fora: Vec::new(),
            cabeceira: None,
            cabeceira_reta: false,
            otimizar_bomba: true,
        }
    }
}

/// Um trecho de linha (fita) dentro da lavoura.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LinhaGotejo {
    pub a: Pt,
    pub b: Pt,
    pub comprimento_m: f64,
}

/// Linhas paralelas com `espacamento` (m) na direção `azimute_graus`, recortadas pelo polígono.
/// Linhas nos offsets k·esp + esp/2 (a 1ª linha fica a meio espaçamento da borda). Polígono côncavo:
/// uma reta pode gerar vários trechos (pares de interseções ordenadas). Trechos < 1 m são descartados.
/// Ordem: por offset crescente, e dentro do mesmo offset ao longo da direção.
pub fn tracar_linhas(
    lavoura: &Poligono,
    espacamento_m: f64,
    azimute_graus: f64,
) -> Vec<LinhaGotejo> {
    if lavoura.0.len() < 3
        || !espacamento_m.is_finite()
        || espacamento_m <= 0.0
        || !azimute_graus.is_finite()
        || !lavoura.0.iter().flatten().all(|c| c.is_finite())
    {
        return Vec::new();
    }

    // Projeta em coordenadas locais para preservar a precisão com coordenadas UTM.
    let [x0, y0] = lavoura.0[0];
    let (sen, cos) = azimute_graus.to_radians().sin_cos();
    let vertices: Vec<_> = lavoura
        .0
        .iter()
        .map(|&[x, y]| {
            let (dx, dy) = (x - x0, y - y0);
            [dx * cos + dy * sen, dy * cos - dx * sen]
        })
        .collect();
    let (min, max) = vertices.iter().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(min, max), &[_u, v]| (min.min(v), max.max(v)),
    );
    let para_utm = |u: f64, v: f64| [x0 + u * cos - v * sen, y0 + u * sen + v * cos];
    let arestas = vertices.iter().zip(vertices.iter().cycle().skip(1));
    let mut linhas = Vec::new();
    let mut cruzamentos = Vec::new();

    for k in 0_usize.. {
        let offset = min + (k as f64 + 0.5) * espacamento_m;
        if offset >= max {
            break;
        }
        cruzamentos.clear();
        for (&[u1, v1], &[u2, v2]) in arestas.clone() {
            // Aresta semiaberta: um vértice de passagem conta uma vez.
            if (v1 > offset) != (v2 > offset) {
                let t = (offset - v1) / (v2 - v1);
                cruzamentos.push(u1 + t * (u2 - u1));
            }
        }
        cruzamentos.sort_by(f64::total_cmp);
        for &[a, b] in cruzamentos.as_chunks::<2>().0 {
            let comprimento_m = b - a;
            if comprimento_m >= 1.0 {
                linhas.push(LinhaGotejo {
                    a: para_utm(a, offset),
                    b: para_utm(b, offset),
                    comprimento_m,
                });
            }
        }
    }
    linhas
}

/// Azimute (0..180, passo 5°) que minimiza o NÚMERO de trechos e, no empate, o comprimento total.
pub fn melhor_azimute(lavoura: &Poligono, espacamento_m: f64) -> f64 {
    (0..180)
        .step_by(5)
        .map(|graus| {
            let linhas = tracar_linhas(lavoura, espacamento_m, f64::from(graus));
            let comprimento: f64 = linhas.iter().map(|l| l.comprimento_m).sum();
            (graus, linhas.len(), comprimento)
        })
        .min_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)))
        .map_or(0.0, |(graus, _, _)| f64::from(graus))
}

/// Fator de Christiansen F para N saídas igualmente espaçadas, 1ª saída a um espaçamento do início:
/// F = 1/(m+1) + 1/(2N) + √(m−1)/(6N²), m = 1,852. N ≥ 1.
pub fn fator_christiansen(n_saidas: usize) -> f64 {
    // Christiansen (1942): redução de perda em tubulação com múltiplas saídas.
    let n = n_saidas.max(1) as f64;
    let m = 1.852_f64;
    1.0 / (m + 1.0) + 1.0 / (2.0 * n) + (m - 1.0).sqrt() / (6.0 * n * n)
}

/// Perda de carga (mca) numa linha lateral de comprimento L com vazão distribuída q (L/h/m), entrada numa
/// ponta: Hazen-Williams com a vazão de entrada (q·L) × F(N), N = L/0,2 (saídas a cada 20 cm, mín. 1).
/// C = 140 (PE/PVC liso).
pub fn perda_lateral_mca(comprimento_m: f64, d_int_mm: f64, vazao_l_h_m: f64) -> f64 {
    let n_saidas = (comprimento_m / 0.2).round() as usize;
    let vazao_entrada_m3h = vazao_l_h_m * comprimento_m / 1000.0;
    hazen_williams_j(vazao_entrada_m3h, d_int_mm, 140.0)
        * comprimento_m
        * fator_christiansen(n_saidas)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Setor {
    /// índices em `ResultadoGotejo::linhas`
    pub linhas: Vec<usize>,
    pub comprimento_m: f64,
    pub vazao_m3h: f64,
    /// ponto de entrada do setor (média dos inícios das linhas) – onde fica o registro
    pub entrada: Pt,
    pub area_m2: f64,
}

/// Agrupa linhas CONSECUTIVAS (na ordem de `tracar_linhas`) em setores com vazão ≤ `vazao_max_m3h`, gulosamente;
/// equilibra depois: n = nº de setores do guloso, e redistribui para que os setores tenham comprimentos o mais
/// iguais possível (sem quebrar a ordem). Uma linha sozinha acima do máximo vira um setor só dela.
/// area_m2 = comprimento × espaçamento.
pub fn setorizar(
    linhas: &[LinhaGotejo],
    vazao_por_m_m3h: f64,
    vazao_max_m3h: f64,
    espacamento_m: f64,
) -> Vec<Setor> {
    let n = linhas.len();
    if n == 0 {
        return Vec::new();
    }

    let mut acumulado = vec![0.0; n + 1];
    for (i, linha) in linhas.iter().enumerate() {
        acumulado[i + 1] = acumulado[i] + linha.comprimento_m;
    }
    let comprimento = |inicio, fim| acumulado[fim] - acumulado[inicio];
    let cabe = |inicio, fim| {
        fim == inicio + 1 || comprimento(inicio, fim) * vazao_por_m_m3h <= vazao_max_m3h
    };

    let mut faixas = Vec::new();
    let mut inicio = 0;
    for fim in 1..=n {
        if !cabe(inicio, fim) {
            faixas.push(inicio..fim - 1);
            inicio = fim - 1;
        }
    }
    faixas.push(inicio..n);

    if (2..n).contains(&faixas.len()) {
        faixas = equilibrar_setores(n, faixas.len(), comprimento, cabe);
    }

    faixas
        .into_iter()
        .map(|faixa| {
            let comprimento_m = comprimento(faixa.start, faixa.end);
            let [x, y] = linhas[faixa.clone()]
                .iter()
                .fold([0.0, 0.0], |[x, y], linha| [x + linha.a[0], y + linha.a[1]]);
            let n_linhas = faixa.len() as f64;
            Setor {
                comprimento_m,
                vazao_m3h: comprimento_m * vazao_por_m_m3h,
                entrada: [x / n_linhas, y / n_linhas],
                area_m2: comprimento_m * espacamento_m,
                linhas: faixa.collect(),
            }
        })
        .collect()
}

fn equilibrar_setores(
    n_linhas: usize,
    n_setores: usize,
    comprimento: impl Fn(usize, usize) -> f64,
    cabe: impl Fn(usize, usize) -> bool,
) -> Vec<Range<usize>> {
    // Com a contagem gulosa fixa, minimiza a soma dos desvios quadráticos da média.
    let alvo = comprimento(0, n_linhas) / n_setores as f64;
    let mut custos = vec![f64::INFINITY; n_linhas + 1];
    custos[0] = 0.0;
    let mut cortes = Vec::with_capacity(n_setores);
    for k in 1..=n_setores {
        let mut novos_custos = vec![f64::INFINITY; n_linhas + 1];
        let mut ultimos_cortes = vec![0; n_linhas + 1];
        for fim in k..=n_linhas - (n_setores - k) {
            for inicio in (k - 1..fim).rev() {
                if !cabe(inicio, fim) {
                    break;
                }
                let custo = custos[inicio] + (comprimento(inicio, fim) - alvo).powi(2);
                if custo < novos_custos[fim] {
                    novos_custos[fim] = custo;
                    ultimos_cortes[fim] = inicio;
                }
            }
        }
        custos = novos_custos;
        cortes.push(ultimos_cortes);
    }

    let mut faixas = Vec::with_capacity(n_setores);
    let mut fim = n_linhas;
    for cortes in cortes.iter().rev() {
        let inicio = cortes[fim];
        faixas.push(inicio..fim);
        fim = inicio;
    }
    faixas.reverse();
    faixas
}

#[derive(Debug, Clone, Serialize)]
pub struct HidSetor {
    /// pressão na entrada das linhas (mca)
    pub p_entrada_mca: f64,
    /// altura que a bomba precisa dar (mca): sucção + desnível + perdas no principal ×1,10 + filtro + p_entrada
    pub h_bomba_mca: f64,
    pub vazao_m3h: f64,
    /// rotação relativa necessária (hidraulica::rotacao_para); > rotacao_max → setor grande demais
    pub rotacao: f64,
    pub potencia_eixo_kw: f64,
    pub combustivel_l_h: f64,
    /// uniformidade de emissão estimada: (q(P_entrada − perda_lateral_da_maior_linha)/q(P_entrada)) × 0,95
    pub uniformidade: f64,
    /// horas de rega por safra neste setor
    pub horas_safra: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoGotejo {
    pub azimute_graus: f64,
    pub linhas: Vec<LinhaGotejo>,
    pub setores: Vec<Setor>,
    pub hid: Vec<HidSetor>,
    pub comprimento_total_m: f64,
    /// lâmina BRUTA da safra (mm) = necessidade líquida / eficiência do emissor
    pub lamina_bruta_safra_mm: f64,
    /// horas de bomba por dia no pico (soma dos setores para repor o pico líquido / eficiência)
    pub horas_dia_pico: f64,
    pub combustivel_l_safra: f64,
    /// registros a virar por dia no pico (≈ nº de setores regados por dia)
    pub trocas_dia_pico: f64,
    pub trocas_safra: f64,
    pub materiais: Materiais,
    /// compra da fita a cada `vida_safras` (R$/safra)
    pub reposicao_por_safra: f64,
    pub avisos: Vec<String>,
    /// cabeceira escolhida: o cano passa por estes pontos (None = linhas alimentadas pela ponta)
    pub cabeceira: Option<Vec<Pt>>,
    /// fração onde fica a cabeceira (−1 = sem cabeceira)
    pub cabeceira_frac: f64,
    /// cabeceira reta (true) ou acompanhando cada linha (false)
    pub cabeceira_reta: bool,
    /// linhas de fita no campo (fileiras com fita, antes de cortar na cabeceira); `linhas` são os trechos
    pub n_linhas_fita: usize,
    /// posição da bomba usada (pode ter sido otimizada)
    pub bomba: Pt,
    /// tês e dobras na rede de cano (ramificações)
    pub tes: u32,
    pub dobras: u32,
    /// trechos da rede de cano 50 (bomba → cabeceira/entradas), menor árvore
    pub canos: Vec<[Pt; 2]>,
    /// custo usado na escolha: compra + safras × (reposição + gasolina)
    pub pontuacao: f64,
}

/// Projeto completo de gotejo para a lavoura, com a bomba em `bomba` (margem do córrego):
/// 1. linhas (azimute de `op` ou `melhor_azimute`), subdivididas se a perda lateral exigir;
/// 2. vazão máxima por setor = maior Q que a bomba dá com
///    rotação ≤ op.rotacao_max vencendo o pior setor (iterar: começar com Q da curva em rotacao_max na altura
///    estimada e reduzir 5 % até todos os setores ficarem com rotação ≤ rotacao_max; mínimo 1 linha/setor);
/// 3. hidráulica por setor: principal = distância bomba→entrada × folga_desenho em `d_principal_mm`;
///    desnível = dem.cota(entrada) − (dem.cota(bomba) − 0,5); p_entrada = P_nominal + 0,5·perda_lateral da maior
///    linha (média ≈ nominal); filtro = custos.filtro_perda_mca; potência com rendimento base; consumo
///    `hidraulica::consumo_l_h`;
/// 4. tempo: volume bruto do setor na safra = área·lâmina_bruta/1000 → horas = volume / vazão;
///    horas_dia_pico = Σ (área·pico_liquido/eficiência/1000)/vazão; aviso se > horas_max_dia;
/// 5. materiais (mesmo formato de `materiais::Materiais`, preços de cfg.precos_baixa_pressao/precos):
///    fita em rolos de 2000 m (sobra de rolo conta); conector por linha; filtro de disco; tê+registro por setor;
///    cano principal 50 mm além dos `movel.cano_50_existente_m` (barras de 6 m, árvore bomba→entradas como na
///    rede dos canhões: soma das distâncias da MST × folga); válvula de pé; manômetro.
///
/// Erros incluem catálogo vazio, polígono sem linhas e bomba incapaz mesmo com 1 linha por setor.
/// Escolhe o traçado mais barato: azimute (passo 5°, se `op.azimute_graus` for None) × posição da cabeceira
/// (se `op.cabeceira` for None: sem cabeceira ou 25–75 % do comprimento). Critério: compra + safras do horizonte
/// × (reposição da fita + gasolina). Depois detalha com `projetar_fixo`.
pub fn projetar(d: &Dados, bomba: Pt, op: &OpcoesGotejo) -> Result<ResultadoGotejo, String> {
    let azimutes: Vec<f64> = match op.azimute_graus {
        Some(a) => vec![a],
        None => (0..180).step_by(5).map(f64::from).collect(),
    };
    let cabeceiras: Vec<(f64, bool)> = match op.cabeceira {
        Some(f) => vec![(f, op.cabeceira_reta)],
        None => {
            let mut v = vec![(-1.0, false)];
            for f in [0.25, 0.35, 0.45, 0.5, 0.55, 0.65, 0.75] {
                v.push((f, false));
                v.push((f, true));
            }
            v
        }
    };
    let mut primeiro_erro = None;
    let mut melhor_em = |bomba: Pt, azs: &[f64], melhor: &mut Option<ResultadoGotejo>| {
        for &az in azs {
            for &(f, reta) in &cabeceiras {
                let mut o = op.clone();
                o.azimute_graus = Some(az);
                o.cabeceira = Some(f);
                o.cabeceira_reta = reta;
                match projetar_fixo(d, bomba, &o) {
                    Ok(r) => {
                        if melhor
                            .as_ref()
                            .is_none_or(|m| r.pontuacao < m.pontuacao - 1e-9)
                        {
                            *melhor = Some(r);
                        }
                    }
                    Err(e) => {
                        primeiro_erro.get_or_insert(e);
                    }
                }
            }
        }
    };
    // 1) direção e cabeceira com a bomba do projeto
    let mut melhor = None;
    melhor_em(bomba, &azimutes, &mut melhor);
    // 2) bomba ao longo da margem (a cada ~12 m, até 80 m da lavoura) com a direção escolhida
    if op.otimizar_bomba {
        if let Some(az) = melhor.as_ref().map(|m: &ResultadoGotejo| m.azimute_graus) {
            for p in candidatos_bomba(d, 12.0, 80.0) {
                melhor_em(p, &[az], &mut melhor);
            }
        }
    }
    melhor
        .ok_or_else(|| primeiro_erro.unwrap_or_else(|| "nenhum traçado de gotejo possível".into()))
}

/// Pontos da margem do CÓRREGO (o brejo seca em junho, então não serve) a cada `passo` m, a no máximo `distancia_max` m da lavoura.
pub fn candidatos_bomba(d: &Dados, passo: f64, distancia_max: f64) -> Vec<Pt> {
    let borda = d.geo.lavoura.borda();
    let mut saida: Vec<Pt> = Vec::new();
    for linha in [&d.geo.corrego.0] {
        for w in linha.windows(2) {
            let l = distancia(w[0], w[1]);
            let n = (l / passo).ceil().max(1.0) as usize;
            for k in 0..n {
                let t = k as f64 / n as f64;
                let p = [
                    w[0][0] + t * (w[1][0] - w[0][0]),
                    w[0][1] + t * (w[1][1] - w[0][1]),
                ];
                let perto = distancia(p, borda.mais_proximo(p)) <= distancia_max;
                if perto && !saida.iter().any(|q| distancia(*q, p) < passo * 0.5) {
                    saida.push(p);
                }
            }
        }
    }
    saida
}

/// Projeto com azimute e cabeceira dados (None → automático só para o azimute por nº de linhas).
pub fn projetar_fixo(d: &Dados, bomba: Pt, op: &OpcoesGotejo) -> Result<ResultadoGotejo, String> {
    let cfg = &d.cfg;
    if cfg.catalogo_gotejo.is_empty() {
        return Err("Catálogo de gotejo vazio".into());
    }
    let e = &op.emissor;
    if [
        e.vazao_l_h_m,
        e.pressao_nominal_mca,
        e.d_int_mm,
        e.vida_safras,
        e.eficiencia,
        op.d_principal_mm,
    ]
    .iter()
    .any(|&v| !v.is_finite() || v <= 0.0)
        || !e.expoente_x.is_finite()
        || !(0.0..=1.0).contains(&op.rotacao_max)
        || op.rotacao_max == 0.0
    {
        return Err("Parâmetros hidráulicos ou de vida útil inválidos para o gotejo".into());
    }
    if !e.pressao_min_mca.is_finite()
        || !e.pressao_max_mca.is_finite()
        || !(e.pressao_min_mca..=e.pressao_max_mca).contains(&e.pressao_nominal_mca)
    {
        return Err("Faixa de pressão inválida para o emissor de gotejo".into());
    }

    let azimute_graus = op
        .azimute_graus
        .unwrap_or_else(|| melhor_azimute(&d.geo.lavoura, op.espacamento_linhas_m));
    let linhas = remover_areas_fora(
        tracar_linhas(&d.geo.lavoura, op.espacamento_linhas_m, azimute_graus),
        &op.fora,
    );
    if linhas.is_empty() {
        return Err("Polígono sem linhas de gotejo com o espaçamento e azimute escolhidos".into());
    }
    let n_linhas_fita = linhas.len();
    let frac = op.cabeceira.unwrap_or(-1.0);
    let (linhas, cabeceira) = if frac >= 0.0 && op.cabeceira_reta {
        let (l, c) = dividir_na_cabeceira_reta(linhas, &d.geo.lavoura, azimute_graus, frac);
        (l, Some(c))
    } else if frac >= 0.0 {
        let (l, c) = dividir_na_cabeceira(linhas, frac);
        (l, Some(c))
    } else {
        (linhas, None)
    };
    // ponto da cabeceira mais perto da bomba: o principal vai bomba → P0 → ao longo da cabeceira
    let p0 = cabeceira.as_ref().and_then(|c| {
        c.windows(2)
            .map(|w| ponto_mais_proximo(bomba, w[0], w[1]))
            .chain(c.first().copied())
            .min_by(|a, b| distancia(bomba, *a).total_cmp(&distancia(bomba, *b)))
    });
    let linhas = limitar_laterais(linhas, e)?;
    let comprimento_total_m = linhas.iter().map(|l| l.comprimento_m).sum();

    let custos = cfg.custos.clone().unwrap_or_default();
    let vazao_por_m_m3h = e.vazao_l_h_m / 1000.0;
    let cota_bomba = d.dem.cota(bomba[0], bomba[1]) - 0.5;
    let altura_estatica = |[x, y]: Pt, p_entrada_mca: f64| {
        cfg.relevo.altura_succao_m
            + (d.dem.cota(x, y) - cota_bomba)
            + custos.filtro_perda_mca
            + p_entrada_mca
    };
    let perdas: Vec<_> = linhas
        .iter()
        .map(|l| perda_lateral_mca(l.comprimento_m, e.d_int_mm, e.vazao_l_h_m))
        .collect();

    // Começa pela altura estática estimada mais exigente entre as entradas de fita.
    let altura_estimada = linhas
        .iter()
        .zip(&perdas)
        .map(|(l, perda)| altura_estatica(l.a, e.pressao_nominal_mca + 0.5 * perda))
        .fold(0.0, f64::max);
    let (mut vazao_max_m3h, _) = ponto_operacao_curva(cfg, op.rotacao_max, |_| altura_estimada);

    let lamina_bruta_safra_mm =
        d.demanda.necessidade_liquida_mm(&op.cenario, op.ciclo_dias) / e.eficiencia;
    let pico_bruto_mm_dia =
        d.demanda.pico_liquido_mm_dia(&op.cenario, op.ciclo_dias) / e.eficiencia;
    let rendimento = cfg
        .bomba
        .rendimento
        .base
        .unwrap_or_else(|| cfg.bomba.rendimento.media());
    let calcular_hid = |s: &Setor| {
        let perda_lateral = s.linhas.iter().map(|&i| perdas[i]).fold(0.0, f64::max);
        let p_entrada_mca = e.pressao_nominal_mca + 0.5 * perda_lateral;
        let vazao_m3h = s.vazao_m3h;
        let caminho = p0.map_or(distancia(bomba, s.entrada), |p| {
            distancia(bomba, p) + distancia(p, s.entrada)
        });
        let l_principal = caminho * cfg.tubos.folga_desenho;
        let perdas_principal =
            hazen_williams_j(vazao_m3h, op.d_principal_mm, cfg.tubos.c_hazen) * l_principal * 1.10;
        let h_bomba_mca = (altura_estatica(s.entrada, p_entrada_mca)
            + perdas_succao(cfg, vazao_m3h)
            + perdas_principal)
            .max(0.0);
        let potencia_eixo_kw = potencia_eixo_kw(vazao_m3h, h_bomba_mca, rendimento);

        // Keller & Karmeli (1974): estimativa de uniformidade de emissão pela razão
        // de vazões. O fator 0,95 representa a variação de fabricação neste modelo.
        let uniformidade = 0.95 * e.vazao_na_pressao(p_entrada_mca - perda_lateral)
            / e.vazao_na_pressao(p_entrada_mca);
        HidSetor {
            p_entrada_mca,
            h_bomba_mca,
            vazao_m3h,
            rotacao: rotacao_para(cfg, vazao_m3h, h_bomba_mca),
            potencia_eixo_kw,
            combustivel_l_h: consumo_l_h(cfg, potencia_eixo_kw),
            uniformidade,
            horas_safra: s.area_m2 * lamina_bruta_safra_mm / 1000.0 / vazao_m3h,
        }
    };

    let (setores, hid) = loop {
        let setores = setorizar(
            &linhas,
            vazao_por_m_m3h,
            vazao_max_m3h,
            op.espacamento_linhas_m,
        );
        let hid: Vec<_> = setores.iter().map(calcular_hid).collect();
        if hid.iter().all(|h| h.rotacao <= op.rotacao_max) {
            break (setores, hid);
        }
        if setores.len() == linhas.len() {
            return Err(format!(
                "Bomba incapaz de operar com rotação de até {:.0}% mesmo com uma linha por setor",
                100.0 * op.rotacao_max
            ));
        }
        vazao_max_m3h *= 0.95;
    };

    let horas_dia_pico = setores
        .iter()
        .map(|s| s.area_m2 * pico_bruto_mm_dia / 1000.0 / s.vazao_m3h)
        .sum();
    let combustivel_l_safra = hid.iter().map(|h| h.combustivel_l_h * h.horas_safra).sum();
    // Cada setor é regado a cada `turno_dias`, repondo pico × turno; cada rega de setor = 1 virada de registro.
    let turno = op.turno_dias.max(1.0);
    let lamina_por_rega_mm = pico_bruto_mm_dia * turno;
    let (trocas_dia_pico, trocas_safra) = if lamina_por_rega_mm > 0.0 {
        let n = setores.len() as f64;
        (
            n / turno,
            n * (lamina_bruta_safra_mm / lamina_por_rega_mm).ceil(),
        )
    } else {
        (0.0, 0.0)
    };

    let mut avisos = Vec::new();
    if horas_dia_pico > op.horas_max_dia {
        avisos.push(format!(
            "No pico são necessárias {horas_dia_pico:.2} h/dia de bomba, acima do limite de {:.2} h/dia",
            op.horas_max_dia
        ));
    }
    let canos;
    let (mut materiais, reposicao_por_safra) = materiais_gotejo(
        cfg,
        e,
        bomba,
        &setores,
        &linhas,
        comprimento_total_m,
        &mut avisos,
    );
    {
        // cano 50 de verdade: com cabeceira = bomba → cabeceira + a cabeceira inteira; sem cabeceira = árvore até
        // os setores + o cano que corre pelas pontas das linhas de cada setor (passando de entrada em entrada).
        // Rede de cano 50: a menor árvore que liga a bomba a TODAS as entradas de fita (cabeceira, pontas das
        // linhas e entradas de trechos cortados) – funciona com lavoura irregular.
        let mut pontos = vec![bomba];
        for l in &linhas {
            if !pontos.iter().any(|q| distancia(*q, l.a) < 1e-6) {
                pontos.push(l.a);
            }
        }
        canos = arvore_minima(&pontos);
        let folga = cfg.tubos.folga_desenho;
        let comp = |e: &[Pt; 2]| distancia(e[0], e[1]) * folga;
        // principal = trechos que saem da bomba; o resto é a cabeceira/distribuição (cano ou mangueira central)
        let principal: f64 = canos
            .iter()
            .filter(|e| e[0] == bomba || e[1] == bomba)
            .map(comp)
            .sum();
        let distribuicao: f64 = canos.iter().map(comp).sum::<f64>() - principal;
        materiais.cano_50_m = principal + distribuicao;
        materiais
            .itens
            .retain(|i| !i.item.starts_with("Cano 50 mm"));
        // o cano 50 que já existe vai primeiro no principal, depois na cabeceira
        let mut existente = cfg.movel.cano_50_existente_m;
        let falta_principal = (principal - existente).max(0.0);
        existente = (existente - principal).max(0.0);
        let falta_cab = (distribuicao - existente).max(0.0);
        let barra = cfg.movel.preco_cano_50_rosca_barra;
        let barras_principal = (falta_principal / 6.0).ceil() as u32;
        if barras_principal > 0 {
            materiais.itens.push(Item {
                item: "Cano 50 mm rosca (barra de 6 m) · principal bomba > cabeceira".into(),
                quantidade: barras_principal,
                preco_unit: barra,
                obs: format!("{principal:.0} m; descontado o cano 50 que já existe"),
            });
        }
        if falta_cab > 0.0 {
            // material mais barato para a cabeceira entre PVC rosca, mangueira chata 2" e PEAD 50 (rolos de 50 m)
            let bp = &cfg.precos_baixa_pressao;
            let mut opcoes: Vec<(String, u32, f64)> = vec![(
                "Cano 50 mm rosca (barra de 6 m)".into(),
                (falta_cab / 6.0).ceil() as u32,
                barra,
            )];
            let rolos = (falta_cab / 50.0).ceil() as u32;
            if let Some(&p) = bp.get("mangueira_chata_2pol_50m") {
                opcoes.push((
                    "Mangueira chata (lay-flat) 2\" (rolo de 50 m)".into(),
                    rolos,
                    p,
                ));
            }
            if let Some(&p) = bp.get("tubo_pead_50mm_50m") {
                opcoes.push(("Tubo PEAD 50 mm (rolo de 50 m)".into(), rolos, p));
            }
            let total = |o: &(String, u32, f64)| f64::from(o.1) * o.2;
            opcoes.sort_by(|a, b| total(a).total_cmp(&total(b)));
            let outras: Vec<String> = opcoes[1..]
                .iter()
                .map(|o| format!("{} R$ {:.0}", o.0, total(o)))
                .collect();
            let (nome, qtd, preco) = opcoes.swap_remove(0);
            materiais.itens.push(Item {
                item: format!("{nome} · cabeceira (cano/mangueira central)"),
                quantidade: qtd,
                preco_unit: preco,
                obs: format!(
                    "{distribuicao:.0} m de cabeceira, {falta_cab:.0} m além do cano existente; a mais barata. Alternativas: {}",
                    outras.join(" · ")
                ),
            });
        }
    }
    // ramificações: tê onde a rede se divide, joelho onde dobra (> 20°)
    let (tes, dobras) = conexoes_rede(&canos);
    if tes > 0 {
        materiais.itens.push(Item {
            item: "Tê 50 mm (ramificação da rede)".into(),
            quantidade: tes,
            preco_unit: cfg.precos.te_50,
            obs: "Onde o cano se divide".into(),
        });
    }
    if dobras > 0 {
        materiais.itens.push(Item {
            item: "Joelho/curva 50 mm (dobra da rede)".into(),
            quantidade: dobras,
            preco_unit: cfg
                .precos_baixa_pressao
                .get("joelho_50")
                .copied()
                .unwrap_or(0.0),
            obs: "[ESTIMATIVA] onde o cano muda de direção".into(),
        });
    }
    let premissas = cfg.custos.clone().unwrap_or_default();
    let pontuacao = materiais.total_sem_opcionais()
        + f64::from(premissas.safras_horizonte)
            * (reposicao_por_safra + combustivel_l_safra * premissas.preco_gasolina_l);

    Ok(ResultadoGotejo {
        azimute_graus,
        linhas,
        setores,
        hid,
        comprimento_total_m,
        lamina_bruta_safra_mm,
        horas_dia_pico,
        combustivel_l_safra,
        trocas_dia_pico,
        trocas_safra,
        materiais,
        reposicao_por_safra,
        avisos,
        cabeceira,
        cabeceira_frac: frac,
        n_linhas_fita,
        cabeceira_reta: op.cabeceira_reta && frac >= 0.0,
        bomba,
        tes,
        dobras,
        canos,
        pontuacao,
    })
}

/// Menor árvore (Prim) ligando os pontos; devolve as arestas.
pub fn arvore_minima(pontos: &[Pt]) -> Vec<[Pt; 2]> {
    let n = pontos.len();
    if n < 2 {
        return Vec::new();
    }
    let mut dentro = vec![false; n];
    let mut melhor = vec![(f64::INFINITY, 0usize); n];
    dentro[0] = true;
    for i in 1..n {
        melhor[i] = (distancia(pontos[0], pontos[i]), 0);
    }
    let mut arestas = Vec::with_capacity(n - 1);
    for _ in 1..n {
        let Some(k) = (0..n)
            .filter(|&i| !dentro[i])
            .min_by(|&a, &b| melhor[a].0.total_cmp(&melhor[b].0))
        else {
            break;
        };
        dentro[k] = true;
        arestas.push([pontos[melhor[k].1], pontos[k]]);
        for i in 0..n {
            if !dentro[i] {
                let d = distancia(pontos[k], pontos[i]);
                if d < melhor[i].0 {
                    melhor[i] = (d, k);
                }
            }
        }
    }
    arestas
}

/// Direção das linhas de fita para o projeto: a do projeto, senão a do config; None = livre (otimizar).
pub fn azimute_do_plantio(d: &Dados, p: &crate::Projeto) -> Option<f64> {
    match p.direcao_plantio.or(d.cfg.direcao_plantio_graus) {
        Some(a) if a >= 0.0 => Some(a),
        _ => None,
    }
}

fn ponto_mais_proximo(p: Pt, a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    [a[0] + t * dx, a[1] + t * dy]
}

/// Conta tês (Σ grau−2 nos nós de grau ≥ 3) e dobras (nós de grau 2 com desvio > 20°) da rede.
pub fn conexoes_rede(arestas: &[[Pt; 2]]) -> (u32, u32) {
    let mut nos: Vec<(Pt, Vec<Pt>)> = Vec::new();
    for &[a, b] in arestas {
        for (p, q) in [(a, b), (b, a)] {
            match nos.iter_mut().find(|(n, _)| distancia(*n, p) < 1e-6) {
                Some((_, viz)) => viz.push(q),
                None => nos.push((p, vec![q])),
            }
        }
    }
    let (mut tes, mut dobras) = (0, 0);
    for (p, viz) in &nos {
        match viz.len() {
            0 | 1 => {}
            2 => {
                let (u, v) = (
                    [viz[0][0] - p[0], viz[0][1] - p[1]],
                    [viz[1][0] - p[0], viz[1][1] - p[1]],
                );
                let cos =
                    (u[0] * v[0] + u[1] * v[1]) / (u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-12);
                // reto = 180° entre os dois trechos (cos = −1); dobra se desvia mais de 20°
                if cos > -(20f64.to_radians().cos()) {
                    dobras += 1;
                }
            }
            n => tes += (n - 2) as u32,
        }
    }
    (tes, dobras)
}

/// Cabeceira RETA, perpendicular às linhas, na fração `frac` do comprimento da lavoura na direção das linhas.
/// Linha que cruza vira 2 laterais com a entrada na cabeceira; linha que não cruza é alimentada pela ponta mais
/// perto da cabeceira (a rede de cano chega até ela). Retorna (laterais, pontos da cabeceira).
pub fn dividir_na_cabeceira_reta(
    linhas: Vec<LinhaGotejo>,
    lavoura: &Poligono,
    azimute_graus: f64,
    frac: f64,
) -> (Vec<LinhaGotejo>, Vec<Pt>) {
    let (sen, cos) = azimute_graus.to_radians().sin_cos();
    let o = lavoura.0.first().copied().unwrap_or([0.0, 0.0]);
    let u = |p: Pt| (p[0] - o[0]) * cos + (p[1] - o[1]) * sen;
    let (umin, umax) = lavoura
        .0
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| {
            (a.min(u(p)), b.max(u(p)))
        });
    let uc = umin + frac.clamp(0.0, 1.0) * (umax - umin);
    let (mut tras, mut frente, mut cabeceira) = (Vec::new(), Vec::new(), Vec::new());
    for l in linhas {
        let (a, b) = if u(l.a) <= u(l.b) {
            (l.a, l.b)
        } else {
            (l.b, l.a)
        };
        let (ua, ub) = (u(a), u(b));
        if uc >= ua + 1.0 && uc <= ub - 1.0 {
            let t = (uc - ua) / (ub - ua);
            let c = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            cabeceira.push(c);
            tras.push(LinhaGotejo {
                a: c,
                b: a,
                comprimento_m: uc - ua,
            });
            frente.push(LinhaGotejo {
                a: c,
                b,
                comprimento_m: ub - uc,
            });
        } else if uc < ua + 1.0 {
            frente.push(LinhaGotejo {
                a,
                b,
                comprimento_m: l.comprimento_m,
            });
        } else {
            tras.push(LinhaGotejo {
                a: b,
                b: a,
                comprimento_m: l.comprimento_m,
            });
        }
    }
    tras.extend(frente);
    (tras, cabeceira)
}

/// Corta cada linha na fração `frac` do seu comprimento: viram 2 laterais com a entrada (a) no ponto de corte.
/// Os pontos de corte formam a CABECEIRA (o cano acompanha o meio da lavoura, mesmo irregular). Linha curta
/// demais para cortar (< 1 m de um lado) fica inteira, alimentada pela ponta mais próxima do corte.
/// Ordem de saída: um lado (por offset), depois o outro – assim cada setor fica de um lado só.
/// Retorna (laterais, pontos da cabeceira na ordem das linhas).
pub fn dividir_na_cabeceira(linhas: Vec<LinhaGotejo>, frac: f64) -> (Vec<LinhaGotejo>, Vec<Pt>) {
    let f = frac.clamp(0.0, 1.0);
    let (mut tras, mut frente, mut cabeceira) = (Vec::new(), Vec::new(), Vec::new());
    for l in linhas {
        let c = [
            l.a[0] + f * (l.b[0] - l.a[0]),
            l.a[1] + f * (l.b[1] - l.a[1]),
        ];
        let (la, lb) = (f * l.comprimento_m, (1.0 - f) * l.comprimento_m);
        cabeceira.push(c);
        if la >= 1.0 && lb >= 1.0 {
            tras.push(LinhaGotejo {
                a: c,
                b: l.a,
                comprimento_m: la,
            });
            frente.push(LinhaGotejo {
                a: c,
                b: l.b,
                comprimento_m: lb,
            });
        } else if la < lb {
            frente.push(l);
        } else {
            tras.push(LinhaGotejo {
                a: l.b,
                b: l.a,
                comprimento_m: l.comprimento_m,
            });
        }
    }
    tras.extend(frente);
    (tras, cabeceira)
}

fn limitar_laterais(
    linhas: Vec<LinhaGotejo>,
    emissor: &EmissorLinear,
) -> Result<Vec<LinhaGotejo>, String> {
    // Com pressão média nominal, metade da perda fica de cada lado da pressão nominal.
    let perda_max = 2.0
        * (emissor.pressao_max_mca - emissor.pressao_nominal_mca)
            .min(emissor.pressao_nominal_mca - emissor.pressao_min_mca);
    let perda = |l| perda_lateral_mca(l, emissor.d_int_mm, emissor.vazao_l_h_m);
    let maior = linhas.iter().map(|l| l.comprimento_m).fold(0.0, f64::max);
    if perda(maior) <= perda_max {
        return Ok(linhas);
    }
    if !perda_max.is_finite() || perda(1.0) > perda_max {
        return Err("A faixa de pressão do emissor não comporta uma lateral de 1 m".into());
    }

    let (mut menor, mut maior) = (1.0, maior);
    for _ in 0..50 {
        let meio = (menor + maior) / 2.0;
        if perda(meio) <= perda_max {
            menor = meio;
        } else {
            maior = meio;
        }
    }
    let comprimento_max = menor;

    let mut trechos = Vec::new();
    for linha in linhas {
        let n = (linha.comprimento_m / comprimento_max).ceil() as usize;
        let ponto = |t: f64| {
            [
                linha.a[0] + t * (linha.b[0] - linha.a[0]),
                linha.a[1] + t * (linha.b[1] - linha.a[1]),
            ]
        };
        let comprimento_m = linha.comprimento_m / n as f64;
        if comprimento_m < 1.0 {
            return Err("A faixa de pressão do emissor exige trechos menores que 1 m".into());
        }
        let mut a = linha.a;
        for i in 1..=n {
            let b = if i == n {
                linha.b
            } else {
                ponto(i as f64 / n as f64)
            };
            trechos.push(LinhaGotejo {
                a,
                b,
                comprimento_m,
            });
            a = b;
        }
    }
    Ok(trechos)
}

fn distancia(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn comprimento_arvore(bomba: Pt, setores: &[Setor]) -> f64 {
    // Prim, como em hidraulica::rede_arvore. Entradas coincidentes têm distância zero.
    let mut pendentes: Vec<_> = setores
        .iter()
        .map(|s| (s.entrada, distancia(bomba, s.entrada)))
        .collect();
    let mut comprimento = 0.0;
    while let Some((i, _)) = pendentes
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.1.total_cmp(&b.1))
    {
        let (entrada, menor_distancia) = pendentes.swap_remove(i);
        comprimento += menor_distancia;
        for (ponto, melhor_distancia) in &mut pendentes {
            *melhor_distancia = melhor_distancia.min(distancia(entrada, *ponto));
        }
    }
    comprimento
}

fn materiais_gotejo(
    cfg: &Config,
    emissor: &EmissorLinear,
    bomba: Pt,
    setores: &[Setor],
    linhas: &[LinhaGotejo],
    comprimento_total_m: f64,
    avisos: &mut Vec<String>,
) -> (Materiais, f64) {
    let cano_50_m = comprimento_arvore(bomba, setores) * cfg.tubos.folga_desenho;
    let existente_m = cfg.movel.cano_50_existente_m;
    let barras = ((cano_50_m - existente_m).max(0.0) / 6.0).ceil() as u32;
    let rolos = (comprimento_total_m / 2000.0).ceil() as u32;
    let pr = &cfg.precos;
    let bp = &cfg.precos_baixa_pressao;
    let preco_rolo = bp
        .get("fita_gotejo_16mm_2000m")
        .copied()
        .unwrap_or(2000.0 * emissor.preco_por_m);
    let preco_registro = bp
        .get("registro_manual_setor")
        .copied()
        .unwrap_or(pr.registro_esfera_50);
    let preco_te_registro = bp
        .get("te_registro_setor")
        .copied()
        .unwrap_or(pr.te_50 + preco_registro + pr.adaptador_rosca);
    let mut preco_bp = |chave, nome| {
        bp.get(chave).copied().unwrap_or_else(|| {
            avisos.push(format!(
                "Preço de {nome} ausente na configuração de baixa pressão"
            ));
            0.0
        })
    };
    let item = |nome: &str, quantidade, preco_unit, obs: &str| Item {
        item: nome.into(),
        quantidade,
        preco_unit,
        obs: obs.into(),
    };
    let fita = item(
        "Fita gotejadora (rolo de 2.000 m)",
        rolos,
        preco_rolo,
        &emissor.fonte,
    );
    let reposicao = fita.total() / emissor.vida_safras;
    let mut itens = vec![
        fita,
        item(
            "Conector de início de linha",
            linhas.len() as u32,
            preco_bp("conector_inicio_linha", "conector de início de linha"),
            "Um por trecho de fita",
        ),
        item(
            "Filtro de disco 2\"",
            1,
            preco_bp("filtro_disco_2pol", "filtro de disco"),
            "Na saída da bomba",
        ),
        item(
            "Tê + registro manual de setor",
            setores.len() as u32,
            preco_te_registro,
            "Um por setor",
        ),
        item(
            "Cano 50 mm rosca (barra de 6 m)",
            barras,
            cfg.movel.preco_cano_50_rosca_barra,
            &format!("Descontados até {existente_m:.0} m de cano existente"),
        ),
        item(
            "Válvula de pé com crivo 2½\"",
            1,
            pr.valvula_pe_crivo,
            "Na sucção",
        ),
        item("Manômetro", 1, pr.manometro, "Na rede"),
    ];
    itens.retain(|i| i.quantidade > 0);
    (
        Materiais {
            cano_50_m,
            cano_75_m: 0.0,
            itens,
        },
        reposicao,
    )
}

/// Tira das linhas os pedaços que caem em `fora` (descarta pedaços < 1 m).
pub fn remover_areas_fora(linhas: Vec<LinhaGotejo>, fora: &[Poligono]) -> Vec<LinhaGotejo> {
    if fora.is_empty() {
        return linhas;
    }
    let mut saida = Vec::with_capacity(linhas.len());
    for l in linhas {
        // intervalos de t a remover (união dos polígonos)
        let mut tirar: Vec<(f64, f64)> = fora
            .iter()
            .flat_map(|p| p.intervalos_dentro(l.a, l.b))
            .collect();
        tirar.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut t = 0.0;
        let mut pedacos = Vec::new();
        for (t0, t1) in tirar {
            if t0 > t {
                pedacos.push((t, t0));
            }
            t = t.max(t1);
        }
        if t < 1.0 {
            pedacos.push((t, 1.0));
        }
        let (dx, dy) = (l.b[0] - l.a[0], l.b[1] - l.a[1]);
        for (t0, t1) in pedacos {
            let comprimento_m = l.comprimento_m * (t1 - t0);
            if comprimento_m >= 1.0 {
                saida.push(LinhaGotejo {
                    a: [l.a[0] + dx * t0, l.a[1] + dy * t0],
                    b: [l.a[0] + dx * t1, l.a[1] + dy * t1],
                    comprimento_m,
                });
            }
        }
    }
    saida
}
