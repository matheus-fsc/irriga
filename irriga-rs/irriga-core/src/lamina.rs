//! Lâmina de água na grade de 1 m, setor automático, métricas de uniformidade e intensidade.
//!
//! DONO: Codex B. Referência EXATA: scripts/simulador.py (setor_auto, carimbo, e as métricas dentro de
//! simular). Testes: tests/lamina.rs e tests/projetos.rs. Não mude as assinaturas públicas sem combinar.
use crate::geo::{round_py, Grade, Poligono};
use std::f64::consts::PI;

/// Maior arco de direções com ≥ 70 % dos pontos dentro da lavoura (mín. `angmin` graus).
/// Entradas em MEIO METRO já arredondadas (xr = round(2x) …), igual ao Python (que usa cache).
/// Algoritmo (copiar do Python): ângulos 0,5,…,355; raios linspace(0,15R, R, 10); `bons[a]` = fração dentro ≥ 0,7.
/// Todos bons ou nenhum → (0, 360). Senão: rotaciona a partir do 1º ruim, acha a maior sequência de bons;
/// ini = ângulo do início − 2,5; larg = 5·comprimento; larg ≥ 300 → (0, 360); larg < angmin → abre
/// simetricamente até angmin. ini em [0, 360). angmin ≥ 360 → (0, 360) direto.
pub fn setor_auto(lavoura: &Poligono, xr: i64, yr: i64, rr: i64, angmin: f64) -> (f64, f64) {
    if angmin >= 360.0 || lavoura.0.is_empty() {
        return (0.0, 360.0);
    }

    const N_ANGULOS: usize = 72;
    const PASSO_GRAUS: f64 = 5.0;
    let (x, y, r) = (xr as f64 / 2.0, yr as f64 / 2.0, rr as f64 / 2.0);
    let raio_inicial = 0.15 * r;
    let passo_raio = (r - raio_inicial) / 9.0;
    let mut raios: [f64; 10] = std::array::from_fn(|i| raio_inicial + i as f64 * passo_raio);
    raios[9] = r; // O linspace inclui o extremo final exato.

    let bons: [bool; N_ANGULOS] = std::array::from_fn(|i| {
        let (sen, cos) = (i as f64 * PASSO_GRAUS).to_radians().sin_cos();
        raios
            .iter()
            .filter(|&&raio| lavoura.contem(x + cos * raio, y + sen * raio))
            .count()
            >= 7
    });
    let Some(primeiro_ruim) = bons.iter().position(|&bom| !bom) else {
        return (0.0, 360.0);
    };

    let (mut melhor_inicio, mut melhor_tamanho, mut tamanho) = (0, 0, 0);
    let rotacao = bons[primeiro_ruim..].iter().chain(&bons[..primeiro_ruim]);
    for (i, &bom) in rotacao.enumerate() {
        if bom {
            tamanho += 1;
            if tamanho > melhor_tamanho {
                melhor_inicio = i + 1 - tamanho;
                melhor_tamanho = tamanho;
            }
        } else {
            tamanho = 0;
        }
    }

    let mut larg = melhor_tamanho as f64 * PASSO_GRAUS;
    if larg == 0.0 || larg >= 300.0 {
        return (0.0, 360.0);
    }

    let mut ini = ((melhor_inicio + primeiro_ruim) % N_ANGULOS) as f64 * PASSO_GRAUS - 2.5;
    if larg < angmin {
        ini -= (angmin - larg) / 2.0;
        larg = angmin;
    }
    (ini.rem_euclid(360.0), larg)
}

/// Mapa de lâmina na grade (valores por célula, mesma indexação de `Grade::dentro`).
#[derive(Debug, Clone)]
pub struct Mapa {
    pub valores: Vec<f64>,
}

impl Mapa {
    pub fn zeros(g: &Grade) -> Self {
        Mapa {
            valores: vec![0.0; g.nx * g.ny],
        }
    }
}

/// Vento (deslocamento do padrão a favor do vento). NE → o jato vai para SW (225°).
#[derive(Debug, Clone, Copy)]
pub struct Vento {
    /// direção PARA ONDE o padrão é empurrado, graus (0 = leste, anti-horário). NE → 225.
    pub para_onde_graus: f64,
    /// fração do raio (config.layout.vento_desloc_frac_raio)
    pub desloc_frac_raio: f64,
}

/// Soma no mapa a água de UMA posição (perfil triangular [ESTIMATIVA]) e devolve o tempo relativo
/// t_rel = (π·R²·larg/360)/Q. Copiar scripts/simulador.py:carimbo: n = ceil(1,05R); ci = round(x − x0);
/// ri = round(y − y0) (round do Python = meio para o par); f = max(0, 1 − r/R); setor:
/// ((deg(atan2(dy,dx)) mod 360 − ini) mod 360) ≤ larg (mod = rem_euclid) quando larg < 359,9;
/// sub = f/Σf·Q·t_rel; recorte nas bordas da grade. Σf = 0 → devolve 0 sem somar.
#[allow(clippy::too_many_arguments)]
pub fn carimbo(
    mapa: &mut Mapa,
    g: &Grade,
    mut x: f64,
    mut y: f64,
    r: f64,
    q: f64,
    ini: f64,
    larg: f64,
    vento: Option<Vento>,
) -> f64 {
    if let Some(v) = vento {
        let d = v.desloc_frac_raio * r;
        let (sen, cos) = v.para_onde_graus.to_radians().sin_cos();
        x += d * cos;
        y += d * sen;
    }

    let Some((pesos, soma, centro)) = padrao(g, x, y, r, ini, larg) else {
        return 0.0;
    };
    // Normaliza o padrão inteiro, inclusive a parte que cai além da grade.
    let t_rel = area_setor(r, larg) / q;
    somar_padrao(mapa, g, &pesos, soma, centro, q * t_rel);
    t_rel
}

/// Pesos do perfil triangular de UMA posição (lado 2n+1, centrado na célula (ci, ri)) e sua soma.
type Padrao = (Vec<f64>, f64, (isize, isize, isize));

fn padrao(g: &Grade, x: f64, y: f64, r: f64, ini: f64, larg: f64) -> Option<Padrao> {
    let n = (r * 1.05).ceil() as isize;
    if n < 0 {
        return None; // O intervalo de amostragem do Python fica vazio.
    }
    let ci = round_py(x - g.x0) as isize;
    let ri = round_py(y - g.y0) as isize;
    let dx_centro = ci as f64 + g.x0 - x;
    let dy_centro = ri as f64 + g.y0 - y;
    let lado = (2 * n + 1) as usize;
    let setor_parcial = larg < 359.9;
    let mut pesos = vec![0.0; lado * lado];
    let mut soma = 0.0;

    for (lin, linha) in pesos.chunks_exact_mut(lado).enumerate() {
        let dy = (lin as isize - n) as f64 + dy_centro;
        let dy2 = dy * dy;
        for (col, peso) in linha.iter_mut().enumerate() {
            let dx = (col as isize - n) as f64 + dx_centro;
            let f = (1.0 - (dx * dx + dy2).sqrt() / r).max(0.0);
            if f > 0.0
                && (!setor_parcial || {
                    let angulo = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                    (angulo - ini).rem_euclid(360.0) <= larg
                })
            {
                *peso = f;
                soma += f;
            }
        }
    }
    if soma == 0.0 {
        return None;
    }
    Some((pesos, soma, (ci, ri, n)))
}

/// Soma no mapa `volume` (m³ por m² de célula → mm·m² ×1000 conforme a escala do chamador) com o
/// perfil triangular de uma posição: usado quando várias posições funcionam juntas por um mesmo tempo
/// (aspersores pequenos em turno), em que a água de cada uma é vazão × tempo.
#[allow(clippy::too_many_arguments)]
pub fn carimbo_volume(
    mapa: &mut Mapa,
    g: &Grade,
    x: f64,
    y: f64,
    r: f64,
    ini: f64,
    larg: f64,
    volume: f64,
) {
    if let Some((pesos, soma, centro)) = padrao(g, x, y, r, ini, larg) {
        somar_padrao(mapa, g, &pesos, soma, centro, volume);
    }
}

/// Soma no mapa o padrão normalizado `pesos/soma` multiplicado por `volume`, com recorte na grade.
fn somar_padrao(
    mapa: &mut Mapa,
    g: &Grade,
    pesos: &[f64],
    soma: f64,
    (ci, ri, n): (isize, isize, isize),
    volume: f64,
) {
    let lado = (2 * n + 1) as usize;
    let (c_base, r_base) = (ci - n, ri - n);
    let (c0, c1) = (c_base.max(0), (ci + n + 1).min(g.nx as isize));
    let (r0, r1) = (r_base.max(0), (ri + n + 1).min(g.ny as isize));
    if c0 < c1 {
        let largura = (c1 - c0) as usize;
        for lin in r0..r1 {
            let destino = lin as usize * g.nx + c0 as usize;
            let origem = (lin - r_base) as usize * lado + (c0 - c_base) as usize;
            for (valor, &peso) in mapa.valores[destino..destino + largura]
                .iter_mut()
                .zip(&pesos[origem..origem + largura])
            {
                *valor += peso / soma * volume;
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
pub struct Metricas {
    /// coeficiente de uniformidade de Christiansen (fração)
    pub cuc: f64,
    /// uniformidade de distribuição do ¼ mais seco (fração)
    pub du: f64,
    /// fração das células da lavoura com menos de ½ da média
    pub seca: f64,
    /// fração da água total que caiu fora da lavoura
    pub fora: f64,
}

/// Métricas dentro da lavoura (igual ao Python): média = 0 → {cuc 0, du 0, seca 1, fora 0}.
/// DU = média do ¼ menor (n/4 por divisão inteira) / média. Com média positiva e menos de quatro
/// células dentro da lavoura, o quarto inferior é vazio e a DU é NaN, como no NumPy.
pub fn metricas(mapa: &Mapa, g: &Grade) -> Metricas {
    let mut dentro = Vec::new();
    let mut soma_fora = 0.0;
    for (&valor, &na_lavoura) in mapa.valores.iter().zip(&g.dentro) {
        if na_lavoura {
            dentro.push(valor);
        } else {
            soma_fora += valor;
        }
    }

    let n = dentro.len();
    let soma_dentro = dentro.iter().sum::<f64>();
    let media = soma_dentro / n as f64;
    if media <= 0.0 || media.is_nan() {
        return Metricas {
            seca: 1.0,
            ..Metricas::default()
        };
    }

    // CUC de Christiansen (1942): desvio absoluto médio em relação à média.
    let desvio = dentro.iter().map(|&d| (d - media).abs()).sum::<f64>() / n as f64;
    let secas = dentro.iter().filter(|&&d| d < 0.5 * media).count();

    // DU de Merriam & Keller (1978): média do quarto inferior sobre a média geral.
    let n_quarto = n / 4;
    let (quarto, _, _) = dentro.select_nth_unstable_by(n_quarto, f64::total_cmp);
    let media_quarto = quarto.iter().sum::<f64>() / n_quarto as f64;

    Metricas {
        cuc: 1.0 - desvio / media,
        du: media_quarto / media,
        seca: secas as f64 / n as f64,
        fora: soma_fora / (soma_dentro + soma_fora),
    }
}

/// Intensidade de aplicação de UMA posição (lacuna 1: comparar com a infiltração do solo, VIB).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Intensidade {
    /// média sobre a área molhada do setor: 1000·Q / (π·R²·larg/360)  (mm/h)
    pub media_mm_h: f64,
    /// pico do perfil triangular (centro) = 3 × média  (mm/h)
    pub pico_mm_h: f64,
}

fn area_setor(r: f64, larg: f64) -> f64 {
    PI * (r * r) * larg / 360.0
}

pub fn intensidade(q_m3h: f64, r_m: f64, larg_graus: f64) -> Intensidade {
    // O guia Nelson Big Gun Portable / Solid Set (§ 1.4.1) usa vazão por área × 1000.
    // Para uma posição, usamos a área do setor e o pico do perfil triangular.
    let media_mm_h = 1000.0 * q_m3h / area_setor(r_m, larg_graus);
    Intensidade {
        media_mm_h,
        pico_mm_h: 3.0 * media_mm_h,
    }
}

/// Situação da intensidade frente à VIB do solo: "ok" se média ≤ 0,8·VIB, "atenção" se ≤ VIB,
/// "escoamento" se > VIB (sugere rega em ciclos ou setor maior).
pub fn risco_escoamento(i: &Intensidade, vib_mm_h: f64) -> &'static str {
    if i.media_mm_h <= 0.8 * vib_mm_h {
        "ok"
    } else if i.media_mm_h <= vib_mm_h {
        "atenção"
    } else {
        "escoamento"
    }
}
