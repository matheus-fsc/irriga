//! Modo GRAVIDADE: a mangueira da captação alta enche um reservatório escavado (lona) perto da lavoura;
//! do reservatório a água desce por gravidade até a fita de gotejo – sem bomba e sem gasolina.
//!
//! Modelo:
//! - A adutora existente (trechos do config) entrega `vazao_medida_m3h` com a ponta aberta. Daí sai a carga
//!   equivalente H = Σ perdas(Q_medida) [Hazen-Williams]. Estendendo a mangueira até o reservatório (L extra em
//!   1"), a vazão de chegada Q resolve Σ perdas(Q) + J₁″(Q)·L = H + (cota da ponta − cota da entrada).
//! - Água no reservatório: nível mínimo = cota do terreno − profundidade + fundo morto (conservador).
//! - O gotejo é o mesmo de `gotejo::projetar`, com a "bomba" no reservatório e uma curva que só permite
//!   setores cuja altura exigida caiba na queda disponível (H0 = 0,5/rotação_max², Qmax grande, sucção
//!   negativa = profundidade da água). Gasolina = 0.
//! - Volume: a mangueira enche 24 h; no pico a área com fita pede A·pico_bruto. O reservatório guarda o que
//!   chega enquanto não se rega: V = (min(demanda, 24·Q) − Q·horas_de_rega)·folga.
//! - Cava quadrada em tronco de pirâmide (talude h:v), lona no fundo, nos taludes e na ancoragem.
use serde::Serialize;

use crate::config::CfgGravidade;
use crate::geo::{Poligono, Pt};
use crate::gotejo::{self, OpcoesGotejo, ResultadoGotejo};
use crate::hidraulica::hazen_williams_j;
use crate::materiais::Item;
use crate::{Dados, Projeto};

#[derive(Debug, Clone, Serialize)]
pub struct ResultadoGravidade {
    pub gotejo: ResultadoGotejo,
    pub reservatorio: Pt,
    pub ponta_mangueira: Pt,
    /// mangueira 1" nova, da ponta atual até o reservatório (m)
    pub mangueira_extra_m: f64,
    pub cota_terreno: f64,
    pub cota_ponta: f64,
    /// nível mínimo da água (saída do reservatório)
    pub cota_agua_min: f64,
    pub vazao_entrada_m3h: f64,
    pub volume_dia_m3: f64,
    /// água que a área com fita pede por dia no pico
    pub demanda_dia_m3: f64,
    /// fração da demanda de pico que a mangueira cobre (≤ 1)
    pub cobertura: f64,
    /// área que a mangueira consegue regar no pico (m²)
    pub area_max_m2: f64,
    pub volume_util_m3: f64,
    pub profundidade_m: f64,
    pub lado_fundo_m: f64,
    pub lado_topo_m: f64,
    pub escavacao_m3: f64,
    pub lona_m2: f64,
    pub horas_retro: f64,
    pub dias_escavacao_manual: f64,
    /// compra total (lista do gotejo + mangueira + lona + escavação + saída)
    pub custo_total: f64,
    pub avisos: Vec<String>,
    /// área sem fita posta automaticamente para caber na água (None = coube tudo ou `limitar` = false)
    pub recorte: Option<Poligono>,
}

fn perda_adutora(c: &CfgGravidade, q: f64, ch: f64) -> f64 {
    c.adutora_trechos
        .iter()
        .map(|t| hazen_williams_j(q, t[1], ch) * t[0])
        .sum()
}

/// Vazão que chega ao reservatório (m³/h) com a mangueira estendida; None se a água não chega lá.
pub fn vazao_chegada(
    c: &CfgGravidade,
    c_hazen: f64,
    z_ponta: f64,
    z_entrada: f64,
    l_extra: f64,
) -> Option<f64> {
    let carga = perda_adutora(c, c.vazao_medida_m3h, c_hazen) + z_ponta - z_entrada;
    if carga <= 0.0 {
        return None;
    }
    let f = |q: f64| {
        perda_adutora(c, q, c_hazen) + hazen_williams_j(q, c.d_int_mangueira_mm, c_hazen) * l_extra
            - carga
    };
    let (mut lo, mut hi) = (0.0, 30.0);
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        if f(m) < 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo > 1e-3).then_some(lo)
}

/// Volume de um tronco de pirâmide quadrado do fundo (lado b) até a altura h, talude m (h:v).
fn volume_ate(b: f64, m: f64, h: f64) -> f64 {
    b * b * h + 2.0 * m * b * h * h + 4.0 / 3.0 * m * m * h * h * h
}

/// Dimensões da cava para guardar `volume_util` entre o fundo morto e a borda livre.
/// Devolve (lado do fundo, lado do topo, escavação m³, lona m²).
pub fn dimensionar(c: &CfgGravidade, profundidade: f64, volume_util: f64) -> (f64, f64, f64, f64) {
    let m = c.talude_h_v.max(0.0);
    let z0 = c.fundo_morto_m;
    let z1 = (profundidade - c.borda_livre_m).max(z0 + 0.1);
    let util = |b: f64| volume_ate(b, m, z1) - volume_ate(b, m, z0);
    let (mut lo, mut hi) = (0.3, 300.0);
    for _ in 0..80 {
        let b = 0.5 * (lo + hi);
        if util(b) < volume_util {
            lo = b;
        } else {
            hi = b;
        }
    }
    let b = hi;
    let topo = b + 2.0 * m * profundidade;
    let escavacao = volume_ate(b, m, profundidade);
    let talude = (b + m * profundidade) * profundidade * (1.0 + m * m).sqrt();
    let lona = b * b + 4.0 * talude + 4.0 * (topo + c.ancoragem_m) * c.ancoragem_m;
    (b, topo, escavacao, lona)
}

fn distancia(a: Pt, b: Pt) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Gotejo alimentado pelo reservatório do projeto.
pub fn projetar(
    d: &Dados,
    projeto: &Projeto,
    op: &OpcoesGotejo,
) -> Result<ResultadoGravidade, String> {
    let r = projeto
        .reservatorio
        .as_ref()
        .ok_or("o projeto não tem reservatório")?;
    projetar_em(d, [r.x, r.y], r.profundidade_m, op, true)
}

/// Parte da lavoura MAIS LONGE do reservatório que fica sem fita para a área regada caber em `area_alvo`:
/// um semiplano perpendicular à direção reservatório → centro da lavoura (procura pela malha de 1 m).
pub fn recorte_para_area(
    d: &Dados,
    pos: Pt,
    fora: &[Poligono],
    area_alvo: f64,
) -> Option<Poligono> {
    let g = &d.grade;
    let livre: Vec<Pt> = (0..g.ny)
        .flat_map(|j| (0..g.nx).map(move |i| (i, j)))
        .filter(|&(i, j)| g.dentro[j * g.nx + i])
        .map(|(i, j)| [g.x0 + i as f64 * g.passo, g.y0 + j as f64 * g.passo])
        .filter(|p| !fora.iter().any(|f| f.contem(p[0], p[1])))
        .collect();
    let celula = g.passo * g.passo;
    if livre.len() as f64 * celula <= area_alvo {
        return None;
    }
    let n = livre.len() as f64;
    let c = [
        livre.iter().map(|p| p[0]).sum::<f64>() / n,
        livre.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let (ux, uy) = {
        let (x, y) = (c[0] - pos[0], c[1] - pos[1]);
        let m = x.hypot(y).max(1e-9);
        (x / m, y / m)
    };
    let mut proj: Vec<f64> = livre
        .iter()
        .map(|p| (p[0] - pos[0]) * ux + (p[1] - pos[1]) * uy)
        .collect();
    proj.sort_by(f64::total_cmp);
    let k = ((area_alvo / celula) as usize).clamp(1, proj.len() - 1);
    let t = proj[k];
    let (px, py) = (-uy, ux);
    let grande = 5000.0;
    let o = [pos[0] + ux * t, pos[1] + uy * t];
    Some(Poligono(vec![
        [o[0] + px * grande, o[1] + py * grande],
        [o[0] - px * grande, o[1] - py * grande],
        [
            o[0] - px * grande + ux * grande,
            o[1] - py * grande + uy * grande,
        ],
        [
            o[0] + px * grande + ux * grande,
            o[1] + py * grande + uy * grande,
        ],
    ]))
}

/// Gotejo alimentado por um reservatório em `pos` com a profundidade dada. `limitar`: tira a fita da parte
/// mais longe do reservatório até a área caber na água que a mangueira entrega no pico.
pub fn projetar_em(
    d: &Dados,
    pos: Pt,
    profundidade: f64,
    op: &OpcoesGotejo,
    limitar: bool,
) -> Result<ResultadoGravidade, String> {
    let c = d
        .cfg
        .gravidade
        .clone()
        .ok_or("o config não tem a seção gravidade")?;
    let ch = d.cfg.tubos.c_hazen;
    let prof = profundidade.max(c.fundo_morto_m + c.borda_livre_m + 0.3);
    let ponta = c.ponta_mangueira_utm;
    let z_t = d.dem.cota(pos[0], pos[1]);
    let z_p = d.dem.cota(ponta[0], ponta[1]);
    let l_extra = distancia(ponta, pos) * d.cfg.tubos.folga_desenho;
    // a mangueira despeja por cima da borda (+0,3 m)
    let q_in = vazao_chegada(&c, ch, z_p, z_t + 0.3, l_extra).ok_or_else(|| {
        format!("O reservatório (cota {z_t:.0} m) está alto ou longe demais: a água da mangueira não chega lá")
    })?;
    let z_agua = z_t - prof + c.fundo_morto_m;

    // "bomba" = queda disponível: só cabem setores com altura exigida ≤ 0,5 m (ver doc do módulo)
    let rmax = op.rotacao_max.clamp(0.05, 1.0);
    let mut d2 = d.clone();
    {
        let b = &mut d2.cfg.bomba;
        b.h0_mca = 0.5 / (rmax * rmax);
        b.qmax_m3h = 60.0;
        b.potencia_motor_cv = 1000.0;
        b.consumo_l_kwh.otimista = Some(0.0);
        b.consumo_l_kwh.pessimista = Some(0.0);
    }
    d2.cfg.relevo.altura_succao_m = z_t - z_agua;
    d2.cfg.succao.comprimento_m = 0.0;
    d2.cfg.succao.k_valvula_pe_crivo = 0.0;
    d2.cfg.succao.k_curvas = 0.0;
    let mut o = op.clone();
    o.otimizar_bomba = false;
    o.horas_max_dia = 24.0;
    let pico = d.demanda.pico_liquido_mm_dia(&o.cenario, o.ciclo_dias) / o.emissor.eficiencia;
    let mut recorte = None;
    if limitar && pico > 0.0 {
        if let Some(f) = recorte_para_area(d, pos, &o.fora, q_in * 24.0 / pico * 1000.0) {
            o.fora.push(f.clone());
            recorte = Some(f);
        }
    }
    let mut g = gotejo::projetar(&d2, pos, &o).map_err(|e| {
        if e.contains("incapaz") {
            format!(
                "Pouca queda: com a água a {z_agua:.0} m nem um setor pequeno recebe pressão. Leve o reservatório para mais alto"
            )
        } else {
            e
        }
    })?;
    g.combustivel_l_safra = 0.0;
    for h in &mut g.hid {
        h.combustivel_l_h = 0.0;
        h.potencia_eixo_kw = 0.0;
    }

    let area: f64 = g.setores.iter().map(|s| s.area_m2).sum();
    let demanda = area * pico / 1000.0;
    let volume_dia = q_in * 24.0;
    let cobertura = if demanda > 0.0 {
        (volume_dia / demanda).min(1.0)
    } else {
        1.0
    };
    let area_max = if pico > 0.0 {
        volume_dia / pico * 1000.0
    } else {
        area
    };
    let horas_rega = g.horas_dia_pico * cobertura;
    let volume_util =
        ((demanda.min(volume_dia) - q_in * horas_rega).max(0.0) * c.folga_volume).max(1.0);
    let (lado_fundo, lado_topo, escavacao, lona) = dimensionar(&c, prof, volume_util);
    let horas_retro = (escavacao / c.retro_m3_h).max(c.retro_horas_min);
    let dias_manual = escavacao / c.escavacao_manual_m3_dia.max(0.1);

    // lista de compra: sem válvula de pé; filtro na saída do reservatório; + mangueira, lona, escavação, saída
    let itens = &mut g.materiais.itens;
    itens.retain(|i| !i.item.contains("Válvula de pé"));
    for i in itens.iter_mut() {
        if i.obs.contains("saída da bomba") {
            i.obs = "Na saída do reservatório".into();
        }
    }
    if l_extra > 1.0 {
        itens.push(Item {
            item: "Mangueira PE 1\" (rolo de 100 m) · ponta atual → reservatório".into(),
            quantidade: (l_extra / 100.0).ceil() as u32,
            preco_unit: c.preco_mangueira_1pol_100m,
            obs: format!("{l_extra:.0} m · Mercado Livre 22/12/2026"),
        });
    }
    itens.push(Item {
        item: "Lona PEAD 0,5 mm (m²) · reservatório".into(),
        quantidade: lona.ceil() as u32,
        preco_unit: c.preco_lona_m2,
        obs: format!(
            "cava {lado_topo:.1} × {lado_topo:.1} m em cima, {lado_fundo:.1} m no fundo, {prof:.1} m de fundura (talude {:.0}:1) · R$ 16,5 a 22/m²",
            c.talude_h_v
        ),
    });
    itens.push(Item {
        item: "Escavação com retroescavadeira (hora)".into(),
        quantidade: horas_retro.ceil() as u32,
        preco_unit: c.retro_r_h,
        obs: format!(
            "[ESTIMATIVA] {escavacao:.0} m³ a {:.0} m³/h; à mão ≈ {dias_manual:.0} dias de 1 pessoa · COTAR NA REGIÃO",
            c.retro_m3_h
        ),
    });
    itens.push(Item {
        item: "Saída em sifão 50 mm + registro geral".into(),
        quantidade: 1,
        preco_unit: c.saida_reservatorio,
        obs: "[ESTIMATIVA] tubo sobre a borda (não furar a lona)".into(),
    });
    let custo_total = g.materiais.total_sem_opcionais();

    let mut avisos = Vec::new();
    if cobertura < 0.999 {
        avisos.push(format!(
            "A mangueira enche {volume_dia:.0} m³/dia e a área com fita pede {demanda:.0} m³/dia no pico: só {:.0} % da água necessária. \
             Desenhe \"área fora\" até sobrar ~{area_max:.0} m² com fita, ou complete com a bomba nos dias de pico.",
            100.0 * cobertura
        ));
    }
    g.avisos.retain(|a| !a.contains("h/dia de bomba"));

    Ok(ResultadoGravidade {
        gotejo: g,
        reservatorio: pos,
        ponta_mangueira: ponta,
        mangueira_extra_m: l_extra,
        cota_terreno: z_t,
        cota_ponta: z_p,
        cota_agua_min: z_agua,
        vazao_entrada_m3h: q_in,
        volume_dia_m3: volume_dia,
        demanda_dia_m3: demanda,
        cobertura,
        area_max_m2: area_max,
        volume_util_m3: volume_util,
        profundidade_m: prof,
        lado_fundo_m: lado_fundo,
        lado_topo_m: lado_topo,
        escavacao_m3: escavacao,
        lona_m2: lona,
        horas_retro,
        dias_escavacao_manual: dias_manual,
        custo_total,
        avisos,
        recorte,
    })
}

/// Procura o lugar do reservatório no relevo: malha de `passo` m fora da lavoura, até `raio` m dela, com
/// queda suficiente. Critério: menor custo por m² efetivamente regado no pico (área × cobertura).
pub fn melhor_local(
    d: &Dados,
    profundidade: f64,
    op: &OpcoesGotejo,
    passo: f64,
    raio: f64,
) -> Option<(Pt, ResultadoGravidade)> {
    let c = d.cfg.gravidade.as_ref()?;
    let lav = &d.geo.lavoura;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &lav.0 {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let t = &d.dem.transform;
    let (dx0, dy1) = (t[2], t[5]);
    let (dx1, dy0) = (
        t[2] + t[0] * d.dem.largura as f64,
        t[5] + t[4] * d.dem.altura as f64,
    );
    let z_min_lav = lav
        .0
        .iter()
        .map(|p| d.dem.cota(p[0], p[1]))
        .fold(f64::MAX, f64::min);
    // queda mínima para o setor mais baixo: pressão da fita + filtro
    let custos = d.cfg.custos.clone().unwrap_or_default();
    let queda_min = op.emissor.pressao_nominal_mca + custos.filtro_perda_mca;
    let mut candidatos = Vec::new();
    let mut y = (y0 - raio).max(dy0.min(dy1) + 5.0);
    while y <= (y1 + raio).min(dy0.max(dy1) - 5.0) {
        let mut x = (x0 - raio).max(dx0 + 5.0);
        while x <= (x1 + raio).min(dx1 - 5.0) {
            let z = d.dem.cota(x, y);
            let agua = z - profundidade + c.fundo_morto_m;
            if !lav.contem(x, y) && agua - z_min_lav >= queda_min {
                let dist_lav = lav
                    .0
                    .iter()
                    .map(|p| distancia(*p, [x, y]))
                    .fold(f64::MAX, f64::min);
                if dist_lav <= raio {
                    candidatos.push([x, y]);
                }
            }
            x += passo;
        }
        y += passo;
    }
    let mut melhor: Option<(f64, Pt, ResultadoGravidade)> = None;
    for p in candidatos {
        let Ok(r) = projetar_em(d, p, profundidade, op, true) else {
            continue;
        };
        let area: f64 = r.gotejo.setores.iter().map(|s| s.area_m2).sum();
        let efetiva = area * r.cobertura;
        if efetiva <= 0.0 {
            continue;
        }
        let nota = r.custo_total / efetiva;
        if melhor.as_ref().is_none_or(|(n, _, _)| nota < *n) {
            melhor = Some((nota, p, r));
        }
    }
    melhor.map(|(_, p, r)| (p, r))
}
