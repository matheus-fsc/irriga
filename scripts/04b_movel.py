"""ETAPA 4b – PROJETO ECONÔMICO MÓVEL (orçamento ≤ R$ 5 mil, 1 pessoa opera).

Conceito (o que o produtor já faz, mas com menos trabalho):
  * A bomba fica na margem do córrego (água o ano todo) ou do brejo (água até junho – o ciclo
    plantado em ~25/fev vai até ~fim de junho).
  * De cada ponto de bomba sai UMA LINHA RETA de cano rosqueável entrando na lavoura, montada UMA VEZ
    por safra. Ao longo dela ficam "hidrantes" simples (tê + registro). O canhão é levado de um
    hidrante para o outro: ninguém desmonta cano no dia a dia.
  * Cada canhão trabalha com a pressão que REALMENTE chega naquele ponto (Hazen-Williams, conta à mão)
    → raio e vazão variam por posição (mais perto da água = mais alcance).
  * Busca gulosa: vai acrescentando a linha (ponto de bomba + direção + espaçamento) que mais melhora
    a nota, até não valer mais a pena. Nota = (1 − CUC) + água fora + água no córrego/brejo
    + penalidade por posição (trabalho) + penalidade por cano além do que já existe (custo).
  * Variantes de cano: só os 140 m de 50 mm existentes; ou + trecho novo de 75 mm saindo da bomba.

Saídas: dados/movel.json, saidas/lamina_movel.png
"""
import math

import geopandas as gpd
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
import rasterio
import shapely
from shapely.geometry import LineString, Point

from comum import (CFG, DADOS, SAIDAS, coef_emissor, ler_json, ponto_operacao_manual, raio_na_pressao,
                   salvar_json)

A, L, T, M = CFG["aspersor_A"], CFG["layout"], CFG["tubos"], CFG["movel"]
GEO = DADOS / "geometria.gpkg"
area = gpd.read_file(GEO, layer="area").geometry[0]
corrego = gpd.read_file(GEO, layer="corrego").geometry[0]
brejo = gpd.read_file(GEO, layer="brejo_area").geometry[0]
dem_r = rasterio.open(DADOS / "dem_utm.tif")
demanda = ler_json("demanda.json")
K_A = coef_emissor(A)
D50, D75 = T["opcoes"]["50"]["d_int_mm"], T["opcoes"]["75"]["d_int_mm"]


def cota(x, y):
    return float(next(dem_r.sample([(x, y)]))[0])


# ---------------------------------------------------------------- grade de 1 m
CEL = 1.0
x0, y0, x1, y1 = area.bounds
MARG = 36
xs = np.arange(x0 - MARG, x1 + MARG, CEL) + 0.5
ys = np.arange(y0 - MARG, y1 + MARG, CEL) + 0.5
XX, YY = np.meshgrid(xs, ys)
DENTRO = shapely.contains_xy(area, XX, YY)
SENS = shapely.contains_xy(corrego.buffer(L["buffer_corrego_m"]).union(brejo), XX, YY) & ~DENTRO


def setor(x, y, R):
    """Maior arco de direções que ficam ≥70 % dentro da área (mínimo 180°)."""
    angs = np.arange(0, 360, 5); rr = np.linspace(0.15 * R, R, 10)
    bons = shapely.contains_xy(area, x + np.outer(np.cos(np.radians(angs)), rr),
                               y + np.outer(np.sin(np.radians(angs)), rr)).mean(axis=1) >= 0.7
    if bons.all():
        return 0.0, 360.0
    k = int(np.argmin(bons)); rot = np.roll(bons, -k); best, i = (0, 0), 0
    while i < len(rot):
        if rot[i]:
            j = i
            while j < len(rot) and rot[j]:
                j += 1
            if j - i > best[1] - best[0]:
                best = (i, j)
            i = j
        else:
            i += 1
    ini = angs[(best[0] + k) % len(angs)] - 2.5; larg = (best[1] - best[0]) * 5.0
    if larg >= 300:
        return 0.0, 360.0
    if larg < A["angulo_minimo_setor"]:
        ini -= (A["angulo_minimo_setor"] - larg) / 2; larg = A["angulo_minimo_setor"]
    return ini % 360, larg


def mapa_posicao(x, y, R, Q, ini, larg):
    """Lâmina (mm) de UMA posição, para 1 unidade de tempo relativa ajustada (ver abaixo)."""
    n = int(math.ceil(R * 1.1))
    ci = int(round((x - xs[0]))); ri = int(round((y - ys[0])))
    d = np.arange(-n, n + 1)
    DX, DY = np.meshgrid(d + (ci + xs[0] - x), d + (ri + ys[0] - y))
    r = np.hypot(DX, DY); f = np.clip(1 - r / R, 0, None)          # perfil triangular [ESTIMATIVA]
    if larg < 359.9:
        phi = np.degrees(np.arctan2(DY, DX)) % 360
        f = np.where(((phi - ini) % 360) <= larg, f, 0.0)
    # tempo ∝ área molhada / vazão → todas as posições dão a mesma lâmina média sob si
    t_rel = (math.pi * R ** 2 * larg / 360) / Q
    sub = f / f.sum() * Q * t_rel * 1000
    m = np.zeros_like(XX, dtype="float32")
    r0, r1 = max(ri - n, 0), min(ri + n + 1, len(ys)); c0, c1 = max(ci - n, 0), min(ci + n + 1, len(xs))
    m[r0:r1, c0:c1] = sub[r0 - (ri - n):r1 - (ri - n), c0 - (ci - n):c1 - (ci - n)]
    return m, t_rel


def metricas(mp):
    d = mp[DENTRO]; me = d.mean(); tot = mp.sum()
    if me <= 0:
        return dict(media=0, cuc=0, du=0, seca_frac=1, fora_frac=0, sens_frac=0)
    return dict(media=float(me), cuc=float(1 - np.abs(d - me).mean() / me),
                du=float(np.sort(d)[:len(d) // 4].mean() / me), seca_frac=float((d < 0.5 * me).mean()),
                fora_frac=float(mp[~DENTRO].sum() / tot), sens_frac=float(mp[SENS].sum() / tot))


# ---------------------------------------------------------------- linhas candidatas
def estacoes():
    """Pontos de bomba candidatos: margem do córrego e do brejo, a cada ~15 m, perto da lavoura."""
    out = []
    for nome, geo in (("córrego", corrego), ("brejo", brejo.exterior)):
        if nome == "brejo" and not M["usar_brejo"]:
            continue
        for s in np.arange(0, geo.length, 15):
            p = geo.interpolate(s)
            if p.distance(area) < 60:
                out.append((nome, p.x, p.y))
    return out


def linha(est, ang, S, a0, L75):
    """Posições ao longo de uma reta saindo da estação; pressão/raio reais em cada uma."""
    nome, sx, sy = est
    dx, dy = math.cos(math.radians(ang)), math.sin(math.radians(ang))
    ray = LineString([(sx, sy), (sx + dx * 400, sy + dy * 400)])
    inter = ray.intersection(area)
    if inter.is_empty:
        return None
    partes = list(getattr(inter, "geoms", [inter]))
    ent = min(Point(sx, sy).distance(Point(p.coords[0])) for p in partes)
    sai = max(Point(sx, sy).distance(Point(p.coords[-1])) for p in partes)
    z_b = cota(sx, sy) - 0.5            # bomba ~0,5 m abaixo da cota do DEM na margem [ESTIMATIVA]
    pos = []
    dist = ent + a0
    while dist <= sai - 3:
        x, y = sx + dx * dist, sy + dy * dist
        if area.buffer(-2).contains(Point(x, y)):
            Lc = dist * T["folga_desenho"]
            if Lc > M["cano_50_existente_m"] + L75 + M["cano_50_novo_max_m"]:
                break
            trechos = [(min(Lc, L75), D75), (max(0.0, Lc - L75), D50)]
            dz = cota(x, y) + A["altura_tubo_subida_m"] - z_b
            Q, H, P, _ = ponto_operacao_manual(K_A, dz, [t for t in trechos if t[0] > 0])
            if P < M["pressao_minima_aceita_mca"]:
                break
            R = raio_na_pressao(A, P)
            ini, larg = setor(x, y, R)
            pos.append(dict(x=x, y=y, P=P, Q=Q, R=R, H=H, setor_ini=ini, setor_larg=larg, L_cano=Lc))
        dist += S
    if not pos:
        return None
    mp = np.zeros_like(XX, dtype="float32")
    for p in pos:
        m_, p["t_rel"] = mapa_posicao(p["x"], p["y"], p["R"], p["Q"], p["setor_ini"], p["setor_larg"]); mp += m_
    return dict(estacao=nome, ex=sx, ey=sy, ang=ang, S=S, L_linha=pos[-1]["L_cano"], pos=pos, mapa=mp)


def nota(mt, n_pos, L_total, L75):
    excesso = max(0.0, L_total - M["cano_50_existente_m"] - L75)
    return ((1 - mt["cuc"]) + L["peso_agua_fora"] * mt["fora_frac"] + 3 * mt["sens_frac"]
            + M["penalidade_posicao"] * n_pos + M["penalidade_metro_cano_novo"] * excesso)


def otimizar(L75):
    cand = []
    for est in estacoes():
        for ang in range(0, 360, 10):
            for S in (0.65 * 2 * A["raio_m"], 0.75 * 2 * A["raio_m"]):
                for a0 in (8.0, S / 2):
                    ln = linha(est, ang, S, a0, L75)
                    if ln:
                        cand.append(ln)
    print(f"  variante 75 mm = {L75} m: {len(cand)} linhas candidatas")
    escolhidas, mp = [], np.zeros_like(XX, dtype="float32")
    J = 9e9
    while len(escolhidas) < M["max_linhas"]:
        melhor = None
        for c in cand:
            if any(c["estacao"] == e["estacao"] and math.dist((c["ex"], c["ey"]), (e["ex"], e["ey"])) < 1
                   and c["ang"] == e["ang"] for e in escolhidas):
                continue
            m2 = mp + c["mapa"]
            # cano: cada linha tem seu trecho; o 75 mm é por linha (vai junto com a bomba)
            Lt = sum(e["L_linha"] for e in escolhidas) + c["L_linha"]
            n = sum(len(e["pos"]) for e in escolhidas) + len(c["pos"])
            j2 = nota(metricas(m2), n, Lt - L75 * (len(escolhidas) + 1) + L75, L75)
            if j2 < J - 1e-3 and (melhor is None or j2 < melhor[0]):
                melhor = (j2, c, m2)
        if melhor is None:
            break
        J, c, mp = melhor
        escolhidas.append(c)
    return escolhidas, mp, J


resultados = {}
for L75 in M["variantes_tubo_75_m"]:
    linhas, mp, J = otimizar(L75)
    mt = metricas(mp)
    # tempos reais: lâmina bruta do projeto no plantio informado
    ef = sum(CFG["irrigacao"]["eficiencia"].values()) / 2
    tr = demanda["turno_rega_dias"]["base"]
    lam_bruta = tr * demanda["etc_projeto_mm_dia"] / ef
    esc = lam_bruta / mt["media"]
    horas = 0.0; gas = 0.0
    for ln in linhas:
        for p in ln["pos"]:
            p["t_h"] = p["t_rel"] * esc; horas += p["t_h"]
            kw = 9.81 * p["Q"] / 3600 * p["H"] / CFG["bomba"]["rendimento"]["base"]
            gas += kw * sum(CFG["bomba"]["consumo_L_kWh"].values()) / 2 * p["t_h"]
    n_pos = sum(len(l_["pos"]) for l_ in linhas)
    L_50 = sum(max(0.0, l_["L_linha"] - L75) for l_ in linhas)
    resultados[str(L75)] = dict(
        L75_por_linha=L75, linhas=[{k: v for k, v in l_.items() if k != "mapa"} for l_ in linhas],
        metricas=mt, n_posicoes=n_pos, n_linhas=len(linhas), turno_rega_dias=tr, lamina_bruta_mm=lam_bruta,
        horas_por_rega=horas, horas_por_dia=horas / tr, gasolina_L_por_rega=gas, cano_50_total_m=L_50,
        cano_50_comprar_m=max(0.0, L_50 - M["cano_50_existente_m"]), cano_75_comprar_m=L75 * (1 if linhas else 0),
        trocas_canhao_por_rega=n_pos, mudancas_bomba_por_rega=len({(round(l_["ex"]), round(l_["ey"])) for l_ in linhas}),
        Pmin=min(p["P"] for l_ in linhas for p in l_["pos"]), Rmin=min(p["R"] for l_ in linhas for p in l_["pos"]),
        Rmax=max(p["R"] for l_ in linhas for p in l_["pos"]), nota=J)
    np.save(DADOS / f"lamina_movel_{L75}.npy", mp)
    r = resultados[str(L75)]
    print(f"  → {r['n_linhas']} linhas, {n_pos} posições, CUC {mt['cuc']*100:.0f} %, DU {mt['du']*100:.0f} %, "
          f"seca {mt['seca_frac']*100:.1f} %, fora {mt['fora_frac']*100:.0f} % | raio {r['Rmin']:.1f}-{r['Rmax']:.1f} m | "
          f"cano 50: {L_50:.0f} m (comprar {r['cano_50_comprar_m']:.0f}) | {r['horas_por_dia']:.1f} h bomba/dia, "
          f"{n_pos/tr:.1f} trocas/dia | rega a cada {tr} d")

salvar_json("movel.json", dict(variantes=resultados, grade=dict(x0=float(xs[0]), y0=float(ys[0]), nx=len(xs), ny=len(ys))))

# figura da melhor variante (menor nota)
best = min(resultados, key=lambda k: resultados[k]["nota"])
mp = np.load(DADOS / f"lamina_movel_{best}.npy"); r = resultados[best]; mt = r["metricas"]
fig, ax = plt.subplots(figsize=(9, 8), dpi=130)
EXT = (xs[0] - .5, xs[-1] + .5, ys[0] - .5, ys[-1] + .5)
esc_ = r["lamina_bruta_mm"] / mt["media"]
im = ax.imshow(np.where(mp > 0.01, mp * esc_, np.nan), origin="lower", cmap="YlGnBu", extent=EXT,
               vmax=np.percentile(mp[DENTRO] * esc_, 99))
ax.imshow(np.where(DENTRO & (mp < 0.5 * mt["media"]), 1.0, np.nan), origin="lower", cmap="autumn", alpha=.8, extent=EXT)
ax.plot(*area.exterior.xy, "k-", lw=2, label="lavoura"); ax.plot(*corrego.xy, color="tab:blue", lw=3, label="córrego")
ax.fill(*brejo.exterior.xy, color="tab:cyan", alpha=.5, label="brejo (água até junho)")
for i, ln in enumerate(r["linhas"]):
    pts = [(ln["ex"], ln["ey"])] + [(p["x"], p["y"]) for p in ln["pos"]]
    ax.plot(*zip(*pts), "-", color="saddlebrown", lw=2.5)
    ax.plot(ln["ex"], ln["ey"], "s", color="red", ms=9)
    ax.annotate(f"bomba {i+1} ({ln['estacao']})", (ln["ex"], ln["ey"]), xytext=(4, 4), textcoords="offset points", fontsize=7)
    for j, p in enumerate(ln["pos"]):
        ax.plot(p["x"], p["y"], "r^", ms=7)
        ax.annotate(f"L{i+1}.{j+1} R{p['R']:.0f}", (p["x"], p["y"]), xytext=(3, -9), textcoords="offset points", fontsize=6)
ax.plot([], [], "-", color="saddlebrown", label="linha de cano (montada 1×/safra)")
ax.plot([], [], "r^", label="hidrante / posição do canhão (raio real, m)")
ax.plot([], [], "rs", label="ponto da bomba")
plt.colorbar(im, ax=ax, shrink=.8).set_label("lâmina por rega (mm)")
ax.set_title(f"PROJETO ECONÔMICO MÓVEL – rega a cada {r['turno_rega_dias']} dias, {r['lamina_bruta_mm']:.0f} mm\n"
             f"CUC {mt['cuc']*100:.0f} % · DU {mt['du']*100:.0f} % · seca {mt['seca_frac']*100:.1f} % · "
             f"fora {mt['fora_frac']*100:.0f} % · {r['n_posicoes']} posições", fontsize=9)
ax.set_aspect("equal"); ax.legend(loc="lower left", fontsize=7); ax.ticklabel_format(useOffset=False, style="plain")
plt.tight_layout(); plt.savefig(SAIDAS / "lamina_movel.png"); plt.close()
print(f"  melhor variante: 75 mm = {best} m por linha")
